//! Asks whether to throw the video away, with the sound that macOS has for warnings. The recorder pauses meanwhile, so neither the
//! question nor its sound gets into the video.

use std::cell::RefCell;

use objc2_app_kit::{NSBeep, NSEvent};
use objc2_core_foundation::{CGPoint, CGRect};
use snaplite_core::geometry::Rect;
use snaplite_core::input::{Cursor, Key};
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::discard::{Answer, DiscardLayout};

use super::super::keys::Press;
use super::super::now;
use super::super::pane::{Look, Pane};
use super::super::screen::Displays;
use super::super::view::{At, Mouse, Owner, set_cursor};

/// Clicks that come sooner were meant for what was there before: the second half of a double-click on the bar.
pub const DOUBLE_CLICK_TIME: i64 = SECOND / 2;

struct Question {
    layout: DiscardLayout,
    answered: fn(Answer),
    shown_at: i64,
    /// The button that Enter presses, the one under the mouse and the one being pressed.
    focus: Answer,
    hover: Option<Answer>,
    pressed: Option<Answer>,
    /// Where it was taken hold of, from its corner.
    held: Option<CGPoint>,
}

thread_local! {
    static PANE: RefCell<Option<Pane>> = const { RefCell::new(None) };
    static QUESTION: RefCell<Option<Question>> = const { RefCell::new(None) };
}

struct Shown;

impl Owner for Shown {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        QUESTION.with_borrow(|q| {
            if let Some(q) = q {
                q.layout.paint(&mut to.surface_for(area), q.focus, q.hover);
            }
        });
    }

    fn mouse(&self, what: Mouse, at: At) {
        let given = QUESTION.with_borrow_mut(|q| q.as_mut().and_then(|q| q.on_mouse(what, at)));
        after(given);
    }

    fn key(&self, press: Press) -> bool {
        let given = QUESTION.with_borrow_mut(|q| q.as_mut().and_then(|q| q.on_key(press)));
        after(given);
        true
    }
}

/// What a key or the mouse has done.
fn after(given: Option<Answer>) {
    match given {
        Some(given) => answer(given),
        None => PANE.with_borrow(|p| p.iter().for_each(Pane::repaint)),
    }
}

/// Makes its window, which is only shown and hidden from then on. Returns its number, by which it is left out of the video.
pub fn prepare() -> isize {
    let pane = Pane::new(Box::new(Shown), CGRect::ZERO, Look { radius: 8.0, ..Look::default() });
    let number = pane.panel.windowNumber();
    PANE.set(Some(pane));
    number
}

pub fn is_open() -> bool {
    QUESTION.with_borrow(Option::is_some)
}

/// `length` is how long the video is so far, as the bar shows it. `answered` is told once the question is gone.
pub fn ask(area: Rect, displays: &Displays, length: &str, was_paused: bool, answered: fn(Answer)) {
    take_back();
    let panel = PANE.with_borrow(|p| p.as_ref().map(|p| p.panel.clone()));
    let (Some(panel), Some(display)) = (panel, displays.with_most_of(area)) else { return answered(Answer::Keep) };
    let layout = DiscardLayout::new(length, was_paused, display.scale as f32);
    let at = Rect::in_middle(area, display.work_pixels(), layout.panel.width(), layout.panel.height());
    // Enter must not cost a video.
    let focus = Answer::Keep;
    QUESTION.set(Some(Question { layout, answered, shown_at: now(), focus, hover: None, pressed: None, held: None }));
    panel.setFrame_display(displays.to_app_kit(at), false);
    PANE.with_borrow(|p| p.iter().for_each(Pane::repaint));
    panel.orderFrontRegardless();
    panel.makeKeyWindow();
    NSBeep();
}

pub fn answer(answer: Answer) {
    if let Some(question) = close() {
        (question.answered)(answer);
    }
}

/// Takes the question back without an answer.
pub fn take_back() {
    close();
}

fn close() -> Option<Question> {
    let question = QUESTION.take()?;
    let panel = PANE.with_borrow(|p| p.as_ref().map(|p| p.panel.clone()));
    if let Some(panel) = panel {
        panel.orderOut(None);
    }
    Some(question)
}

impl Question {
    /// Returns the answer once there is one.
    fn on_mouse(&mut self, what: Mouse, at: At) -> Option<Answer> {
        let mouse = NSEvent::mouseLocation();
        match what {
            Mouse::Move => {
                if let Some(held) = self.held {
                    // Everything but the buttons moves it when dragged, as the title of a window does.
                    let corner = CGPoint::new(mouse.x - held.x, mouse.y - held.y);
                    PANE.with_borrow(|p| p.iter().for_each(|p| p.panel.setFrameOrigin(corner)));
                } else {
                    self.hover_over(self.layout.button_at(at.view));
                }
            }
            Mouse::Left if self.held.is_none() => self.hover_over(None),
            Mouse::Down => match self.layout.button_at(at.view) {
                Some(button) if now() - self.shown_at >= DOUBLE_CLICK_TIME => {
                    (self.pressed, self.focus) = (Some(button), button);
                }
                Some(_) => {}
                None => {
                    let corner = PANE.with_borrow(|p| p.as_ref().map(|p| p.frame().origin));
                    self.held = corner.map(|c| CGPoint::new(mouse.x - c.x, mouse.y - c.y));
                }
            },
            Mouse::Up => {
                self.held = None;
                return self.pressed.take().filter(|&p| self.layout.button_at(at.view) == Some(p));
            }
            _ => {}
        }
        None
    }

    fn hover_over(&mut self, button: Option<Answer>) {
        self.hover = button;
        set_cursor(if button.is_some() { Cursor::Hand } else { Cursor::Arrow });
    }

    fn on_key(&mut self, press: Press) -> Option<Answer> {
        match press.key {
            _ if press.is_repeated => {} // one that is held down
            Some(Key::Escape) => return Some(Answer::Keep),
            Some(Key::Enter | Key::Space) => return Some(self.focus),
            Some(Key::Left | Key::Right) => self.focus = self.focus.other(),
            _ if press.is_tab => self.focus = self.focus.other(),
            _ => {}
        }
        None
    }
}
