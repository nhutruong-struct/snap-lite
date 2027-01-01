//! A picture that stays in front of all windows, to compare or copy from while working in another app. Dragged like a window, zoomed
//! with the wheel, made see-through with ⌘ or Control and the wheel, closed with a double click or Esc.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2_app_kit::NSEvent;
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use snaplite_core::app::hotkey::{Hotkey, Modifiers};
use snaplite_core::corners::Cutout;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::icons::Glyph;
use snaplite_core::input::{Cursor, Key};
use snaplite_core::pixels::Bitmap;
use snaplite_core::scaling::Scaler;
use snaplite_core::{bar, strings};

use super::clipboard::Content;
use super::keys::Press;
use super::menu::{self, Entry};
use super::pane::{Look, Pane};
use super::view::{self, At, Mouse, Owner, View};
use super::{app, dialog, files, trim_memory};
use crate::export::Picture;
use crate::state::settings;

/// Around the picture, in pixels.
const EDGE: i32 = 1;
/// In points.
const MIN_SIZE: f64 = 24.0;
const MIN_OPACITY: i32 = 20;

struct Pin {
    number: u32,
    pane: Pane,
    picture: Bitmap,
    /// What is transparent once it is copied or saved.
    cutout: Cutout,
    /// Pixels of the picture for each point at its first size.
    scale: f32,
    /// How large it is at its first size, in points and without the edge.
    base: CGSize,
    zoom: f64,
    /// In percent.
    opacity: i32,
    is_active: bool,
    /// Where it was taken hold of, from its corner.
    held: Option<CGPoint>,
}

thread_local! {
    static OPEN: RefCell<Vec<Pin>> = const { RefCell::new(Vec::new()) };
    static COUNT: Cell<u32> = const { Cell::new(0) };
}

fn with<R>(number: u32, use_it: impl FnOnce(&mut Pin) -> R) -> Option<R> {
    OPEN.with(|open| open.try_borrow_mut().ok()?.iter_mut().find(|p| p.number == number).map(use_it))
}

pub fn copy_of(image: &Bitmap, area: Rect) -> Bitmap {
    let mut picture = Bitmap::new(area.width(), area.height());
    for (y, row) in (area.t..area.b).zip(picture.chunks_exact_mut(area.width().max(1) as usize)) {
        row.copy_from_slice(image.row(area.l, y, area.width()));
    }
    picture
}

fn with_edge(r: CGRect, scale: f64) -> CGRect {
    let edge = EDGE as f64 / scale;
    let size = CGSize::new(r.size.width + 2.0 * edge, r.size.height + 2.0 * edge);
    CGRect::new(CGPoint::new(r.origin.x - edge, r.origin.y - edge), size)
}

/// `at` is where the picture goes, as AppKit counts; `scale` is how many of its pixels are one point.
pub fn open(picture: Bitmap, cutout: Cutout, at: CGRect, scale: f32) {
    let number = COUNT.get() + 1;
    COUNT.set(number);
    let pane = Pane::new(Box::new(Shown(number)), with_edge(at, scale as f64), Look::default());
    pane.show();
    let pin = Pin { number, pane, picture, cutout, scale, base: at.size, zoom: 1.0, opacity: 100, is_active: false, held: None };
    OPEN.with_borrow_mut(|open| open.push(pin));
}

fn close(number: u32) {
    let gone = OPEN.with_borrow_mut(|open| {
        let at = open.iter().position(|p| p.number == number)?;
        Some(open.remove(at))
    });
    drop(gone); // after the list is free again: it hears that the keys are gone
    view::set_cursor(Cursor::Arrow);
    trim_memory();
}

/// A pin as its view sees it.
struct Shown(u32);

