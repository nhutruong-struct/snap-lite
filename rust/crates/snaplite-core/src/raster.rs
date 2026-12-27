//! Fills outlines with smooth edges.
//!
//! A pixel gets as much of the colour as the outline covers of it, computed from the exact area and not from samples. Only
//! pixels that the outline crosses are stored, so a large shape costs as much as its edge is long.
//!
//! The overlay repaints small tiles, and a shape cut by a tile must give the very pixels that it gives in one piece. So every
//! crossing is computed from the two ends of its line and never from the crossing before, and sums are made of whole numbers.

use crate::geometry::{PointF, Rect};
use crate::pixels::{Premultiplied, Surface};

/// Steps per pixel in which positions are measured.
const ONE: i32 = 256;

/// What the outline does in one pixel.
#[derive(Clone, Copy)]
struct Cell {
    /// Row and column, in the order of painting.
    place: u64,
    /// How far down the outline goes in the pixel; less than zero when it goes up.
    down: i32,
    /// Twice the area between the left side of the pixel and the outline.
    left: i32,
}

/// Collects outlines, then paints them. Where they overlap the colour is laid down once, whichever way they turn.
pub struct Raster {
    area: Rect,
    cells: Vec<Cell>,
}

impl Raster {
    /// Only what falls into the area is kept.
    pub fn new(area: Rect) -> Self {
        Self { area, cells: Vec::new() }
    }

    fn add(&mut self, x: i32, y: i32, down: i32, left: i32) {
        // What is on the left of the area counts for the whole row, what is on the right for nothing.
        if x >= self.area.r {
            return;
        }
        let column = if x < self.area.l { 0 } else { x - self.area.l + 1 };
        self.cells.push(Cell { place: ((y - self.area.t) as u64) << 32 | column as u64, down, left: if column == 0 { 0 } else { left } });
    }

    /// A straight piece of an outline. The pieces of an outline have to end where they began.
    pub fn line(&mut self, a: PointF, b: PointF) {
        let fixed = |v: f32| (v as f64 * ONE as f64).round() as i64;
        let (from, to) = ((fixed(a.x), fixed(a.y)), (fixed(b.x), fixed(b.y)));
        if from.1 == to.1 {
            return;
        }
        let down = to.1 > from.1;
        let (top, bottom) = if down { (from, to) } else { (to, from) };
        let one = ONE as i64;
        let (dx, dy) = (bottom.0 - top.0, bottom.1 - top.1);
        let x_at = |y: i64| if y == bottom.1 { bottom.0 } else { top.0 + div_round((y - top.1) * dx, dy) };
        let y_at = |x: i64| top.1 + div_round((x - top.0) * dy, dx);

        let first = top.1.div_euclid(one).max(self.area.t as i64);
        let last = (bottom.1 - 1).div_euclid(one).min(self.area.b as i64 - 1);
        for row in first..=last {
            let (y0, y1) = (top.1.max(row * one), bottom.1.min((row + 1) * one));
            let (x0, x1) = (x_at(y0), x_at(y1));
            if x0.min(x1) >= self.area.r as i64 * one {
                continue;
            }
            // From pixel to pixel along the row, in the direction of the line.
            let (mut x, mut y) = (x0, y0);
            let step = if x1 >= x0 { 1 } else { -1 };
            let mut column = if step > 0 { x0.div_euclid(one) } else { (x0 - 1).div_euclid(one).max(x1.div_euclid(one)) };
            // What is left of the area is taken in one step.
            if step > 0 && column < self.area.l as i64 {
                column = (self.area.l as i64 - 1).min((x1 - 1).div_euclid(one)).max(column);
            }
            loop {
                let edge = if step > 0 { (column + 1) * one } else { column * one };
                let ends = if step > 0 { x1 <= edge } else { x1 >= edge } || (step < 0 && column < self.area.l as i64);
                let (next_x, next_y) = if ends { (x1, y1) } else { (edge, y_at(edge).clamp(y, y1)) };
                if next_y > y {
                    let height = (next_y - y) as i32;
                    let left = (x + next_x - 2 * column * one) as i32 * height;
                    let sign = if down { 1 } else { -1 };
                    self.add(column as i32, row as i32, sign * height, sign * left);
                }
                if ends {
                    break;
                }
                (x, y) = (next_x, next_y);
                column += step;
                if step > 0 && column >= self.area.r as i64 {
                    break;
                }
            }
        }
    }

    /// Paints what was collected and is then ready for the next shape. The surface has to be the one of the area.
    pub fn paint(&mut self, surface: &mut Surface, color: u32) {
        let color = Premultiplied::new(color);
        self.cells.sort_unstable_by_key(|c| c.place);
        let area = self.area;
        let width = area.width();
        let mut cells = self.cells.iter().peekable();
        while let Some(&first) = cells.peek() {
            let row = (first.place >> 32) as i32;
            let y = area.t + row;
            let mut down = 0;
            let mut painted = 0; // columns that are done, from the left side of the area
            while let Some(c) = cells.peek().filter(|c| (c.place >> 32) as i32 == row) {
                let column = c.place as u32 as i32 - 1;
                let (mut here, mut left) = (0, 0);
                while let Some(same) = cells.next_if(|n| n.place as u32 as i32 - 1 == column && (n.place >> 32) as i32 == row) {
                    here += same.down;
                    left += same.left;
                }
                if column >= 0 {
                    span(surface, area.l + painted, y, column - painted, color, share(down * 2 * ONE));
                    let covered = share((down + here) * 2 * ONE - left);
                    span(surface, area.l + column, y, 1, color, covered);
                    painted = column + 1;
                }
                down += here;
            }
            span(surface, area.l + painted, y, width - painted, color, share(down * 2 * ONE));
        }
        self.cells.clear();
    }
}

