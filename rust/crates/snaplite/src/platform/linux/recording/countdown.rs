//! Shows the countdown over the area to capture. Clicks go through it, so the user can still arrange what is below. It closes by
//! itself, before the first picture is taken.

use std::cell::RefCell;

use snaplite_core::geometry::Rect;
use snaplite_core::overlay::Monitor;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::countdown;

use super::super::event_loop::Timer;
use super::super::now;
use super::super::pane::Pane;
use super::super::x::{self, Kind, x};

/// Long enough for the desktop to show what was below it.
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

/// Counts from one moment of [`now`] to another. `area` and the monitor are on the screen.
pub fn show(area: Rect, monitor: &Monitor, from: i64, to: i64) {
    close();
    if to - from <= EARLY {
        return;
    }
    let scale = monitor.scale;
    // Without the window, the bar still says that recording is coming.
    let Ok(pane) = Pane::new(Kind::Free, "SnapLite", countdown::place(area, monitor.bounds, scale)) else { return };
    pane.round((10.0 * scale) as i32);
    pane.ignore_mouse();
    x::show(pane.window);
    FACE.set(Some(Face { pane, from, to, scale }));
    tick();
}

pub fn close() {
    TICK.with(Timer::stop);
    if FACE.take().is_some() {
        x().flush();
    }
}

fn tick() {
    let is_over = FACE.with_borrow_mut(|face| {
        let Some(face) = face else { return true };
        let left = face.to - now();
        if left <= EARLY {
            return true;
        }
        let part = left as f32 / (face.to - face.from) as f32;
        face.pane.paint(|s| countdown::paint(s, countdown::number_for(left), part, face.scale));
        false
    });
    if is_over { close() } else { TICK.with(|t| t.start(TICK_MS, tick)) }
}
