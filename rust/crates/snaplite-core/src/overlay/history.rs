//! The marks on the picture. They are drawn straight into the image, so repainting stays fast however many there are. Where a
//! mark changed something, the pixels are kept as they were captured, in squares: undo, moving and deleting put those back where
//! a mark was and draw again, from the bottom up, the marks that lie there. So a mark below or above one that moves, and what
//! hides or highlights what is under it, always look as if all of them had been drawn in that order.

use crate::geometry::{Point, Rect};
use crate::pixels::Bitmap;

use super::shapes::{Form, Shape};

/// Side of the squares in which pixels are kept. An arrow across a large screen touches few of those in the box around it.
const TILE: i32 = 64;
/// How many rows are drawn at a time: a copy of these is all the memory that drawing needs for a moment.
const BAND: i32 = 4 * TILE;

/// Names a mark for as long as it exists, also while it is deleted and can still come back.
pub type MarkId = u32;

struct Mark {
    id: MarkId,
    shape: Shape,
    /// Deleted or undone marks are kept for as long as undo or redo can bring them back.
    shown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Add(MarkId),
    Delete(MarkId),
    Move { id: MarkId, dx: i32, dy: i32, by_key: bool },
}

impl Step {
    fn mark(self) -> MarkId {
        match self {
            Self::Add(id) | Self::Delete(id) | Self::Move { id, .. } => id,
        }
    }
}

pub struct History {
    /// From the bottom to the top.
    marks: Vec<Mark>,
    done: Vec<Step>,
    undone: Vec<Step>,
    next_id: MarkId,
    original: Original,
    max_pixels: usize,
    dropped_step: i32,
}

impl Default for History {
    fn default() -> Self {
        Self::new(256 << 20)
    }
}

