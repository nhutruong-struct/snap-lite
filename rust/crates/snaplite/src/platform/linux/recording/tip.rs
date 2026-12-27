//! The tooltip of the bar shown while recording. It looks like the one of the bar before, and clicks go through it.

use std::cell::RefCell;

use snaplite_core::bar;
use snaplite_core::geometry::{Rect, scaled};
use snaplite_core::overlay::painter;

use super::super::event_loop;
use super::super::pane::Pane;
use super::super::x::{self, Kind, x};

struct Tip {
    text: String,
    place: Rect,
    pane: Pane,
}

thread_local!(static TIP: RefCell<Option<Tip>> = const { RefCell::new(None) });

/// `place` is on the screen, from [`painter::tip_rect`].
pub fn show(text: &str, place: Rect, scale: f32) {
    if TIP.with_borrow(|t| t.as_ref().is_some_and(|t| t.text == text && t.place == place)) {
        return;
    }
    hide();
    let Ok(mut pane) = Pane::new(Kind::Free, "SnapLite", place) else { return };
    pane.round(scaled(6.0, scale));
    pane.ignore_mouse();
    x::show(pane.window);
    let all = Rect::new(0, 0, place.width(), place.height());
    pane.paint(|s| {
        s.fill(all, bar::FILL);
        painter::label(s, text, all, scale);
    });
    let window = pane.window;
    TIP.set(Some(Tip { text: text.to_owned(), place, pane }));
    event_loop::listen(window, |event| {
        if let x11rb::protocol::Event::Expose(_) = event {
            TIP.with_borrow(|t| t.iter().for_each(|t| t.pane.show_again()));
        }
    });
}

pub fn hide() {
    if TIP.take().is_some() {
        x().flush();
    }
}
