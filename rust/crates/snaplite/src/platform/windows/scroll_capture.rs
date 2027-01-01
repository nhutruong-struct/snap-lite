//! Long pictures: a small bar stays beside the area while the user scrolls what is in it, and looks at it are joined to one picture.

use std::cell::RefCell;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::recording::recorder_bar;
use snaplite_core::scroll::bar::ScrollButton;
use snaplite_core::strings;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::clipboard::Content;
use super::dib::Dib;
use super::recording::{is_over, keep_out_of_captures, place_in};
use super::{crash, create_window, dialogs, main_window, mouse, point_in, register_class, screen, trim_memory, warn};
use crate::export::Picture;
use crate::scrolling::{FIRST_LOOK_MS, NEXT_LOOK_MS, Scrolling};
use crate::state::settings;

const CLASS: PCWSTR = w!("SnapLite.Scroll");
const LOOK: usize = 1;
const HOVER_TICK: usize = 2;

struct Session {
    hwnd: HWND,
    scrolling: Scrolling,
    /// On the screen.
    area: Rect,
    picture: Option<Dib>,
}

thread_local!(static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) });

/// Nothing that sends messages belongs in here.
fn with<R>(use_it: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSION.with(|s| s.try_borrow_mut().ok()?.as_mut().map(use_it))
}

pub fn is_open() -> bool {
    with(|_| ()).is_some()
}

/// Once the overlay is closed; `area` is where it is on the screen.
pub fn open(area: Rect) {
    if is_open() {
        return;
    }
    let monitor = screen::monitor_at(area);
    let scrolling = Scrolling::new(monitor.scale);
    let panel = scrolling.bar.panel;
    let at = recorder_bar::place(panel, area, monitor.work, monitor.scale);
    register_class(CLASS, window_proc, HICON::default());
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let place = Rect::from_size(at.x, at.y, panel.width(), panel.height());
    let Ok(hwnd) = create_window(CLASS, "SnapLite", style, place) else { return };
    keep_out_of_captures(hwnd);
    SESSION.set(Some(Session { hwnd, scrolling, area, picture: None }));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), LOOK, FIRST_LOOK_MS, None);
    }
}

fn look(hwnd: HWND) {
    let Some(area) = with(|s| s.area) else { return };
    // One that fails is made up for by the next.
    let picture = screen::capture(area, false);
    let told = with(|s| (picture.is_ok_and(|p| s.scrolling.look(&p)), s.scrolling.is_full()));
    let Some((is_new, is_full)) = told else { return };
    if is_new {
        repaint(hwnd);
    }
    unsafe {
        if is_full {
            let _ = KillTimer(Some(hwnd), LOOK);
        } else {
            SetTimer(Some(hwnd), LOOK, NEXT_LOOK_MS, None);
        }
    }
}

fn close() -> Option<Scrolling> {
    let session = SESSION.take()?;
    let _ = unsafe { DestroyWindow(session.hwnd) };
    Some(session.scrolling)
}

/// The end that most of them have, also by the shortcut that opens the overlay.
pub fn copy() {
    let Some(scrolling) = close() else { return };
    let owner = main_window::handle();
    let content = scrolling.finish().and_then(|picture| Content::picture(&picture, picture.bounds()));
    if content.is_some_and(|c| c.hand_over(owner)) {
        main_window::play_shutter();
    } else {
        warn(owner, strings::clipboard_busy());
    }
    trim_memory();
}

fn save(hwnd: HWND) {
    let _ = unsafe { KillTimer(Some(hwnd), LOOK) };
    let Some((path, format)) = dialogs::image_path(hwnd, &settings(|s| s.clone())) else {
        look(hwnd); // the user thought better of it, and may scroll on
        return;
    };
    if let Some(picture) = close().and_then(Scrolling::finish) {
        main_window::play_shutter();
        main_window::save_in_background(Picture::new(&picture, picture.bounds()), path, format, None);
    }
}

fn repaint(hwnd: HWND) {
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

fn hover(hwnd: HWND) {
    let at = mouse();
    let at = is_over(hwnd, at).then(|| place_in(hwnd, at));
    if with(|s| s.scrolling.hover(at)) == Some(true) {
        repaint(hwnd);
    }
    // The mouse may leave the bar without another message.
    unsafe {
        if at.is_some() {
            SetTimer(Some(hwnd), HOVER_TICK, 100, None);
        } else {
            let _ = KillTimer(Some(hwnd), HOVER_TICK);
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = if crash::is_broken() { None } else { handle(hwnd, msg, wp, point_in(lp)) };
    handled.map_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) }, LRESULT)
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, at: Point) -> Option<isize> {
    match msg {
        WM_ERASEBKGND => return Some(1),
        WM_PAINT => paint(hwnd),
        WM_TIMER if wp.0 == LOOK => look(hwnd),
        WM_TIMER | WM_MOUSEMOVE => hover(hwnd),
        WM_SETCURSOR => {
            let shape = if with(|s| s.scrolling.is_over_button()) == Some(true) { IDC_HAND } else { IDC_ARROW };
            unsafe { SetCursor(LoadCursorW(None, shape).ok()) };
            return Some(1);
        }
        WM_LBUTTONDOWN => _ = with(|s| s.scrolling.press(at)),
        WM_LBUTTONUP => match with(|s| s.scrolling.release(at)).flatten() {
            Some(ScrollButton::Copy) => copy(),
            Some(ScrollButton::Save) => save(hwnd),
            Some(ScrollButton::Cancel) => _ = close(),
            None => {}
        },
        WM_CLOSE => _ = close(),
        _ => return None,
    }
    Some(0)
}

fn paint(hwnd: HWND) {
    let mut about = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut about) };
    with(|s| {
        let panel = s.scrolling.bar.panel;
        if s.picture.is_none() {
            s.picture = Dib::new(panel.width(), panel.height());
        }
        let Some(picture) = &mut s.picture else { return };
        picture.finish();
        s.scrolling.paint(&mut picture.bitmap.surface());
        picture.copy_to(dc, panel);
    });
    let _ = unsafe { EndPaint(hwnd, &about) };
}
