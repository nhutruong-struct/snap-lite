//! A picture that stays in front of all windows, to compare or copy from while working in another app. Dragged like a window, zoomed
//! with the wheel, made see-through with Ctrl and the wheel, closed with a double click or Esc.

use std::cell::RefCell;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::icons::Glyph;
use snaplite_core::input::{Cursor, Key};
use snaplite_core::pixels::Bitmap;
use snaplite_core::scaling::Scaler;
use snaplite_core::{bar, strings};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{AtomEnum, KeyButMask, NotifyMode};

use super::clipboard::Content;
use super::menu::{self, Entry};
use super::pane::Pane;
use super::x::{self, Kind, x};
use super::{app, dialog, event_loop, files, keys, trim_memory};
use crate::export::Picture;
use crate::state::settings;

const EDGE: i32 = 1;
const MIN_SIZE: i32 = 24;
const MIN_OPACITY: i32 = 20;
/// Two clicks within so many milliseconds are a double click.
const DOUBLE_CLICK: u32 = 400;

struct Pin {
    pane: Pane,
    picture: Bitmap,
    /// Where it is on the screen, with its edge.
    at: Rect,
    /// So much of it at its first size: on Wayland the picture may have more pixels than the screen.
    base: (f32, f32),
    zoom: f32,
    /// In percent.
    opacity: i32,
    is_active: bool,
    /// Where it was taken hold of, from its corner.
    held: Option<Point>,
    last_click: u32,
}

thread_local!(static OPEN: RefCell<Vec<Pin>> = const { RefCell::new(Vec::new()) });

fn with<R>(window: u32, use_it: impl FnOnce(&mut Pin) -> R) -> Option<R> {
    OPEN.with(|open| open.try_borrow_mut().ok()?.iter_mut().find(|p| p.pane.window == window).map(use_it))
}

pub fn copy_of(image: &Bitmap, area: Rect) -> Bitmap {
    let mut picture = Bitmap::new(area.width(), area.height());
    for (y, row) in (area.t..area.b).zip(picture.chunks_exact_mut(area.width().max(1) as usize)) {
        row.copy_from_slice(image.row(area.l, y, area.width()));
    }
    picture
}

/// `at` is where the picture goes on the screen.
pub fn open(picture: Bitmap, at: Rect) {
    let (base, at) = ((at.width() as f32, at.height() as f32), at.inflate(EDGE));
    let Ok(pane) = Pane::new(Kind::Floating, "SnapLite", at) else { return };
    let window = pane.window;
    x::set_cursor(window, Cursor::Move);
    let mut pin = Pin { pane, picture, at, base, zoom: 1.0, opacity: 100, is_active: false, held: None, last_click: 0 };
    pin.paint();
    OPEN.with_borrow_mut(|open| open.push(pin));
    event_loop::listen(window, move |event| on_event(window, event));
    x::show(window);
    x::place(window, at); // some desktops choose a place of their own when it appears
}

fn close(window: u32) {
    let gone = OPEN.with_borrow_mut(|open| {
        let at = open.iter().position(|p| p.pane.window == window)?;
        Some(open.remove(at))
    });
    drop(gone);
    trim_memory();
}

impl Pin {
    fn paint(&mut self) {
        let edge = if self.is_active { bar::ACCENT } else { bar::INK_OFF };
        let (all, picture) = (Rect::new(0, 0, self.at.width(), self.at.height()), &self.picture);
        let inside = all.inflate(-EDGE);
        let size = (inside.width(), inside.height());
        // In rows, to need little memory.
        let scaler = (size != (picture.width(), picture.height())).then(|| Scaler::new((picture.width(), picture.height()), size));
        self.pane.paint(|s| {
            all.except(inside).for_each(|side| s.fill(side, edge));
            let mut row = Bitmap::new(inside.width(), 1);
            for y in 0..inside.height() {
                let to = s.row(EDGE, y + EDGE, inside.width());
                if let Some(scaler) = &scaler {
                    scaler.scale(picture, Point::default(), Rect::new(0, y, inside.width(), y + 1), &mut row);
                    to.copy_from_slice(&row);
                } else {
                    to.copy_from_slice(picture.row(0, y, inside.width()));
                }
            }
        });
    }
}

