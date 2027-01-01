//! Long pictures: a small bar stays beside the area while the user scrolls what is in it, and looks at it are joined to one picture.

use std::cell::RefCell;

use objc2_core_foundation::CGRect;
use snaplite_core::geometry::Rect;
use snaplite_core::input::Cursor;
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::recorder_bar;
use snaplite_core::scroll::bar::ScrollButton;
use snaplite_core::strings;

use super::clipboard::Content;
use super::event_loop::{self, Timer};
use super::pane::{Look, Pane};
use super::screen::{Displays, Watch};
use super::view::{At, Mouse, Owner, set_cursor};
use super::{app, dialog, files, trim_memory};
use crate::error_log;
use crate::export::Picture;
use crate::scrolling::{FIRST_LOOK_MS, NEXT_LOOK_MS, Scrolling};
use crate::state::settings;

struct Session {
    scrolling: Scrolling,
    watch: Watch,
    pane: Pane,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static NEXT: Timer = const { Timer::new() };
}

fn with<R>(use_it: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSION.with_borrow_mut(|s| s.as_mut().map(use_it))
}

pub fn is_open() -> bool {
    SESSION.with_borrow(Option::is_some)
}

/// Once the overlay is closed; `area` is where it is on the screen.
pub fn open(area: Rect) {
    if is_open() {
        return;
    }
    let displays = Displays::now();
    let Some(&display) = displays.with_most_of(area) else { return };
    let scrolling = Scrolling::new(display.scale as f32);
    let panel = scrolling.bar.panel;
    let at = recorder_bar::place(panel, area, display.work_pixels(), scrolling.bar.scale);
    let frame: CGRect = displays.to_app_kit(Rect::from_size(at.x, at.y, panel.width(), panel.height()));
    let pane = Pane::new(Box::new(Shown), frame, Look { radius: 8.0, ..Look::default() });
    // It has to be there before macOS can leave it out of the pictures.
    pane.show();
    match Watch::new(display, area, &[pane.panel.windowNumber()]) {
        Ok(watch) => {
            SESSION.set(Some(Session { scrolling, watch, pane }));
            with(|s| s.pane.repaint());
            NEXT.with(|t| t.start(FIRST_LOOK_MS, look));
        }
        Err(why) => {
            drop(pane);
            error_log::log(&format!("a long picture: {why}"));
            dialog::message(strings::screen_unreadable());
        }
    }
}

fn look() {
    let goes_on = with(|s| {
        // One that fails is made up for by the next.
        if let Ok(picture) = s.watch.take()
            && s.scrolling.look(&picture)
        {
            s.pane.repaint();
        }
        !s.scrolling.is_full()
    });
    if goes_on == Some(true) {
        NEXT.with(|t| t.start(NEXT_LOOK_MS, look));
    }
}

fn close() -> Option<Scrolling> {
    NEXT.with(Timer::stop);
    let session = SESSION.take()?;
    set_cursor(Cursor::Arrow);
    Some(session.scrolling)
}

/// The end that most of them have, also by the shortcut that opens the overlay.
pub fn copy() {
    let Some(scrolling) = close() else { return };
    let scale = scrolling.bar.scale;
    let content = scrolling.finish().and_then(|picture| Content::picture(&picture, picture.bounds(), scale));
    if content.is_some_and(Content::hand_over) {
        app::play_shutter();
    } else {
        dialog::message(strings::clipboard_busy());
    }
    trim_memory();
}

fn save() {
    NEXT.with(Timer::stop);
    let settings = settings(|s| s.clone());
    let Some((path, format)) = files::image_path(&settings) else {
        look(); // the user thought better of it, and may scroll on
        return;
    };
    let Some(scrolling) = close() else { return };
    let scale = scrolling.bar.scale;
    if let Some(picture) = scrolling.finish() {
        app::play_shutter();
        app::save_in_background(Picture::new(&picture, picture.bounds()).with_scale(scale), path, format, None);
    }
}

struct Shown;

impl Owner for Shown {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        with(|s| s.scrolling.paint(&mut to.surface_for(area)));
    }

    fn mouse(&self, what: Mouse, at: At) {
        let clicked = with(|s| {
            let mut clicked = None;
            match what {
                Mouse::Down => s.scrolling.press(at.view),
                Mouse::Up => clicked = s.scrolling.release(at.view),
                _ => {}
            }
            if s.scrolling.hover((what != Mouse::Left).then_some(at.view)) {
                s.pane.repaint();
            }
            set_cursor(if s.scrolling.is_over_button() { Cursor::Hand } else { Cursor::Arrow });
            clicked
        });
        match clicked.flatten() {
            // Not while the bar is in the middle of telling about the click.
            Some(ScrollButton::Copy) => event_loop::post(copy),
            Some(ScrollButton::Save) => event_loop::post(save),
            Some(ScrollButton::Cancel) => event_loop::post(|| _ = close()),
            None => {}
        }
    }
}
