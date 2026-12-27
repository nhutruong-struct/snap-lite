//! Menus. That of the icon beside the clock is shown by the desktop; this is what is in one, and how SnapLite shows its own.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use snaplite_core::canvas::{Align, Canvas};
use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::icons::{self, Glyph};
use snaplite_core::input::{Cursor, Key};
use snaplite_core::pixels::Surface;
use snaplite_core::text::{self, Font};
use x11rb::protocol::Event;

use super::pane::Pane;
use super::x::{self, Kind};
use super::{appearance, event_loop, keys, screen};

#[derive(Clone, Default)]
pub struct Entry {
    /// 0 for a line between others.
    pub id: i32,
    pub text: String,
    /// The shortcut that does the same.
    pub key: String,
    pub icon: Option<Glyph>,
    pub is_checked: bool,
}

impl Entry {
    pub fn new(id: i32, text: impl Into<String>, icon: Option<Glyph>) -> Self {
        Self { id, text: text.into(), icon, ..Self::default() }
    }

    pub fn line() -> Self {
        Self::default()
    }

    pub fn key(self, key: impl Into<String>) -> Self {
        Self { key: key.into(), ..self }
    }

    pub fn checked(self, is_checked: bool) -> Self {
        Self { is_checked, ..self }
    }
}

struct Popup {
    entries: Vec<Entry>,
    rows: Vec<Rect>,
    size: (i32, i32),
    hover: Option<usize>,
    /// 0 when it is closed without a choice.
    chosen: Option<i32>,
    scale: f32,
}

impl Popup {
    fn new(entries: Vec<Entry>, scale: f32) -> Self {
        let (px, font) = (|length| scaled(length, scale), Font::label(scaled(14.0, scale)));
        let widest = |part: fn(&Entry) -> &str| entries.iter().map(|e| text::width(part(e), font)).max().unwrap_or(0);
        let width = px(42.0) + widest(|e| &e.text) + px(32.0) + widest(|e| &e.key) + px(18.0);
        let mut y = px(6.0);
        let row = |e: &Entry| {
            let top = y;
            y += px(if e.id == 0 { 11.0 } else { 34.0 });
            Rect::new(0, top, width, y)
        };
        let rows = entries.iter().map(row).collect();
        Self { entries, rows, size: (width, y + px(6.0)), hover: None, chosen: None, scale }
    }

    fn at(&self, p: Point) -> Option<usize> {
        self.rows.iter().zip(&self.entries).position(|(r, e)| e.id != 0 && r.contains(p))
    }

    fn move_by(&mut self, step: i32) {
        let count = self.entries.len() as i32;
        let mut at = self.hover.map_or(if step > 0 { -1 } else { count }, |i| i as i32);
        for _ in 0..count {
            at = (at + step).rem_euclid(count);
            if self.entries[at as usize].id != 0 {
                self.hover = Some(at as usize);
                return;
            }
        }
    }

    fn paint(&self, s: &mut Surface) {
        let (p, scale) = (appearance::colors(), self.scale);
        let (px, font) = (|length| scaled(length, scale), Font::label(scaled(14.0, scale)));
        let all = Rect::new(0, 0, self.size.0, self.size.1);
        s.fill(all, p.card);
        {
            let g = &mut Canvas::new(s, Align::Edges);
            g.bordered_rect(all, 8.0 * scale, p.card, p.field_border);
            for (i, (r, e)) in self.rows.iter().zip(&self.entries).enumerate() {
                if self.hover == Some(i) {
                    g.round_rect(Rect::new(px(6.0), r.t, r.r - px(6.0), r.b), 5.0 * scale, p.hover);
                }
                let icon = Rect::from_size(px(12.0), r.t, px(24.0), r.height());
                if let Some(glyph) = e.icon {
                    icons::draw(g, glyph, icon, p.text, 0.9 * scale, 0);
                } else if e.is_checked {
                    let d = 6.0 * scale;
                    g.fill_ellipse(p.accent, (icon.l + icon.r) as f32 / 2.0 - d / 2.0, (r.t + r.b) as f32 / 2.0 - d / 2.0, d, d);
                }
            }
        }
        for (r, e) in self.rows.iter().zip(&self.entries) {
            if e.id == 0 {
                let y = (r.t + r.b) / 2;
                s.fill(Rect::new(px(10.0), y, r.r - px(10.0), y + px(1.0).max(1)), p.border);
                continue;
            }
            let y = text::centre(r.t, r.height(), font);
            text::draw(s, &e.text, px(42.0), y, font, p.text);
            text::draw(s, &e.key, r.r - px(18.0) - text::width(&e.key, font), y, font, p.text_dim);
        }
    }
}

