//! Long pictures: a small bar stays beside the area while the user scrolls what is in it, and looks at it are joined to one picture.
//!
//! No window can be left out of the pictures of the screen here. So the bar goes beside the area, or to another monitor; where there is
//! no room, the picture ends at the bar.

use std::cell::RefCell;

use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::input::Cursor;
use snaplite_core::scroll::bar::{ScrollButton, area_beside};
use snaplite_core::strings;
use x11rb::protocol::Event;

use super::clipboard::Content;
use super::event_loop::{self, Timer};
use super::pane::Pane;
use super::x::{self, Kind, x};
use super::{app, dialog, files, screen, sound, trim_memory};
use crate::export::Picture;
use crate::scrolling::{FIRST_LOOK_MS, NEXT_LOOK_MS, Scrolling};
use crate::state::settings;

struct Session {
    scrolling: Scrolling,
    /// On the screen.
    area: Rect,
    pane: Pane,
}

impl Session {
    fn repaint(&mut self) {
        let scrolling = &self.scrolling;
        self.pane.paint(|s| scrolling.paint(s));
    }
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
    let monitor = screen::monitor_at(area);
    let scrolling = Scrolling::new(monitor.scale);
    let at = screen::beside(scrolling.bar.panel, area, &monitor);
    let area = area_beside(area, at, monitor.scale);
    let Ok(pane) = Pane::new(Kind::Free, "SnapLite", at) else { return };
    pane.round(scaled(8.0, monitor.scale));
    let window = pane.window;
    event_loop::listen(window, on_event);
    SESSION.set(Some(Session { scrolling, area, pane }));
    with(Session::repaint);
    x::show(window);
    NEXT.with(|t| t.start(FIRST_LOOK_MS, look));
}

fn look() {
    let Some(area) = with(|s| s.area) else { return };
    // One that fails is made up for by the next. On Wayland the bus is asked, which may hand over other events meanwhile.
    let picture = screen::look_at(area);
    let goes_on = with(|s| {
        if let Ok(picture) = picture
            && s.scrolling.look(&picture)
        {
            s.repaint();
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
    let scrolling = session.scrolling;
    drop(session.pane);
    x().flush();
    Some(scrolling)
}

/// The end that most of them have, also by the shortcut that opens the overlay.
pub fn copy() {
    let Some(scrolling) = close() else { return };
    let content = scrolling.finish().and_then(|picture| Content::picture(&picture, picture.bounds()));
    if content.is_some_and(Content::hand_over) {
        sound::play_shutter();
    } else {
        dialog::message(0, strings::clipboard_busy());
    }
    trim_memory();
}

fn save() {
    NEXT.with(Timer::stop);
    let settings = settings(|s| s.clone());
    let Some((path, format)) = files::image_path(0, &settings) else {
        look(); // the user thought better of it, and may scroll on
        return;
    };
    if let Some(picture) = close().and_then(Scrolling::finish) {
        sound::play_shutter();
        app::save_in_background(Picture::new(&picture, picture.bounds()), path, format, None);
    }
}

fn on_event(event: &Event) {
    let hover = |at: Option<Point>| {
        with(|s| {
            if s.scrolling.hover(at) {
                s.repaint();
                x::set_cursor(s.pane.window, if s.scrolling.is_over_button() { Cursor::Hand } else { Cursor::Arrow });
            }
        });
    };
    match event {
        Event::Expose(e) if e.count == 0 => _ = with(|s| s.pane.show_again()),
        Event::MotionNotify(e) => hover(Some(Point::new(e.event_x.into(), e.event_y.into()))),
        Event::LeaveNotify(_) => hover(None),
        Event::ButtonPress(e) if e.detail == 1 => {
            x().time.set(e.time);
            with(|s| s.scrolling.press(Point::new(e.event_x.into(), e.event_y.into())));
        }
        Event::ButtonRelease(e) if e.detail == 1 => {
            let clicked = with(|s| s.scrolling.release(Point::new(e.event_x.into(), e.event_y.into())));
            match clicked.flatten() {
                Some(ScrollButton::Copy) => event_loop::soon(copy),
                Some(ScrollButton::Save) => event_loop::soon(save),
                Some(ScrollButton::Cancel) => event_loop::soon(|| _ = close()),
                None => {}
            }
        }
        _ => {}
    }
}
