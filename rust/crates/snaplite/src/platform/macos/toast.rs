//! Says that a file was saved where macOS shows no notifications of SnapLite: in the corner where they would be, for some seconds.

use std::cell::RefCell;
use std::path::PathBuf;

use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;
use snaplite_core::toast;

use super::event_loop::Timer;
use super::pane::{Look, Pane};
use super::screen::{self, Displays};
use super::view::{At, Mouse, Owner};
use super::{event_loop, files};

struct Toast {
    pane: Pane,
    title: String,
    text: String,
    file: PathBuf,
    size: Rect,
    scale: f32,
}

thread_local! {
    static TOAST: RefCell<Option<Toast>> = const { RefCell::new(None) };
    static TIME: Timer = const { Timer::new() };
}

struct Shown;

impl Owner for Shown {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        TOAST.with_borrow(|t| {
            let Some(t) = t else { return };
            toast::paint(&mut to.surface_for(area), t.size, &t.title, &t.text, t.scale);
        });
    }

    fn mouse(&self, what: Mouse, _: At) {
        if matches!(what, Mouse::Up) {
            event_loop::post(|| {
                let file = TOAST.with_borrow(|t| t.as_ref().map(|t| t.file.clone()));
                close();
                if let Some(file) = file.filter(|f| f.exists()) {
                    files::show(&file);
                }
            });
        }
    }
}

/// On the display with the mouse. A click shows the file in its folder.
pub fn show(title: String, text: String, file: PathBuf) {
    close();
    let displays = Displays::now();
    let Some(display) = displays.with_most_of(Rect::at(screen::mouse(&displays))) else { return };
    let (all, scale) = (displays.bounds(), display.scale as f32);
    let Some(monitor) = displays.monitors_in(all).into_iter().find(|m| m.bounds.offset(all.l, all.t) == display.pixels) else { return };
    let place = toast::place(&monitor).offset(all.l, all.t);
    let look = Look { radius: toast::RADIUS.into(), is_on_top: true, ..Look::default() };
    let pane = Pane::new(Box::new(Shown), displays.to_app_kit(place), look);
    let panel = pane.panel.clone();
    TOAST.set(Some(Toast { pane, title, text, file, size: Rect::from_size(0, 0, place.width(), place.height()), scale }));
    panel.orderFrontRegardless();
    TIME.with(|t| t.start(toast::TIME_MS, || _ = close()));
}

/// Returns the number of its window, which may be seen for a moment longer.
pub fn close() -> Option<u32> {
    TIME.with(Timer::stop);
    let toast = TOAST.take()?;
    Some(toast.pane.panel.windowNumber() as u32)
}