fn on_event(window: u32, event: &Event) {
    match event {
        Event::Expose(e) if e.count == 0 => _ = with(window, |p| p.pane.show_again()),
        Event::FocusIn(e) if e.mode != NotifyMode::GRAB => set_active(window, true),
        Event::FocusOut(e) if e.mode != NotifyMode::GRAB => {
            set_active(window, false);
            menu::close();
        }
        Event::ButtonPress(e) => {
            x().time.set(e.time);
            let ctrl = u16::from(e.state) & u16::from(KeyButMask::CONTROL) != 0;
            let mouse = Point::new(e.root_x.into(), e.root_y.into());
            match e.detail {
                1 => {
                    let is_second = with(window, |p| {
                        p.held = Some(Point::new(e.event_x.into(), e.event_y.into()));
                        e.time.wrapping_sub(std::mem::replace(&mut p.last_click, e.time)) < DOUBLE_CLICK
                    });
                    if is_second == Some(true) {
                        return close(window);
                    }
                    x::activate(window);
                }
                4 | 5 => {
                    let step = if e.detail == 4 { 1 } else { -1 };
                    match with(window, |p| p.opacity) {
                        Some(opacity) if ctrl => set_opacity(window, opacity + 10 * step),
                        _ => zoom_by(window, step, mouse),
                    }
                }
                _ => {}
            }
        }
        Event::MotionNotify(e) => {
            with(window, |p| {
                if let Some(held) = p.held {
                    let to = Point::new(e.root_x as i32 - held.x, e.root_y as i32 - held.y);
                    p.at = p.at.offset(to.x - p.at.l, to.y - p.at.t);
                    p.pane.place(p.at);
                    if p.at.width() > 8 {
                        p.last_click = 0; // it was dragged, not clicked
                    }
                }
            });
        }
        Event::ButtonRelease(e) => match e.detail {
            1 => _ = with(window, |p| p.held = None),
            3 => show_menu(window, Point::new(e.root_x.into(), e.root_y.into())),
            _ => {}
        },
        Event::KeyPress(e) => {
            let press = keys::press(e);
            key_down(window, &press);
        }
        Event::KeyRelease(e) => keys::release(e),
        // The desktop put it somewhere else.
        Event::ConfigureNotify(e) if e.response_type & 0x80 != 0 => {
            with(window, |p| {
                if p.held.is_none() {
                    p.at = Rect::from_size(e.x.into(), e.y.into(), p.at.width(), p.at.height());
                }
            });
        }
        Event::ClientMessage(e) if e.data.as_data32()[0] == x().atoms.WM_DELETE_WINDOW => close(window),
        _ => {}
    }
}

fn set_active(window: u32, on: bool) {
    with(window, |p| {
        if p.is_active != on {
            p.is_active = on;
            p.paint();
        }
    });
}

fn key_down(window: u32, press: &keys::Press) {
    let ctrl = press.held.command;
    match press.key {
        Some(Key::Escape) => close(window),
        Some(Key::Char('C')) if ctrl => copy(window),
        Some(Key::Char('S')) if ctrl => save(window),
        Some(Key::Char('0')) => set_zoom(window, 1.0, centre(window)),
        _ => match keys::character(press.symbol) {
            Some('+' | '=') => zoom_by(window, 1, centre(window)),
            Some('-') => zoom_by(window, -1, centre(window)),
            _ => match press.symbol {
                0xFFAB => zoom_by(window, 1, centre(window)), // of the number pad
                0xFFAD => zoom_by(window, -1, centre(window)),
                _ => {}
            },
        },
    }
}

fn centre(window: u32) -> Point {
    let r = with(window, |p| p.at).unwrap_or_default();
    Point::new((r.l + r.r) / 2, (r.t + r.b) / 2)
}

fn zoom_by(window: u32, steps: i32, at: Point) {
    if let Some(zoom) = with(window, |p| p.zoom) {
        set_zoom(window, zoom * 1.1f32.powi(steps), at);
    }
}

/// The zoom that is taken when so much is asked for.
fn allowed_zoom(before: f32, wanted: f32, width: i32, height: i32) -> f32 {
    // Back to the exact size when passing it, or the text would stay a little blurred.
    let passes = (before < 1.0 && wanted > 1.0) || (before > 1.0 && wanted < 1.0) || (wanted - 1.0).abs() < 0.03;
    let smallest = (MIN_SIZE as f32 / width.min(height).max(1) as f32).min(1.0);
    if passes { 1.0 } else { wanted.clamp(smallest.max(0.1), 8.0) }
}