impl Owner for Shown {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        with(self.0, |p| p.paint(area, to));
    }

    fn mouse(&self, what: Mouse, at: At) {
        let (number, mouse) = (self.0, NSEvent::mouseLocation());
        match what {
            Mouse::Down if at.clicks == 2 => return close(number),
            Mouse::Down => {
                with(number, |p| {
                    let corner = p.pane.frame().origin;
                    p.held = Some(CGPoint::new(mouse.x - corner.x, mouse.y - corner.y));
                });
            }
            Mouse::Move => {
                let moved = with(number, |p| {
                    let held = p.held?;
                    let frame = CGRect::new(CGPoint::new(mouse.x - held.x, mouse.y - held.y), p.pane.frame().size);
                    Some((p.pane.panel.clone(), frame))
                });
                if let Some((panel, frame)) = moved.flatten() {
                    panel.setFrameOrigin(frame.origin);
                }
            }
            Mouse::Up => _ = with(number, |p| p.held = None),
            Mouse::RightUp => return show_menu(number),
            Mouse::Wheel(steps) => match with(number, |p| (p.opacity, p.zoom)) {
                Some((opacity, _)) if at.command => set_opacity(number, opacity + 10 * steps),
                Some((_, zoom)) => set_zoom(number, zoom * 1.1f64.powi(steps), mouse),
                None => {}
            },
            Mouse::Left => {
                view::set_cursor(Cursor::Arrow);
                return;
            }
        }
        view::set_cursor(Cursor::Move);
    }

    fn key(&self, press: Press) -> bool {
        let (number, command) = (self.0, press.held.command);
        let zoom = with(number, |p| p.zoom).unwrap_or(1.0);
        match (press.key, press.typed) {
            (Some(Key::Escape), _) => close(number),
            (Some(Key::Char('W')), _) if command => close(number),
            (Some(Key::Char('C')), _) if command => copy(number),
            (Some(Key::Char('S')), _) if command => save(number),
            (Some(Key::Char('0')), _) => set_zoom(number, 1.0, centre(number)),
            (_, Some('+' | '=')) => set_zoom(number, zoom * 1.1, centre(number)),
            (_, Some('-')) => set_zoom(number, zoom / 1.1, centre(number)),
            _ => return false,
        }
        true
    }

    fn activated(&self, on: bool) {
        // Not while it closes: the list is in use then.
        let view = with(self.0, |p| (std::mem::replace(&mut p.is_active, on) != on).then(|| p.pane.view.clone()));
        repaint(view.flatten());
    }
}

fn repaint(view: Option<Retained<View>>) {
    if let Some(view) = view {
        view.repaint_all();
    }
}

impl Pin {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        let all = self.pane.view.size();
        let (inside, edge) = (all.inflate(-EDGE), if self.is_active { bar::ACCENT } else { bar::INK_OFF });
        let s = &mut to.surface_for(area);
        all.except(inside).for_each(|side| s.fill(side, edge));
        let seen = inside.intersect(area);
        if seen.is_empty() {
            return;
        }
        let (size, own) = ((inside.width(), inside.height()), (self.picture.width(), self.picture.height()));
        let scaler = (size != own).then(|| Scaler::new(own, size));
        // In rows, to need little memory.
        let mut row = Bitmap::new(seen.width(), 1);
        for y in seen.t..seen.b {
            let (from, to) = (seen.offset(-EDGE, -EDGE).l, s.row(seen.l, y, seen.width()));
            if let Some(scaler) = &scaler {
                scaler.scale(&self.picture, Point::default(), Rect::new(from, y - EDGE, from + seen.width(), y - EDGE + 1), &mut row);
                to.copy_from_slice(&row);
            } else {
                to.copy_from_slice(self.picture.row(from, y - EDGE, seen.width()));
            }
        }
    }
}

fn centre(number: u32) -> CGPoint {
    with(number, |p| p.pane.frame().mid()).unwrap_or(CGPoint::ZERO)
}

/// The zoom that is taken when so much is asked for.
fn allowed_zoom(before: f64, wanted: f64, size: CGSize) -> f64 {
    // Back to the exact size when passing it, or the text would stay a little blurred.
    let passes = (before < 1.0 && wanted > 1.0) || (before > 1.0 && wanted < 1.0) || (wanted - 1.0).abs() < 0.03;
    let smallest = (MIN_SIZE / size.width.min(size.height).max(1.0)).min(1.0);
    if passes { 1.0 } else { wanted.clamp(smallest.max(0.1), 8.0) }
}

/// What is at a point of the screen stays there.
fn set_zoom(number: u32, wanted: f64, at: CGPoint) {
    let changed = with(number, |p| {
        let zoom = allowed_zoom(p.zoom, wanted, p.base);
        let change = zoom / std::mem::replace(&mut p.zoom, zoom);
        let (scale, frame) = (p.pane.view.scale(), p.pane.frame());
        // On whole pixels.
        let whole = |v: f64| (v * scale).round() / scale;
        let kept = |at: f64, start: f64| whole(at - (at - start) * change);
        let edge = 2.0 * EDGE as f64 / scale;
        let size = CGSize::new(whole(p.base.width * zoom) + edge, whole(p.base.height * zoom) + edge);
        (p.pane.panel.clone(), CGRect::new(CGPoint::new(kept(at.x, frame.origin.x), kept(at.y, frame.origin.y)), size))
    });
    if let Some((panel, frame)) = changed {
        panel.setFrame_display(frame, false);
        repaint(with(number, |p| p.pane.view.clone()));
    }
}

