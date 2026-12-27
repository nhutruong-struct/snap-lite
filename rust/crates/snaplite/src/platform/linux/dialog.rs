//! Messages and questions in a small window of their own, which wait for the user.

use std::cell::RefCell;
use std::rc::Rc;

use snaplite_core::canvas::{Align, Canvas};
use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::input::{Cursor, Key};
use snaplite_core::pixels::Surface;
use snaplite_core::strings;
use snaplite_core::text::{self, Font};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::AtomEnum;

use super::pane::Pane;
use super::x::{self, Kind, x};
use super::{appearance, event_loop, keys, mouse, overlay, screen};

struct Dialog {
    lines: Vec<String>,
    /// From left to right.
    buttons: Vec<(String, Rect)>,
    size: (i32, i32),
    focus: usize,
    hover: Option<usize>,
    /// The button that was pressed. Closing the window presses the last one.
    answer: Option<usize>,
    scale: f32,
}

impl Dialog {
    fn new(message: &str, buttons: &[&str], focus: usize, scale: f32) -> Self {
        let (px, font) = (|length| scaled(length, scale), Font::label(scaled(14.0, scale)));
        let lines = text::wrap(message, px(440.0), font);
        let widest = lines.iter().map(|l| text::width(l, font)).max().unwrap_or(0);
        let button = buttons.iter().map(|b| text::width(b, font) + px(32.0)).max().unwrap_or(0).max(px(92.0));
        let count = buttons.len() as i32;
        let (pad, gap) = (px(22.0), px(10.0));
        let width = widest.max(px(260.0)).max(count * (button + gap)) + 2 * pad;
        let top = pad + lines.len() as i32 * Self::line(scale) + px(20.0);
        let place = |i: i32| Rect::from_size(width - pad - (count - i) * button - (count - 1 - i) * gap, top, button, px(34.0));
        let buttons: Vec<(String, Rect)> = (0..).zip(buttons).map(|(i, &b)| (b.to_owned(), place(i))).collect();
        Self { lines, buttons, size: (width, top + px(34.0) + pad), focus, hover: None, answer: None, scale }
    }

    fn line(scale: f32) -> i32 {
        text::line_height(Font::label(scaled(14.0, scale))) + scaled(3.0, scale)
    }

    fn at(&self, p: Point) -> Option<usize> {
        self.buttons.iter().position(|b| b.1.contains(p))
    }

    fn paint(&self, s: &mut Surface) {
        let (p, scale) = (appearance::colors(), self.scale);
        let (px, font) = (|length| scaled(length, scale), Font::label(scaled(14.0, scale)));
        let all = Rect::new(0, 0, self.size.0, self.size.1);
        s.fill(all, p.page);
        {
            let g = &mut Canvas::new(s, Align::Edges);
            g.bordered_rect(all, 0.0, p.page, p.field_border);
            for (i, (_, r)) in self.buttons.iter().enumerate() {
                let is_hover = self.hover == Some(i);
                if i == self.focus {
                    g.round_rect(*r, 6.0 * scale, if is_hover { p.accent_hover } else { p.accent });
                } else {
                    g.bordered_rect(*r, 6.0 * scale, if is_hover { p.hover } else { p.card }, p.field_border);
                }
            }
        }
        for (i, line) in (0..).zip(&self.lines) {
            text::draw(s, line, px(22.0), px(22.0) + i * Self::line(scale), font, p.text);
        }
        for (i, (words, r)) in self.buttons.iter().enumerate() {
            let x = r.l + (r.width() - text::width(words, font)) / 2;
            text::draw(s, words, x, text::centre(r.t, r.height(), font), font, if i == self.focus { p.on_accent } else { p.text });
        }
    }

    fn on_event(&mut self, event: &Event) {
        let count = self.buttons.len();
        match event {
            Event::MotionNotify(e) => self.hover = self.at(Point::new(e.event_x.into(), e.event_y.into())),
            Event::LeaveNotify(_) => self.hover = None,
            Event::ButtonRelease(e) if e.detail == 1 => self.answer = self.at(Point::new(e.event_x.into(), e.event_y.into())),
            Event::KeyPress(e) => {
                let press = keys::press(e);
                match press.key {
                    Some(Key::Escape) => self.answer = Some(count - 1),
                    // One that is still held down from opening the program is no answer.
                    Some(Key::Enter | Key::Space) if !press.is_repeated => self.answer = Some(self.focus),
                    Some(Key::Left) => self.focus = (self.focus + count - 1) % count,
                    Some(Key::Right) => self.focus = (self.focus + 1) % count,
                    _ if matches!(press.symbol, keys::TAB | keys::TAB_BACK) => self.focus = (self.focus + 1) % count,
                    _ => {}
                }
            }
            Event::KeyRelease(e) => keys::release(e),
            Event::ClientMessage(e) if e.data.as_data32()[0] == x().atoms.WM_DELETE_WINDOW => self.answer = Some(count - 1),
            _ => {}
        }
    }
}

/// Shows it and waits. Returns the number of the button.
fn run(owner: u32, message: &str, buttons: &[&str], focus: usize) -> usize {
    let otherwise = buttons.len() - 1;
    let monitor = screen::monitor_at(Rect::at(mouse()));
    let dialog = Dialog::new(message, buttons, focus, monitor.scale);
    let area = Rect::in_middle(monitor.work, monitor.work, dialog.size.0, dialog.size.1);
    // Nothing that the desktop manages would come in front of the overlay.
    let is_over_overlay = overlay::is_open();
    let Ok(mut pane) = Pane::new(if is_over_overlay { Kind::Free } else { Kind::Dialog }, "SnapLite", area) else {
        return otherwise;
    };
    let window = pane.window;
    if owner != 0 && !is_over_overlay {
        x().set_numbers(window, AtomEnum::WM_TRANSIENT_FOR.into(), AtomEnum::WINDOW, &[owner]);
    }
    x::set_cursor(window, Cursor::Arrow);
    pane.paint(|s| dialog.paint(s));
    let dialog = Rc::new(RefCell::new(dialog));
    {
        let (dialog, pane) = (dialog.clone(), RefCell::new(pane));
        event_loop::listen(window, move |event| {
            let dialog = &mut *dialog.borrow_mut();
            dialog.on_event(event);
            pane.borrow_mut().paint(|s| dialog.paint(s));
        });
    }
    x::show(window);
    if is_over_overlay {
        x::grab(window);
    } else {
        x::activate(window);
    }
    event_loop::run_until(|| dialog.borrow().answer.is_some());
    event_loop::forget(window); // the window goes with its handler
    if is_over_overlay {
        overlay::take_input();
    }
    dialog.borrow().answer.unwrap_or(otherwise)
}

/// `owner` is the window it belongs to, or 0.
pub fn message(owner: u32, text: &str) {
    run(owner, text, &[strings::close_dialog()], 0);
}

/// Returns whether the answer was the first one.
pub fn ask(owner: u32, question: &str, yes: &str, no: &str, yes_is_likely: bool) -> bool {
    run(owner, question, &[yes, no], if yes_is_likely { 0 } else { 1 }) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_inside_the_dialog() {
        super::super::install_for_tests();
        for scale in [1.0, 1.5, 2.0] {
            let d = Dialog::new("Short", &["Yes, please", "No"], 0, scale);
            let all = Rect::new(0, 0, d.size.0, d.size.1);
            assert!(d.buttons.iter().all(|b| all.contains_rect(b.1)));
            assert!(!d.buttons[0].1.intersects(d.buttons[1].1));
        }
    }
}
