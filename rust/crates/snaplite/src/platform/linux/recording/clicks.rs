//! Notices clicks in the recorded area by asking for the state of the buttons every few milliseconds, on a thread and a connection of
//! its own. On Wayland no program hears of clicks in the windows of others.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::recording::click_rings::ClickRings;
use snaplite_core::recording::pointer_path;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, KeyButMask};

use super::super::{now, x};

const INTERVAL: Duration = Duration::from_millis(4);

/// What the numbers of the recorder's own windows begin with. They are not in the video, so clicks on them must not be either.
static OWN: AtomicU32 = AtomicU32::new(0);

/// Has to be called by the thread that opens the windows.
pub fn leave_out_own_windows() {
    OWN.store(x::x().conn.setup().resource_id_base, Ordering::Release);
}

pub struct ClickWatch {
    /// How many there were so far.
    pub count: Arc<AtomicU32>,
    pub rings: Arc<ClickRings>,
    is_over: Arc<AtomicBool>,
}

impl ClickWatch {
    /// `area` is on the screen; clicks elsewhere are not in the picture, so they are neither seen nor heard.
    pub fn new(area: Rect) -> std::io::Result<Self> {
        let new = Self { count: Arc::default(), rings: Arc::default(), is_over: Arc::default() };
        let (count, rings, is_over) = (new.count.clone(), new.rings.clone(), new.is_over.clone());
        let watch = move || {
            let Ok(x) = x::connect() else { return };
            let ask = || x.conn.query_pointer(x.root).ok()?.reply().ok();
            let buttons = u16::from(KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3);
            let mut before = buttons; // one that is down already is not a click in the video
            while !is_over.load(Ordering::Relaxed) {
                let Some(p) = ask() else { return };
                let down = u16::from(p.mask) & buttons;
                let (is_new, at) = (down & !before != 0, Point::new(p.root_x.into(), p.root_y.into()));
                before = down;
                let own = p.child & !x.conn.setup().resource_id_mask == OWN.load(Ordering::Acquire);
                if is_new && area.contains(at) && !own {
                    // The pointer is drawn where it is, so its rings must not be late.
                    rings.add(now() - pointer_path::DELAY, at);
                    count.fetch_add(1, Ordering::AcqRel);
                }
                thread::sleep(INTERVAL);
            }
        };
        thread::Builder::new().name("Clicks".into()).stack_size(256 * 1024).spawn(watch)?;
        Ok(new)
    }
}

impl Drop for ClickWatch {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
    }
}