impl History {
    /// `max_bytes` is for the pixels kept as they were captured. Beyond it the oldest marks become part of the picture: they can no
    /// longer be undone, moved or deleted. The last one always can.
    pub fn new(max_bytes: usize) -> Self {
        Self {
            marks: Vec::new(),
            done: Vec::new(),
            undone: Vec::new(),
            next_id: 1,
            original: Original::default(),
            max_pixels: max_bytes / 4,
            dropped_step: 0,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// The highest number of the step tool in the picture, or 0. Numbers that were deleted are free again only at the end.
    pub fn last_step(&self) -> i32 {
        self.shown().map(|m| step_of(&m.shape)).max().unwrap_or(0).max(self.dropped_step)
    }

    /// The mark on top of all others.
    pub fn last(&self) -> Option<&Shape> {
        self.shown().last().map(|m| &m.shape)
    }

    /// Draws the shape on top of the others and returns the changed area.
    pub fn apply(&mut self, image: &mut Bitmap, shape: Shape) -> Rect {
        let area = self.original.draw(image, &shape, image.bounds());
        if area.is_empty() {
            return area;
        }
        self.forget_undone();
        let id = self.next_id;
        self.next_id += 1;
        self.marks.push(Mark { id, shape, shown: true });
        self.done.push(Step::Add(id));
        self.limit(image, None);
        area
    }

    pub fn undo(&mut self, image: &mut Bitmap) -> Rect {
        let Some(step) = self.done.pop() else { return Rect::default() };
        self.undone.push(step);
        match step {
            Step::Add(id) => self.show(image, id, false),
            Step::Delete(id) => self.show(image, id, true),
            Step::Move { id, dx, dy, .. } => self.shift(image, id, -dx, -dy).into_iter().fold(Rect::default(), |all, r| all.union(r)),
        }
    }

    pub fn redo(&mut self, image: &mut Bitmap) -> Rect {
        let Some(step) = self.undone.pop() else { return Rect::default() };
        self.done.push(step);
        match step {
            Step::Add(id) => self.show(image, id, true),
            Step::Delete(id) => self.show(image, id, false),
            Step::Move { id, dx, dy, .. } => self.shift(image, id, dx, dy).into_iter().fold(Rect::default(), |all, r| all.union(r)),
        }
    }

    /// The topmost mark in the picture that a point is on, or near enough to.
    pub fn mark_at(&self, p: Point, tolerance: f32) -> Option<MarkId> {
        self.shown().rev().find(|m| m.shape.hit(p, tolerance)).map(|m| m.id)
    }

    /// Every pixel that a mark in the picture can touch; empty when it is not in the picture.
    pub fn bounds_of(&self, id: MarkId) -> Rect {
        self.shown().find(|m| m.id == id).map_or(Rect::default(), |m| m.shape.bounds())
    }

    /// Whether a mark changed a pixel of the image.
    pub fn is_drawn_on(&self, image: &Bitmap, p: Point) -> bool {
        self.original.tiles_in(Rect::at(p)).any(|(i, tile)| {
            let kept = self.original.tiles[i].as_ref();
            kept.is_some_and(|kept| kept[((p.y - tile.t) * tile.width() + p.x - tile.l) as usize] != image.at(p))
        })
    }

    /// Takes a mark out of the picture, so that undo can bring it back. Returns the changed area.
    pub fn delete(&mut self, image: &mut Bitmap, id: MarkId) -> Rect {
        if self.bounds_of(id).is_empty() {
            return Rect::default();
        }
        self.forget_undone();
        self.done.push(Step::Delete(id));
        self.show(image, id, false)
    }

    /// Moves a mark without remembering it, while it is dragged; [`Self::moved`] does once it is let go. Returns the areas that
    /// changed: where it was and where it is now.
    pub fn move_by(&mut self, image: &mut Bitmap, id: MarkId, dx: i32, dy: i32) -> Vec<Rect> {
        let changed = self.shift(image, id, dx, dy);
        self.limit(image, Some(id)); // where it comes to, more may be kept
        changed
    }

    /// Remembers that a mark was moved, for undo. Moves by keys, one after the other, are undone together.
    pub fn moved(&mut self, id: MarkId, dx: i32, dy: i32, by_key: bool) {
        if dx == 0 && dy == 0 {
            return;
        }
        self.forget_undone();
        if let Some(Step::Move { id: last, dx: x, dy: y, by_key: true }) = self.done.last_mut()
            && *last == id
            && by_key
        {
            (*x, *y) = (*x + dx, *y + dy);
            return;
        }
        self.done.push(Step::Move { id, dx, dy, by_key });
    }

    /// What is in the picture, from the bottom up.
    #[cfg(test)]
    pub fn shapes(&self) -> Vec<Shape> {
        self.shown().map(|m| m.shape.clone()).collect()
    }

    fn shown(&self) -> impl DoubleEndedIterator<Item = &Mark> {
        self.marks.iter().filter(|m| m.shown)
    }

    fn show(&mut self, image: &mut Bitmap, id: MarkId, shown: bool) -> Rect {
        let Some(mark) = self.marks.iter_mut().find(|m| m.id == id) else { return Rect::default() };
        mark.shown = shown;
        let parts = mark.shape.parts();
        parts.into_iter().fold(Rect::default(), |all, part| all.union(self.redraw(image, part)))
    }

    /// Only where the mark was or is: along the sides of a large box, for example, not in its middle.
    fn shift(&mut self, image: &mut Bitmap, id: MarkId, dx: i32, dy: i32) -> Vec<Rect> {
        let Some(mark) = self.marks.iter_mut().find(|m| m.id == id && m.shown) else { return Vec::new() };
        if dx == 0 && dy == 0 {
            return Vec::new();
        }
        let from = mark.shape.parts();
        mark.shape.offset(dx, dy);
        let to = mark.shape.parts();
        let mut changed = Vec::new();
        for (a, b) in from.into_iter().zip(to) {
            if a.intersects(b) {
                changed.push(self.redraw(image, a.union(b)));
            } else {
                changed.extend([self.redraw(image, a), self.redraw(image, b)]);
            }
        }
        changed
    }

    /// Makes the picture right in an area again: as captured, with every mark in it drawn from the bottom up. Returns the area,
    /// which grows to whole blocks of what hides what is under it.
    fn redraw(&mut self, image: &mut Bitmap, area: Rect) -> Rect {
        let mut area = area.intersect(image.bounds());
        if area.is_empty() {
            return area;
        }
        loop {
            let mut grown = area;
            for m in self.marks.iter().filter(|m| m.shown) {
                if let Shape::Stretched { form: Form::Pixelate { block }, .. } = m.shape {
                    let bounds = m.shape.bounds().intersect(image.bounds());
                    let part = bounds.intersect(grown);
                    if !part.is_empty() {
                        let up = |v: i32| (v + block - 1) / block * block;
                        let cells = Rect::new(part.l / block * block, part.t / block * block, up(part.r), up(part.b));
                        grown = grown.union(cells.intersect(bounds));
                    }
                }
            }
            if grown == area {
                break;
            }
            area = grown;
        }
        self.original.restore(image, area);
        let Self { marks, original, .. } = self;
        for m in marks.iter().filter(|m| m.shown && m.shape.bounds().intersects(area)) {
            original.draw(image, &m.shape, area);
        }
        area
    }

    /// A new step makes the ones that were undone unreachable, and the marks that only those could bring back.
    fn forget_undone(&mut self) {
        let undone = std::mem::take(&mut self.undone);
        let done = &self.done;
        let needed = |id: MarkId| done.iter().any(|s| s.mark() == id);
        self.marks.retain(|m| m.shown || needed(m.id) || !undone.iter().any(|s| s.mark() == m.id));
    }

    /// `moving` is never flattened, nor what is above it.
    fn limit(&mut self, image: &mut Bitmap, moving: Option<MarkId>) {
        while self.original.pixels > self.max_pixels && self.marks.len() > 1 && Some(self.marks[0].id) != moving {
            self.flatten_bottom(image);
        }
    }

    /// The lowest mark becomes part of the picture as captured: what is seen does not change, but its pixels need not be kept.
    fn flatten_bottom(&mut self, image: &mut Bitmap) {
        let mark = self.marks.remove(0);
        self.done.retain(|s| s.mark() != mark.id);
        self.undone.retain(|s| s.mark() != mark.id);
        if mark.shown {
            self.dropped_step = self.dropped_step.max(step_of(&mark.shape)); // it stays in the picture
            self.original.absorb(image, &mark.shape);
        }
    }
}

fn step_of(shape: &Shape) -> i32 {
    if let Shape::Step { number, .. } = shape { *number } else { 0 }
}

/// The picture as captured, in squares, where a mark changed it. A square that is not kept looks as captured in the image.
#[derive(Default)]
struct Original {
    /// Row by row.
    tiles: Vec<Option<Box<[u32]>>>,
    columns: i32,
    bounds: Rect,
    pixels: usize,
}

impl Original {
    fn fit(&mut self, image: &Bitmap) {
        if self.bounds != image.bounds() {
            self.bounds = image.bounds();
            self.columns = (image.width() + TILE - 1) / TILE;
            let rows = (image.height() + TILE - 1) / TILE;
            self.tiles = std::iter::repeat_with(|| None).take((self.columns * rows) as usize).collect();
            self.pixels = 0;
        }
    }

    /// The squares that an area touches, with their place in the image.
    fn tiles_in(&self, area: Rect) -> impl Iterator<Item = (usize, Rect)> + use<> {
        let (columns, bounds) = (self.columns, self.bounds);
        let area = area.intersect(bounds);
        let (rows, cols) =
            if area.is_empty() { (0..0, 0..0) } else { (area.t / TILE..(area.b - 1) / TILE + 1, area.l / TILE..(area.r - 1) / TILE + 1) };
        rows.flat_map(move |row| cols.clone().map(move |col| (row, col)))
            .map(move |(row, col)| ((row * columns + col) as usize, Rect::from_size(col * TILE, row * TILE, TILE, TILE).intersect(bounds)))
    }

    /// Draws a shape within an area of the image and keeps what it changed in squares that were still as captured. Returns
    /// where it drew.
    fn draw(&mut self, image: &mut Bitmap, shape: &Shape, clip: Rect) -> Rect {
        self.fit(image);
        let area = shape.bounds().intersect(clip).intersect(image.bounds());
        if area.is_empty() {
            return area;
        }
        // Hiding reads the picture around each pixel, so it is done in one piece; all of it changes anyway.
        let whole = matches!(shape, Shape::Stretched { form: Form::Pixelate { .. }, .. });
        let top = area.t / TILE * TILE;
        let height = if whole { area.b - top } else { BAND };
        for t in (top..area.b).step_by(height as usize) {
            let band = Rect { t, b: t + height, ..area }.intersect(area);
            let fresh: Vec<(usize, Rect)> = self.tiles_in(band).filter(|&(i, _)| self.tiles[i].is_none()).collect();
            let was: Vec<Box<[u32]>> = fresh.iter().map(|&(_, tile)| copy(image, tile)).collect();
            shape.draw(&mut image.surface().clip(band), None);
            for ((i, tile), before) in fresh.into_iter().zip(was) {
                if !same(image, tile, &before) {
                    self.pixels += before.len();
                    self.tiles[i] = Some(before);
                }
            }
        }
        area
    }

    /// Puts the kept squares back into an area of the image.
    fn restore(&self, image: &mut Bitmap, area: Rect) {
        let mut s = image.surface();
        for (i, tile) in self.tiles_in(area) {
            let Some(kept) = &self.tiles[i] else { continue };
            let part = tile.intersect(area);
            for y in part.t..part.b {
                let start = ((y - tile.t) * tile.width() + part.l - tile.l) as usize;
                s.row(part.l, y, part.width()).copy_from_slice(&kept[start..start + part.width() as usize]);
            }
        }
    }

    /// Draws the lowest mark into the kept squares, so that they are the picture with it, and lets go of those that are then the
    /// same as the image.
    fn absorb(&mut self, image: &Bitmap, shape: &Shape) {
        let tiles: Vec<(usize, Rect)> = self.tiles_in(shape.bounds()).collect();
        let Some(all) = tiles.iter().map(|&(_, tile)| tile).reduce(|a, b| a.union(b)) else { return };
        // As captured, with whole squares around it, so that what hides reads all it needs.
        let mut part = Bitmap::new(all.width(), all.height());
        for &(i, tile) in &tiles {
            let mut s = part.surface_at(Point::new(all.l, all.t));
            for y in tile.t..tile.b {
                let row = match &self.tiles[i] {
                    Some(kept) => &kept[((y - tile.t) * tile.width()) as usize..][..tile.width() as usize],
                    None => image.row(tile.l, y, tile.width()),
                };
                s.row(tile.l, y, tile.width()).copy_from_slice(row);
            }
        }
        shape.draw(&mut part.surface_at(Point::new(all.l, all.t)), None);
        for (i, tile) in tiles {
            if self.tiles[i].is_none() {
                continue;
            }
            let now = copy(&part, tile.offset(-all.l, -all.t));
            if same(image, tile, &now) {
                self.pixels -= now.len();
                self.tiles[i] = None;
            } else {
                self.tiles[i] = Some(now);
            }
        }
    }
}

fn copy(image: &Bitmap, r: Rect) -> Box<[u32]> {
    (r.t..r.b).flat_map(|y| image.row(r.l, y, r.width())).copied().collect()
}

fn same(image: &Bitmap, r: Rect, pixels: &[u32]) -> bool {
    pixels.chunks_exact(r.width() as usize).zip(r.t..r.b).all(|(row, y)| image.row(r.l, y, r.width()) == row)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn drawn(shapes: &[Shape], paper: &Bitmap) -> Vec<u32> {
        let mut image = Bitmap::from_pixels(paper.width(), paper.height(), paper.to_vec());
        let mut history = History::default();
        shapes.iter().for_each(|shape| _ = history.apply(&mut image, shape.clone()));
        image.to_vec()
    }

    #[test]
    fn marks_that_became_part_of_the_picture_stay_below_those_that_move() {
        let mut paper = Bitmap::new(300, 200);
        paper.iter_mut().enumerate().for_each(|(i, p)| *p = (i as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF);
        let mut image = Bitmap::from_pixels(300, 200, paper.to_vec());
        let mut history = History::new(80_000);
        let mut all = Vec::new();
        for i in 0..6 {
            let mut shape = Shape::stretched(Form::Pixelate { block: 9 }, Point::new(10 + 30 * i, 20), 0, 1.0);
            shape.drag_to(Point::new(120 + 30 * i, 170), false);
            all.push(shape.clone());
            history.apply(&mut image, shape);
        }
        assert!(history.marks.len() < 6, "the oldest are kept no longer");
        assert!(image[..] == drawn(&all, &paper)[..]);
        // The one on top moves over what was flattened, and back.
        let top = history.marks.last().unwrap().id;
        history.move_by(&mut image, top, -40, 7);
        all.last_mut().unwrap().offset(-40, 7);
        assert!(image[..] == drawn(&all, &paper)[..]);
        history.moved(top, -40, 7, false);
        history.undo(&mut image);
        all.last_mut().unwrap().offset(40, -7);
        assert!(image[..] == drawn(&all, &paper)[..]);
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
        assert!(history.original.pixels < 3840 * 2160 / 10, "{} pixels", history.original.pixels);
        let drawn = image.to_vec();
        history.undo(&mut image);
        assert!(image[..] == was[..]);
        history.redo(&mut image);
        assert!(image[..] == drawn[..]);
    }
}