/// From twice the covered area of a pixel to 0..=255.
fn share(area: i32) -> u8 {
    const FULL: i32 = 2 * ONE * ONE;
    ((area.abs().min(FULL) as i64 * 255 + FULL as i64 / 2) / FULL as i64) as u8
}

fn span(surface: &mut Surface, x: i32, y: i32, count: i32, color: Premultiplied, covered: u8) {
    if covered == 0 || count <= 0 {
        return;
    }
    let color = if covered == 255 { color } else { color.faded(covered) };
    let row = surface.row(x, y, count);
    if color.is_opaque() {
        row.fill(color.0 & 0x00FF_FFFF);
    } else {
        row.iter_mut().for_each(|p| *p = color.over(*p));
    }
}

fn div_round(a: i64, b: i64) -> i64 {
    // The divisor may be negative; the result must not depend on which end of a line comes first.
    let (a, b) = if b < 0 { (-a, -b) } else { (a, b) };
    (2 * a + b).div_euclid(2 * b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::Bitmap;

    fn polygon(raster: &mut Raster, points: &[(f32, f32)]) {
        for (i, &(x, y)) in points.iter().enumerate() {
            let (nx, ny) = points[(i + 1) % points.len()];
            raster.line(PointF::new(x, y), PointF::new(nx, ny));
        }
    }

    fn paint(area: Rect, points: &[(f32, f32)], picture: &mut Bitmap) {
        let mut raster = Raster::new(area);
        polygon(&mut raster, points);
        raster.paint(&mut picture.surface().clip(area), 0xFFFF_FFFF);
    }

    #[test]
    fn a_pixel_gets_as_much_as_is_covered_of_it() {
        let mut p = Bitmap::new(8, 8);
        paint(p.bounds(), &[(1.0, 1.0), (4.5, 1.0), (4.5, 3.25), (1.0, 3.25)], &mut p);
        let grey = |x, y| p.at(crate::geometry::Point::new(x, y)) & 255;
        assert_eq!((grey(0, 1), grey(1, 1), grey(3, 2), grey(4, 1), grey(5, 1)), (0, 255, 255, 128, 0));
        assert_eq!((grey(2, 3), grey(4, 3), grey(2, 4)), (64, 32, 0));

        let mut p = Bitmap::new(8, 8);
        paint(p.bounds(), &[(0.0, 0.0), (8.0, 8.0), (0.0, 8.0)], &mut p);
        for i in 0..8 {
            assert_eq!(p.at(crate::geometry::Point::new(i, i)) & 255, 128, "on the diagonal");
        }
        assert_eq!((p.at(crate::geometry::Point::new(1, 6)), p.at(crate::geometry::Point::new(6, 1))), (0x00FF_FFFF, 0));
    }

    #[test]
    fn the_covered_area_is_that_of_the_shape() {
        let points = [(3.3, 2.1), (90.7, 11.9), (77.2, 58.4), (40.0, 20.0), (8.8, 61.5)];
        let mut p = Bitmap::new(100, 70);
        paint(p.bounds(), &points, &mut p);
        let covered: f64 = p.iter().map(|c| (c & 255) as f64 / 255.0).sum();
        let mut area = 0.0;
        for (i, &(x, y)) in points.iter().enumerate() {
            let (nx, ny) = points[(i + 1) % points.len()];
            area += (x * ny - nx * y) as f64 / 2.0;
        }
        assert!((covered - area.abs()).abs() < 1.0, "{covered} instead of {area}");
    }

    /// Whatever the tiles are, the picture is the same to the last bit.
    #[test]
    fn a_shape_in_pieces_is_the_shape_in_one() {
        let points = [(-20.3, 13.7), (55.1, -9.2), (131.9, 44.4), (60.5, 40.6), (99.9, 88.8), (12.6, 71.3), (47.7, 35.0)];
        let mut whole = Bitmap::new(120, 80);
        paint(whole.bounds(), &points, &mut whole);
        for size in [1, 7, 16, 33] {
            let mut pieces = Bitmap::new(120, 80);
            for y in (0..80).step_by(size) {
                for x in (0..120).step_by(size) {
                    let tile = Rect::from_size(x, y, size as i32, size as i32).intersect(pieces.bounds());
                    paint(tile, &points, &mut pieces);
                }
            }
            assert!(whole[..] == pieces[..], "tiles of {size}");
        }
    }

    #[test]
    fn overlapping_outlines_are_not_darker() {
        let mut p = Bitmap::new(10, 10);
        let mut raster = Raster::new(p.bounds());
        polygon(&mut raster, &[(0.0, 0.0), (6.0, 0.0), (6.0, 6.0), (0.0, 6.0)]);
        polygon(&mut raster, &[(3.0, 3.0), (9.0, 3.0), (9.0, 9.0), (3.0, 9.0)]);
        raster.paint(&mut p.surface(), 0x80FF_FFFF);
        assert_eq!(p.at(crate::geometry::Point::new(1, 1)), p.at(crate::geometry::Point::new(4, 4)));
    }
}
