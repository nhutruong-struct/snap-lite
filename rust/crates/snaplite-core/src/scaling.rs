//! Pictures in another size, where no graphics card does that.

use crate::geometry::{Point, Rect};
use crate::pixels::Bitmap;

/// For every pixel of a new row: which pixels of the old one it shows, and how much of each, in 256ths.
struct Weights {
    /// The first pixel, and where its weight is.
    starts: Vec<(i32, usize)>,
    weights: Vec<u32>,
}

impl Weights {
    fn new(from: i32, to: i32) -> Self {
        let ratio = from as f32 / to.max(1) as f32;
        let mut new = Self { starts: Vec::with_capacity(to.max(0) as usize), weights: Vec::new() };
        for i in 0..to {
            // Smaller: all that comes together in this pixel. Larger: the two pixels that it lies between.
            let (low, high) = if ratio >= 1.0 {
                (i as f32 * ratio, (i + 1) as f32 * ratio)
            } else {
                let middle = (i as f32 + 0.5) * ratio;
                (middle - 0.5, middle + 0.5)
            };
            let (low, high) = (low.clamp(0.0, from as f32 - 0.004), high.clamp(0.004, from as f32));
            let (first, last) = (low as i32, (high.ceil() as i32).min(from));
            let at = new.weights.len();
            let parts = (first..last).map(|p| (high.min(p as f32 + 1.0) - low.max(p as f32)).max(0.0) / (high - low));
            new.weights.extend(parts.map(|part| (part * 256.0).round() as u32));
            // Together they are exactly 256, or plain areas would change their colour.
            let sum: u32 = new.weights[at..].iter().sum();
            if let Some(largest) = new.weights[at..].iter_mut().max() {
                *largest = (*largest + 256).saturating_sub(sum);
            }
            new.starts.push((first, at));
        }
        new
    }

    fn of(&self, i: i32) -> (i32, &[u32]) {
        let (first, at) = self.starts[i as usize];
        let end = self.starts.get(i as usize + 1).map_or(self.weights.len(), |next| next.1);
        (first, &self.weights[at..end])
    }

    /// The old pixels for some of the new ones.
    fn span(&self, from: i32, to: i32) -> (i32, i32) {
        let (last, weights) = self.of(to - 1);
        (self.of(from).0, last + weights.len() as i32)
    }
}

/// Makes pictures of one size from those of another.
pub struct Scaler {
    across: Weights,
    down: Weights,
}

impl Scaler {
    /// From and to a width and a height.
    pub fn new(from: (i32, i32), to: (i32, i32)) -> Self {
        Self { across: Weights::new(from.0, to.0), down: Weights::new(from.1, to.1) }
    }

    /// The part of the old picture that an area of the new one shows.
    pub fn source_of(&self, area: Rect) -> Rect {
        let ((l, r), (t, b)) = (self.across.span(area.l, area.r), self.down.span(area.t, area.b));
        Rect::new(l, t, r, b)
    }

    /// Fills the top left part of `to` with an area of the new picture. `source` shows the old one from the point `origin` on, at
    /// least what [`source_of`](Self::source_of) says.
    pub fn scale(&self, source: &Bitmap, origin: Point, area: Rect, to: &mut Bitmap) {
        let needed = self.source_of(area);
        let mut sums = vec![[0u32; 3]; area.width() as usize];
        for y in area.t..area.b {
            sums.fill([0; 3]);
            let (first, weights) = self.down.of(y);
            for (from_y, &part) in (first..).zip(weights) {
                let row = source.row(needed.l - origin.x, from_y - origin.y, needed.width());
                for (x, sum) in (area.l..).zip(sums.iter_mut()) {
                    let (start, weights) = self.across.of(x);
                    let start = (start - needed.l) as usize;
                    let mut color = [0u32; 3];
                    for (&pixel, &w) in row[start..].iter().zip(weights) {
                        color[0] += (pixel & 255) * w;
                        color[1] += (pixel >> 8 & 255) * w;
                        color[2] += (pixel >> 16 & 255) * w;
                    }
                    (0..3).for_each(|i| sum[i] += color[i] * part);
                }
            }
            let mut surface = to.surface();
            for (pixel, sum) in surface.row(0, y - area.t, area.width()).iter_mut().zip(&sums) {
                let [b, g, r] = sum.map(|c| (c + (1 << 15)) >> 16);
                *pixel = r << 16 | g << 8 | b;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: i32, height: i32, color: impl Fn(i32, i32) -> u32) -> Bitmap {
        let mut b = Bitmap::new(width, height);
        for y in 0..height {
            for x in 0..width {
                b.surface().row(x, y, 1)[0] = color(x, y);
            }
        }
        b
    }

    fn scaled(source: &Bitmap, width: i32, height: i32) -> Bitmap {
        let mut to = Bitmap::new(width, height);
        let area = to.bounds();
        Scaler::new((source.width(), source.height()), (width, height)).scale(source, Point::default(), area, &mut to);
        to
    }

    #[test]
    fn a_plain_picture_keeps_its_colour_in_every_size() {
        let plain = picture(37, 23, |_, _| 0x00FE_8003);
        for (w, h) in [(1, 1), (10, 7), (36, 22), (37, 23), (38, 24), (111, 90)] {
            assert!(scaled(&plain, w, h).iter().all(|&p| p == 0x00FE_8003), "{w} x {h}");
        }
    }

    #[test]
    fn the_same_size_changes_nothing_and_half_of_it_is_the_mean() {
        let source = picture(8, 6, |x, y| (x * 30) as u32 | ((y * 40) as u32) << 8);
        assert_eq!(scaled(&source, 8, 6).to_vec(), source.to_vec());
        let half = scaled(&source, 4, 3);
        assert_eq!(half.at(Point::new(1, 1)), 75 | 100 << 8);
    }

    #[test]
    fn a_part_is_the_same_as_in_the_whole() {
        let source = picture(90, 60, |x, y| (x * 7 % 256) as u32 | ((x + y) as u32) << 8 | ((y * 5 % 256) as u32) << 16);
        for size in [(60, 40), (135, 90)] {
            let (whole, scaler) = (scaled(&source, size.0, size.1), Scaler::new((90, 60), size));
            let area = Rect::new(13, 9, 41, 30);
            let needed = scaler.source_of(area);
            assert!(source.bounds().contains_rect(needed));
            let cut = picture(needed.width(), needed.height(), |x, y| source.at(Point::new(needed.l + x, needed.t + y)));
            let mut part = Bitmap::new(area.width(), area.height());
            scaler.scale(&cut, Point::new(needed.l, needed.t), area, &mut part);
            for y in 0..area.height() {
                assert_eq!(part.row(0, y, area.width()), whole.row(area.l, area.t + y, area.width()));
            }
        }
    }
}
