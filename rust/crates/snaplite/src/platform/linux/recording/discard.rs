//! Asks whether to throw the video away, with the sound that the desktop has for warnings. The recorder pauses meanwhile, so neither
//! the question nor its sound gets into the video.

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;

use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::input::{Cursor, Key};
use snaplite_core::overlay::Monitor;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::discard::{Answer, DiscardLayout};
use snaplite_core::strings;
use x11rb::protocol::Event;

use super::super::library::library;
use super::super::pane::Pane;
use super::super::x::{self, Kind, x};
use super::super::{event_loop, keys, now};

/// Clicks that come sooner were meant for what was there before: the second half of a double-click on the bar.
pub const DOUBLE_CLICK_TIME: i64 = SECOND / 2;

struct Question {
    pane: Pane,
    layout: DiscardLayout,
    answered: fn(Answer),
    /// On the screen.
    at: Rect,
    shown_at: i64,
    /// The button that Enter presses, the one under the mouse and the one being pressed.
    focus: Answer,
    hover: Option<Answer>,
    pressed: Option<Answer>,
    /// Where it was taken hold of, from its corner.
    held: Option<Point>,
    _sound: Option<Sound>,
}

thread_local!(static QUESTION: RefCell<Option<Question>> = const { RefCell::new(None) });

pub fn is_open() -> bool {
    QUESTION.with_borrow(Option::is_some)
}

/// `length` is how long the video is so far, as the bar shows it. `answered` is told once the question is gone.
pub fn ask(area: Rect, monitor: &Monitor, length: &str, was_paused: bool, answered: fn(Answer)) {
    take_back();
    let layout = DiscardLayout::new(length, was_paused, monitor.scale);
    let at = Rect::in_middle(area, monitor.work, layout.panel.width(), layout.panel.height());
    let Ok(pane) = Pane::new(Kind::Floating, strings::discard_question(), at) else { return answered(Answer::Keep) };
    let window = pane.window;
    pane.round(scaled(8.0, monitor.scale));
    x::set_cursor(window, Cursor::Arrow);
    event_loop::listen(window, on_event);
    let mut question = Question {
        pane,
        layout,
        answered,
        at,
        shown_at: now(),
        focus: Answer::Keep, // Enter must not cost a video
        hover: None,
        pressed: None,
        held: None,
        _sound: Sound::play(),
    };
    question.paint();
    QUESTION.set(Some(question));
    x::show(window);
    x::place(window, at); // some desktops choose a place of their own when it appears
    x::activate(window);
}

pub fn answer(answer: Answer) {
    // What is left of the sound would be in the video when it goes on, so it ends with the question.
    if let Some(question) = QUESTION.take() {
        let answered = question.answered;
        drop(question);
        answered(answer);
    }
}

/// Takes the question back without an answer.
pub fn take_back() {
    drop(QUESTION.take());
}

impl Question {
    fn paint(&mut self) {
        let (layout, focus, hover) = (&self.layout, self.focus, self.hover);
        self.pane.paint(|s| layout.paint(s, focus, hover));
    }

    fn change(&mut self, focus: Answer, hover: Option<Answer>) {
        if (self.focus, self.hover) != (focus, hover) {
            if self.hover != hover {
                x::set_cursor(self.pane.window, if hover.is_some() { Cursor::Hand } else { Cursor::Arrow });
            }
            (self.focus, self.hover) = (focus, hover);
            self.paint();
        }
    }

    /// Returns the answer once there is one.
    fn on_event(&mut self, event: &Event) -> Option<Answer> {
        match event {
            Event::Expose(e) if e.count == 0 => self.pane.show_again(),
            Event::MotionNotify(e) => {
                if let Some(held) = self.held {
                    // Everything but the buttons moves it when dragged, as the title of a window does.
                    self.at = Rect::from_size(e.root_x as i32 - held.x, e.root_y as i32 - held.y, self.at.width(), self.at.height());
                    self.pane.place(self.at);
                } else {
                    self.change(self.focus, self.layout.button_at(Point::new(e.event_x.into(), e.event_y.into())));
                }
            }
            Event::LeaveNotify(_) if self.held.is_none() => self.change(self.focus, None),
            Event::ButtonPress(e) if e.detail == 1 => {
                x().time.set(e.time);
                let at = Point::new(e.event_x.into(), e.event_y.into());
                match self.layout.button_at(at) {
                    Some(button) if now() - self.shown_at >= DOUBLE_CLICK_TIME => {
                        self.pressed = Some(button);
                        self.change(button, self.hover);
                    }
                    Some(_) => {}
                    None => self.held = Some(at),
                }
            }
            Event::ButtonRelease(e) if e.detail == 1 => {
                self.held = None;
                let at = Point::new(e.event_x.into(), e.event_y.into());
                return self.pressed.take().filter(|&p| self.layout.button_at(at) == Some(p));
            }
            Event::KeyPress(e) => {
                let press = keys::press(e);
                match press.key {
                    _ if press.is_repeated => {} // one that is held down
                    Some(Key::Escape) => return Some(Answer::Keep),
                    Some(Key::Enter | Key::Space) => return Some(self.focus),
                    Some(Key::Left | Key::Right) => self.change(self.focus.other(), self.hover),
                    _ if matches!(press.symbol, keys::TAB | keys::TAB_BACK) => self.change(self.focus.other(), self.hover),
                    _ => {}
                }
            }
            Event::KeyRelease(e) => keys::release(e),
            Event::ClientMessage(e) if e.data.as_data32()[0] == x().atoms.WM_DELETE_WINDOW => return Some(Answer::Keep),
            _ => {}
        }
        None
    }
}

fn on_event(event: &Event) {
    let given = QUESTION.with_borrow_mut(|q| q.as_mut().and_then(|q| q.on_event(event)));
    if let Some(given) = given {
        answer(given);
    }
}

// ---- the sound

library!(Canberra, [c"libcanberra.so.0"], {
    fn ca_context_create(*mut *mut c_void) -> c_int;
    fn ca_context_destroy(*mut c_void) -> c_int;
    fn ca_context_play_full(*mut c_void, u32, *mut c_void, *const c_void, *mut c_void) -> c_int;
    fn ca_proplist_create(*mut *mut c_void) -> c_int;
    fn ca_proplist_sets(*mut c_void, *const c_char, *const c_char) -> c_int;
    fn ca_proplist_destroy(*mut c_void) -> c_int;
});

/// Heard until it is over or dropped.
struct Sound {
    canberra: &'static Canberra,
    context: *mut c_void,
}

impl Sound {
    /// Nothing where the desktop has no sounds.
    fn play() -> Option<Self> {
        let canberra = Canberra::get()?;
        let (mut context, mut about) = (null_mut(), null_mut());
        // SAFETY: both are only used when they were made; what the sound is about is copied.
        unsafe {
            if (canberra.ca_context_create)(&mut context) != 0 {
                return None;
            }
            let sound = Self { canberra, context };
            if (canberra.ca_proplist_create)(&mut about) != 0 {
                return None;
            }
            (canberra.ca_proplist_sets)(about, c"event.id".as_ptr(), c"dialog-warning".as_ptr());
            (canberra.ca_context_play_full)(context, 1, about, std::ptr::null(), null_mut());
            (canberra.ca_proplist_destroy)(about);
            Some(sound)
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        // SAFETY: this was the last use. What still plays ends.
        unsafe { (self.canberra.ca_context_destroy)(self.context) };
    }
}
