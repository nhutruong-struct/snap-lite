//! Shows the countdown over the area to capture. Clicks go through it, so the user can still arrange what is below. It closes by
//! itself, before the first picture is taken.

use std::cell::RefCell;

use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::countdown;

use super::super::event_loop::Timer;
use super::super::now;
use super::super::pane::{Look, Pane};
use super::super::screen::Displays;
use super::super::view::Owner;

/// Long enough for macOS to show what was below it.
const EARLY: i64 = SECOND / 10;
const TICK_MS: u32 = 33;

struct Face {
    pane: Pane,
    from: i64,
    to: i64,
    scale: f32,
}

thread_local! {
    static FACE: RefCell<Option<Face>> = const { RefCell::new(None) };
    static TICK: Timer = const { Timer::new() };
}

struct Shown;

impl Owner for Shown {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        FACE.with_borrow(|face| {
            let Some(face) = face else { return };
            let left = (face.to - now()).max(0);
            let part = left as f32 / (face.to - face.from) as f32;
            countdown::paint(&mut to.surface_for(area), countdown::number_for(left), part, face.scale);
        });
    }
}

/// Counts from one moment of [`now`] to another, in the middle of an area of the screen.
pub fn show(area: Rect, displays: &Displays, from: i64, to: i64) {
    close();
    let Some(display) = displays.with_most_of(area) else { return };
    if to - from <= EARLY {
        return;
    }
    let scale = display.scale as f32;
    let at = displays.to_app_kit(countdown::place(area, display.pixels, scale));
    let pane = Pane::new(Box::new(Shown), at, Look { radius: 10.0, ignores_mouse: true, is_on_top: true });
    let panel = pane.panel.clone();
    FACE.set(Some(Face { pane, from, to, scale }));
    panel.orderFrontRegardless();
    tick();
}

pub fn close() {
    TICK.with(Timer::stop);
    drop(FACE.take());
}

fn tick() {
    let view = FACE.with_borrow(|face| face.as_ref().filter(|f| f.to - now() > EARLY).map(|f| f.pane.view.clone()));
    match view {
        Some(view) => {
            view.repaint_all();
            TICK.with(|t| t.start(TICK_MS, tick));
        }
        None => close(),
    }
}
