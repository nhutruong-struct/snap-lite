//! Follows the mouse: where it is pressed, and the way of its pointer.

use std::sync::Arc;
use std::thread::{self, JoinHandle};

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::recording::click_rings::ClickRings;
use snaplite_core::recording::pointer_path::PointerPath;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, GetCursorInfo, GetWindowThreadProcessId, WindowFromPoint};
use windows::core::{Result, w};

use super::super::{mouse, now, point_from, registry};
use super::frame_painter::Cursor;
use super::handles::{Handle, wait_for};
use super::screen_source::Shown;

/// Notices clicks in the recorded area by asking for the state of the buttons every few milliseconds, on a thread that is awake then
/// anyway. Unlike a mouse hook this cannot slow down the mouse for the whole system.
pub struct MouseClicks {
    /// In screen pixels; clicks elsewhere are not in the picture, so they are neither seen nor heard.
    area: Rect,
    down: [bool; 3],
}

impl MouseClicks {
    pub fn new(area: Rect) -> Self {
        Self { area, down: [false; 3] }
    }

    /// Where a button was pressed in the area since the last call.
    pub fn poll(&mut self) -> Option<Point> {
        let mut pressed = false;
        for (was_down, button) in self.down.iter_mut().zip([VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]) {
            let is_down = unsafe { GetAsyncKeyState(button.0 as i32) } < 0;
            pressed |= is_down && !*was_down;
            *was_down = is_down;
        }
        let at = pressed.then(mouse)?;
        (self.area.contains(at) && !is_ours(at)).then_some(at)
    }
}

/// The recording bar is not in the video, so clicks on it must not be either.
fn is_ours(p: Point) -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(WindowFromPoint(POINT { x: p.x, y: p.y }), Some(&mut process)) };
    process == std::process::id()
}

/// Follows the pointer and its clicks on a thread of its own, which a busy processor does not hold up.
pub struct PointerWatch {
    pub path: Arc<PointerPath<Cursor>>,
    /// Only when clicks are to be marked.
    pub rings: Option<Arc<ClickRings>>,
    stop: Arc<Handle>,
    thread: Option<JoinHandle<()>>,
}

impl PointerWatch {
    /// `clicks` is there to mark them in the video.
    pub fn new(mut clicks: Option<MouseClicks>) -> Result<Self> {
        const INTERVAL: i32 = 4; // ms
        let (path, stop, timer) = (Arc::new(PointerPath::default()), Arc::new(Handle::event()?), Handle::timer()?);
        let rings = clicks.is_some().then(|| Arc::new(ClickRings::default()));
        if let Some(clicks) = &mut clicks {
            clicks.poll(); // a button that is down already is not a click in the video
        }
        look(&path);
        let (its_path, its_rings, its_stop) = (path.clone(), rings.clone(), stop.clone());
        let follow = move || {
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
            timer.set_off_after(INTERVAL as i64 * 10_000, INTERVAL);
            while wait_for([&its_stop, &timer], None) == Some(1) {
                look(&its_path);
                if let (Some(rings), Some(at)) = (&its_rings, clicks.as_mut().and_then(MouseClicks::poll)) {
                    rings.add(now(), at);
                }
            }
        };
        let thread = thread::Builder::new().name("Pointer".into()).stack_size(64 * 1024).spawn(follow)?;
        Ok(Self { path, rings, stop, thread: Some(thread) })
    }

    /// Whether the pointer that an app can read is the one on the screen. Windows shows it at another size on monitors with another
    /// scale than the main one, and when the user has made it larger; then the capture has to draw it.
    pub fn can_read(monitors: &[Shown]) -> bool {
        let is_standard = registry::number(w!(r"Control Panel\Cursors"), w!("CursorBaseSize")).is_none_or(|size| size == 32);
        let system = unsafe { GetDpiForSystem() } as f32 / 96.0;
        is_standard && monitors.iter().all(|m| m.scale == system)
    }
}

impl Drop for PointerWatch {
    fn drop(&mut self) {
        self.stop.set();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn look(path: &PointerPath<Cursor>) {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    let is_shown = unsafe { GetCursorInfo(&mut info) }.is_ok() && info.flags == CURSOR_SHOWING;
    path.add(now(), point_from(info.ptScreenPos), is_shown.then_some(info.hCursor.0 as isize));
}