thread_local!(static IS_OPEN: Cell<bool> = const { Cell::new(false) });

/// The window it belongs to is not in use any more.
pub fn close() {
    IS_OPEN.set(false);
}

/// Shows a menu at a point of the screen and waits for the user. Returns the number of what was chosen, or 0.
pub fn show(entries: Vec<Entry>, at: Point) -> i32 {
    let monitor = screen::monitor_at(Rect::at(at));
    let popup = Popup::new(entries, monitor.scale);
    let ((w, h), work) = (popup.size, monitor.work);
    // Beside the mouse, on the side where there is room.
    let left = if at.x + w <= work.r { at.x } else { at.x - w };
    let top = if at.y + h <= work.b { at.y } else { at.y - h };
    let area = Rect::from_size(left.clamp(work.l, (work.r - w).max(work.l)), top.clamp(work.t, (work.b - h).max(work.t)), w, h);
    let Ok(mut pane) = Pane::new(Kind::Free, "SnapLite", area) else { return 0 };
    pane.round(scaled(8.0, monitor.scale));
    let window = pane.window;
    x::set_cursor(window, Cursor::Arrow);
    pane.paint(|s| popup.paint(s));
    let (popup, pane) = (Rc::new(RefCell::new(popup)), Rc::new(RefCell::new(pane)));
    {
        let (popup, pane) = (popup.clone(), pane.clone());
        event_loop::listen(window, move |event| {
            let popup = &mut *popup.borrow_mut();
            on_event(popup, event);
            pane.borrow_mut().paint(|s| popup.paint(s));
        });
    }
    x::show(window);
    x::grab(window);
    IS_OPEN.set(true);
    event_loop::run_until(|| popup.borrow().chosen.is_some() || !IS_OPEN.get());
    IS_OPEN.set(false);
    x::let_go();
    let chosen = popup.borrow().chosen.unwrap_or(0);
    drop(pane);
    event_loop::forget(window); // the handler has the rest of it
    x::x().flush();
    chosen
}

fn on_event(popup: &mut Popup, event: &Event) {
    let choice = |popup: &Popup| popup.hover.map(|i| popup.entries[i].id);
    match event {
        Event::MotionNotify(e) => popup.hover = popup.at(Point::new(e.event_x.into(), e.event_y.into())),
        Event::ButtonPress(e) => {
            let p = Point::new(e.event_x.into(), e.event_y.into());
            if !Rect::new(0, 0, popup.size.0, popup.size.1).contains(p) {
                popup.chosen = Some(0); // clicked elsewhere
            }
        }
        Event::ButtonRelease(e) if matches!(e.detail, 1 | 3) => {
            popup.hover = popup.at(Point::new(e.event_x.into(), e.event_y.into()));
            popup.chosen = choice(popup).or(popup.chosen);
        }
        Event::KeyPress(e) => match keys::press(e).key {
            Some(Key::Escape) => popup.chosen = Some(0),
            Some(Key::Enter | Key::Space) => popup.chosen = choice(popup),
            Some(Key::Down) => popup.move_by(1),
            Some(Key::Up) => popup.move_by(-1),
            _ => {}
        },
        Event::KeyRelease(e) => keys::release(e),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_goes_from_one_choice_to_the_next_and_skips_lines() {
        super::super::install_for_tests();
        let entries = vec![Entry::new(4, "a", None), Entry::line(), Entry::new(7, "b", None).key("Ctrl+B")];
        let mut popup = Popup::new(entries, 1.0);
        let mut visited = Vec::new();
        for step in [1, 1, 1, -1, -1] {
            popup.move_by(step);
            visited.push(popup.entries[popup.hover.unwrap()].id);
        }
        assert_eq!(visited, [4, 7, 4, 7, 4]);
        assert_eq!(popup.at(Point::new(5, popup.rows[1].t + 1)), None);
        assert_eq!(popup.at(Point::new(5, popup.rows[2].t + 1)), Some(2));
    }
}