/// What is at a point of the screen stays there.
fn set_zoom(window: u32, wanted: f32, at: Point) {
    with(window, |p| {
        let zoom = allowed_zoom(p.zoom, wanted, p.base.0 as i32, p.base.1 as i32);
        let change = zoom / std::mem::replace(&mut p.zoom, zoom);
        let kept = |at: i32, start: i32| at - ((at - start) as f32 * change) as i32;
        let (w, h) = ((p.base.0 * zoom).round() as i32, (p.base.1 * zoom).round() as i32);
        p.at = Rect::from_size(kept(at.x, p.at.l), kept(at.y, p.at.t), w + 2 * EDGE, h + 2 * EDGE);
        p.pane.place(p.at);
        p.paint();
    });
}

fn set_opacity(window: u32, percent: i32) {
    let percent = percent.clamp(MIN_OPACITY, 100);
    with(window, |p| p.opacity = percent);
    let x = x();
    let value = (u32::MAX as f64 * percent as f64 / 100.0) as u32;
    x.set_numbers(window, x.atoms._NET_WM_WINDOW_OPACITY, AtomEnum::CARDINAL, &[value]);
    x.flush();
}

fn copy(window: u32) {
    let content = with(window, |p| Content::picture(&p.picture, p.picture.bounds())).flatten();
    if !content.is_some_and(Content::hand_over) {
        dialog::message(window, strings::clipboard_busy());
    }
}

fn save(window: u32) {
    let Some((path, format)) = files::image_path(window, &settings(|s| s.clone())) else { return };
    if let Some(picture) = with(window, |p| Picture::new(&p.picture, p.picture.bounds())) {
        app::save_in_background(picture, path, format, None);
    }
}

fn show_menu(window: u32, at: Point) {
    const COPY: i32 = 1;
    const SAVE: i32 = 2;
    const FULL_SIZE: i32 = 3;
    const OPAQUE: i32 = 4;
    const HALF_OPAQUE: i32 = 5;
    const CLOSE: i32 = 6;
    const CLOSE_ALL: i32 = 7;
    let Some((zoom, opacity)) = with(window, |p| (p.zoom, p.opacity)) else { return };
    let open: Vec<u32> = OPEN.with_borrow(|open| open.iter().map(|p| p.pane.window).collect());
    let mut entries = vec![
        Entry::new(COPY, strings::copy_short(), Some(Glyph::Copy)).key("Ctrl+C"),
        Entry::new(SAVE, strings::save_short(), Some(Glyph::Save)).key("Ctrl+S"),
        Entry::line(),
        Entry::new(FULL_SIZE, strings::pin_full_size(), None).key("0").checked(zoom == 1.0),
        Entry::new(OPAQUE, strings::pin_opaque(), None).checked(opacity == 100),
        Entry::new(HALF_OPAQUE, strings::pin_see_through(), None).checked(opacity < 100),
        Entry::line(),
        Entry::new(CLOSE, strings::pin_close(), Some(Glyph::Close)).key("Esc"),
    ];
    if open.len() > 1 {
        entries.push(Entry::new(CLOSE_ALL, strings::pin_close_all(), None));
    }
    match menu::show(entries, at) {
        COPY => copy(window),
        SAVE => save(window),
        FULL_SIZE => set_zoom(window, 1.0, centre(window)),
        OPAQUE => set_opacity(window, 100),
        HALF_OPAQUE => set_opacity(window, 50),
        CLOSE => close(window),
        CLOSE_ALL => open.into_iter().for_each(close),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_stops_at_the_exact_size_and_at_the_ends() {
        assert_eq!(allowed_zoom(0.95, 1.045, 400, 300), 1.0);
        assert_eq!(allowed_zoom(1.05, 0.95, 400, 300), 1.0);
        assert_eq!(allowed_zoom(1.0, 1.02, 400, 300), 1.0);
        assert_eq!(allowed_zoom(1.0, 1.1, 400, 300), 1.1);
        assert_eq!(allowed_zoom(7.9, 9.0, 400, 300), 8.0);
        assert_eq!(allowed_zoom(0.2, 0.01, 400, 300), 0.1);
        assert_eq!(allowed_zoom(0.5, 0.2, 400, 48), 0.5); // no smaller than the mouse can hold
        assert_eq!(allowed_zoom(1.0, 0.5, 10, 10), 1.0);
    }
}
