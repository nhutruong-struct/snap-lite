//! Draws shapes straight into the image and keeps the pixels they changed, so undo is a copy and repainting stays fast however
//! many shapes there are.

use crate::geometry::Rect;
use crate::pixels::Bitmap;

use super::shapes::{Form, Shape};

/// Side of the squares in which pixels are kept. An arrow across a large screen touches few of those in the box around it.
const TILE: i32 = 64;
/// How many rows are drawn at a time: a copy of these is all the memory that drawing needs for a moment.
const BAND: i32 = 4 * TILE;

struct Entry {
    shape: Shape,
    area: Rect,
    /// The squares that the shape changed, one after the other in `before`.
    tiles: Vec<Rect>,
    before: Vec<u32>,
}

pub struct History {
    done: Vec<Entry>,
    undone: Vec<Shape>,
    pixels: usize,
    max_pixels: usize,
    dropped_step: i32,
}

impl Default for History {
    fn default() -> Self {
        Self::new(256 << 20)
    }
}

impl History {
    pub fn new(max_bytes: usize) -> Self {
        Self { done: Vec::new(), undone: Vec::new(), pixels: 0, max_pixels: max_bytes / 4, dropped_step: 0 }
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// The highest number drawn with the step tool so far, or 0.
    pub fn last_step(&self) -> i32 {
        self.done.iter().map(|e| step_of(&e.shape)).max().unwrap_or(0).max(self.dropped_step)
    }

    /// Draws the shape and returns the changed area.
    pub fn apply(&mut self, image: &mut Bitmap, shape: Shape) -> Rect {
        self.undone.clear();
        self.commit(image, shape)
    }

    pub fn undo(&mut self, image: &mut Bitmap) -> Rect {
        let Some(e) = self.done.pop() else { return Rect::default() };
        let mut s = image.surface();
        let mut before = &e.before[..];
        for tile in e.tiles {
            for y in tile.t..tile.b {
                let (row, rest) = before.split_at(tile.width() as usize);
                s.row(tile.l, y, tile.width()).copy_from_slice(row);
                before = rest;
            }
        }
        self.pixels -= e.before.len();
        self.undone.push(e.shape);
        e.area
    }

    pub fn redo(&mut self, image: &mut Bitmap) -> Rect {
        match self.undone.pop() {
            Some(shape) => self.commit(image, shape),
            None => Rect::default(),
        }
    }

    fn commit(&mut self, image: &mut Bitmap, shape: Shape) -> Rect {
        let area = shape.bounds().intersect(image.bounds());
        if area.is_empty() {
            return area;
        }
        let (mut tiles, mut before) = (Vec::new(), Vec::new());
        // Hiding something reads the picture around each pixel, so it is done in one piece; all of it changes anyway.
        let whole = matches!(shape, Shape::Stretched { form: Form::Pixelate { .. }, .. });
        let band_height = if whole { area.height() } else { BAND };
        for top in (area.t..area.b).step_by(band_height as usize) {
            let band = Rect::from_size(area.l, top, area.width(), band_height).intersect(area);
            let was: Vec<u32> = (band.t..band.b).flat_map(|y| image.row(band.l, y, band.width())).copied().collect();
            shape.draw(&mut image.surface().clip(band), None);
            let row_before = |y: i32, l: i32, w: i32| {
                let start = ((y - band.t) * band.width() + l - band.l) as usize;
                &was[start..start + w as usize]
            };
            for t in (band.t..band.b).step_by(TILE as usize) {
                for l in (band.l..band.r).step_by(TILE as usize) {
                    let tile = Rect::from_size(l, t, TILE, TILE).intersect(band);
                    let w = tile.width();
                    if (tile.t..tile.b).any(|y| image.row(l, y, w) != row_before(y, l, w)) {
                        tiles.push(tile);
                        (tile.t..tile.b).for_each(|y| before.extend_from_slice(row_before(y, l, w)));
                    }
                }
            }
        }
        before.shrink_to_fit();
        self.pixels += before.len();
        self.done.push(Entry { shape, area, tiles, before });
        while self.pixels > self.max_pixels && self.done.len() > 1 {
            let oldest = self.done.remove(0);
            self.pixels -= oldest.before.len();
            self.dropped_step = self.dropped_step.max(step_of(&oldest.shape)); // it stays in the picture
        }
        area
    }
}

fn step_of(shape: &Shape) -> i32 {
    if let Shape::Step { number, .. } = shape { *number } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;

    fn boxed(from: i32, to: i32) -> Shape {
        let mut shape = Shape::stretched(Form::Box, Point::new(from, from), 0xFF00_FF00, 3.0);
        shape.drag_to(Point::new(to, to), false);
        shape
    }

    #[test]
    fn undo_memory_is_limited_but_the_last_step_always_remains() {
        let mut image = Bitmap::new(200, 200);
        let mut history = History::new(100_000);
        for i in 0..10 {
            history.apply(&mut image, Shape::stretched(Form::Box, Point::default(), 0xFFFF_0000, 3.0 + i as f32));
        }
        for i in 0..3 {
            history.apply(&mut image, boxed(10 + i, 190 - i)); // each in its own place, or nothing would change
        }
        assert!(!history.undo(&mut image).is_empty());
        assert!(!history.can_undo());
    }

    #[test]
    fn numbers_go_on_after_the_first_ones_can_no_longer_be_undone() {
        let mut image = Bitmap::new(200, 200);
        let mut history = History::new(100_000);
        for number in 1..=3 {
            history.apply(&mut image, Shape::Step { center: Point::new(40 * number, 40), number, color: 0xFFFF_0000, radius: 10.0 });
        }
        history.apply(&mut image, boxed(10, 190));
        assert_eq!(history.last_step(), 3);
        history.undo(&mut image);
        assert!(!history.can_undo());
        assert_eq!(history.last_step(), 3);
    }

    #[test]
    fn a_long_line_keeps_only_the_pixels_near_it() {
        let mut image = Bitmap::new(3840, 2160);
        image.iter_mut().enumerate().for_each(|(i, p)| *p = i as u32 & 0xFF_FFFF);
        let was = image.to_vec();
        let mut history = History::default();
        let mut line = Shape::stretched(Form::Line, Point::new(5, 5), 0xFFFF_0000, 6.0);
        line.drag_to(Point::new(3800, 2100), false);
        history.apply(&mut image, line);
        assert!(history.pixels < 3840 * 2160 / 10, "{} pixels", history.pixels);
        let drawn = image.to_vec();
        history.undo(&mut image);
        assert!(image[..] == was[..]);
        history.redo(&mut image);
        assert!(image[..] == drawn[..]);
    }
}
