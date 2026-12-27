//! A small window that is painted as a whole: menus, messages, the bar while recording.

use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Surface;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{ClipOrdering, ConfigureWindowAux, ConnectionExt as _, Rectangle};

use super::picture::Picture;
use super::x::{self, Kind, x};

pub struct Pane {
    pub window: u32,
    picture: Picture,
    kind: Kind,
}

impl Pane {
    /// Not shown yet.
    pub fn new(kind: Kind, title: &str, area: Rect) -> Result<Self, String> {
        let window = x::create_window(kind, title, area)?;
        Ok(Self { window, picture: Self::picture(kind, area), kind })
    }

    fn picture(kind: Kind, area: Rect) -> Picture {
        let (w, h) = (area.width().max(1), area.height().max(1));
        if kind == Kind::Transparent && x().has_transparency() { Picture::transparent(w, h) } else { Picture::new(w, h) }
    }

    pub fn paint(&mut self, draw: impl FnOnce(&mut Surface)) {
        draw(&mut self.picture.bitmap.surface());
        self.show_again();
    }

    /// Something was in front of it.
    pub fn show_again(&self) {
        self.picture.show(self.window, self.picture.bitmap.bounds());
    }

    pub fn place(&mut self, area: Rect) {
        if (area.width(), area.height()) != (self.picture.bitmap.width(), self.picture.bitmap.height()) {
            self.picture = Self::picture(self.kind, area);
            if matches!(self.kind, Kind::Dialog | Kind::Floating) {
                x::fix_size(self.window, area);
            }
        }
        x::place(self.window, area);
    }

    /// Another size at the same place. It has to be painted again.
    pub fn resize(&mut self, width: i32, height: i32) {
        self.picture = Self::picture(self.kind, Rect::from_size(0, 0, width, height));
        x::fix_size(self.window, Rect::from_size(0, 0, width, height));
        let to = ConfigureWindowAux::new().width(width.max(1) as u32).height(height.max(1) as u32);
        let _ = x().conn.configure_window(self.window, &to);
    }

    pub fn size(&self) -> (i32, i32) {
        (self.picture.bitmap.width(), self.picture.bitmap.height())
    }

    /// Cuts its corners off.
    pub fn round(&self, radius: i32) {
        let (w, h) = (self.picture.bitmap.width(), self.picture.bitmap.height());
        let rows: Vec<Rectangle> = rounded(w, h, radius)
            .into_iter()
            .map(|r| Rectangle { x: r.l as i16, y: r.t as i16, width: r.width() as u16, height: r.height() as u16 })
            .collect();
        for part in [shape::SK::BOUNDING, shape::SK::CLIP] {
            let _ = x().conn.shape_rectangles(shape::SO::SET, part, ClipOrdering::UNSORTED, self.window, 0, 0, &rows);
        }
    }

    /// Lets the mouse through to what is below.
    pub fn ignore_mouse(&self) {
        let _ = x().conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, self.window, 0, 0, &[]);
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        x::destroy(self.window);
    }
}

/// A rectangle with round corners, as rows.
fn rounded(w: i32, h: i32, radius: i32) -> Vec<Rect> {
    let radius = radius.min(w / 2).min(h / 2);
    let mut all = vec![Rect::new(0, radius, w, h - radius)];
    for y in 0..radius {
        let up = radius as f32 - y as f32 - 0.5;
        let inset = (radius as f32 - ((radius * radius) as f32 - up * up).sqrt()).round() as i32;
        all.extend([Rect::new(inset, y, w - inset, y + 1), Rect::new(inset, h - 1 - y, w - inset, h - y)]);
    }
    all.retain(|r| !r.is_empty());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_window_is_a_circle_and_covers_every_row_once() {
        let rows = rounded(100, 100, 50);
        let area: i32 = rows.iter().map(|r| r.width() * r.height()).sum();
        assert!((area as f32 - 7854.0).abs() < 60.0, "{area}");
        let mut seen: Vec<i32> = rounded(60, 40, 8).iter().flat_map(|r| r.t..r.b).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..40).collect::<Vec<_>>());
    }
}