fn set_opacity(number: u32, percent: i32) {
    with(number, |p| {
        p.opacity = percent.clamp(MIN_OPACITY, 100);
        p.pane.panel.setAlphaValue(p.opacity as f64 / 100.0);
    });
}

fn copy(number: u32) {
    let content = with(number, |p| Content::cut_picture(&p.picture, p.picture.bounds(), p.scale, &p.cutout)).flatten();
    if !content.is_some_and(Content::hand_over) {
        dialog::message(strings::clipboard_busy());
    }
}

fn save(number: u32) {
    let Some((path, format)) = files::image_path(&settings(|s| s.clone())) else { return };
    let picture = |p: &mut Pin| {
        let all = p.picture.bounds();
        Picture::new(&p.picture, all).with_cutout(&p.cutout, &p.picture, all).with_scale(p.scale)
    };
    if let Some(picture) = with(number, picture) {
        app::save_in_background(picture, path, format, None);
    }
}

fn show_menu(number: u32) {
    const COPY: isize = 1;
    const SAVE: isize = 2;
    const FULL_SIZE: isize = 3;
    const OPAQUE: isize = 4;
    const HALF_OPAQUE: isize = 5;
    const CLOSE: isize = 6;
    const CLOSE_ALL: isize = 7;
    let Some((zoom, opacity)) = with(number, |p| (p.zoom, p.opacity)) else { return };
    let open: Vec<u32> = OPEN.with_borrow(|open| open.iter().map(|p| p.number).collect());
    let key = |c| Hotkey::new(Modifiers::WIN, Key::Char(c));
    let alone = |key| Hotkey::new(Modifiers::NONE, key);
    let mut entries = vec![
        Entry::new(COPY, strings::copy_short(), Some(Glyph::Copy)).key(key('C')),
        Entry::new(SAVE, strings::save_short(), Some(Glyph::Save)).key(key('S')),
        Entry::line(),
        Entry::new(FULL_SIZE, strings::pin_full_size(), None).key(alone(Key::Char('0'))).checked(zoom == 1.0),
        Entry::new(OPAQUE, strings::pin_opaque(), None).checked(opacity == 100),
        Entry::new(HALF_OPAQUE, strings::pin_see_through(), None).checked(opacity < 100),
        Entry::line(),
        Entry::new(CLOSE, strings::pin_close(), Some(Glyph::Close)).key(alone(Key::Escape)),
    ];
    if open.len() > 1 {
        entries.push(Entry::new(CLOSE_ALL, strings::pin_close_all(), None));
    }
    match menu::show(&entries) {
        COPY => copy(number),
        SAVE => save(number),
        FULL_SIZE => set_zoom(number, 1.0, centre(number)),
        OPAQUE => set_opacity(number, 100),
        HALF_OPAQUE => set_opacity(number, 50),
        CLOSE => close(number),
        CLOSE_ALL => open.into_iter().for_each(close),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_stops_at_the_exact_size_and_at_the_ends() {
        let zoom = |before, wanted, w, h| allowed_zoom(before, wanted, CGSize::new(w, h));
        assert_eq!(zoom(0.95, 1.045, 400.0, 300.0), 1.0);
        assert_eq!(zoom(1.05, 0.95, 400.0, 300.0), 1.0);
        assert_eq!(zoom(1.0, 1.02, 400.0, 300.0), 1.0);
        assert_eq!(zoom(1.0, 1.1, 400.0, 300.0), 1.1);
        assert_eq!(zoom(7.9, 9.0, 400.0, 300.0), 8.0);
        assert_eq!(zoom(0.2, 0.01, 400.0, 300.0), 0.1);
        assert_eq!(zoom(0.5, 0.2, 400.0, 48.0), 0.5); // no smaller than the mouse can hold
        assert_eq!(zoom(1.0, 0.5, 10.0, 10.0), 1.0);
    }
}
