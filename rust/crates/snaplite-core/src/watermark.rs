//! A text laid faintly over all of a picture or a video, again and again along rising lines, so that it cannot be cut off.

use crate::geometry::{Point, Rect};
use crate::pixels::{Bitmap, Premultiplied, Surface};
use crate::text::{self, Font};

/// Longer ones would not be read.
pub const MAX_LETTERS: usize = 60;

/// How much of the letters and of the dark edge around them covers what is below. The edge shows on light pictures, the letters on
/// dark ones.
const LETTERS: f32 = 0.34;
const EDGE: f32 = 0.24;

/// Whether the settings can take this text; one that is off may be anything short enough.
pub fn is_usable(text: &str, is_on: bool) -> bool {
    text.chars().count() <= MAX_LETTERS && !(is_on && text.is_empty())
}

/// Of the lines of text: they rise by 30 degrees.
const SIN: f32 = 0.5;
const COS: f32 = 0.866_025_4;

#[derive(Default)]
pub struct Watermark {
    text: String,
    area: Rect,
    font: i32,
    /// One of the texts as it is seen, with premultiplied alpha, and how wide that is.
    pixels: Vec<u32>,
    width: i32,
    /// The top left corners of all of them.
    places: Vec<Point>,
}

impl Watermark {
    /// None at all without a text.
    pub fn new(text: &str) -> Self {
        Self { text: text.trim().chars().filter(|c| !c.is_control()).take(MAX_LETTERS).collect(), ..Self::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// What it covers; empty when it is not shown.
    pub fn area(&self) -> Rect {
        self.area
    }

    /// Covers an area with it. Returns whether that changes what is seen.
    pub fn fit(&mut self, area: Rect, scale: f32) -> bool {
        let area = if self.is_empty() || area.is_empty() { Rect::default() } else { area };
        if area == self.area {
            return false;
        }
        self.area = area;
        self.places.clear();
        if area.is_empty() {
            return true;
        }
        let size = self.size_for(area, scale);
        if size != self.font {
            self.font = size;
            (self.pixels, self.width) = render(&self.text, size);
        }
        self.places = places(area, text::width(&self.text, Font::typed(size)), size, self.size());
        true
    }

    /// Larger in a larger picture, and small enough for at least one whole text.
    fn size_for(&self, area: Rect, scale: f32) -> i32 {
        let (w, h) = (area.width() as f32, area.height() as f32);
        let usual = (w.min(h) * 0.05).clamp(14.0 * scale, 40.0 * scale);
        let length = text::width(&self.text, Font::typed(64)) as f32 / 64.0;
        let fits = (0.9 * w / (length * COS + SIN)).min(0.9 * h / (length * SIN + COS));
        (usual.min(fits) as i32).max(9)
    }

    fn size(&self) -> (i32, i32) {
        (self.width, if self.width == 0 { 0 } else { self.pixels.len() as i32 / self.width })
    }

    pub fn draw(&self, s: &mut Surface) {
        let (w, h) = self.size();
        let mut s = s.clip(self.area);
        for p in &self.places {
            let seen = Rect::from_size(p.x, p.y, w, h).intersect(s.area());
            for y in seen.t..seen.b {
                let start = ((y - p.y) * w + seen.l - p.x) as usize;
                for (to, &from) in s.row(seen.l, y, seen.width()).iter_mut().zip(&self.pixels[start..]) {
                    if from != 0 {
                        *to = Premultiplied(from).over(*to);
                    }
                }
            }
        }
    }

    /// All of the area with premultiplied alpha, for those who lay it over a video by other means.
    pub fn layer(&self) -> Vec<u32> {
        let (w, h) = self.size();
        let mut all = vec![0; (self.area.width() * self.area.height()) as usize];
        for p in &self.places {
            let seen = Rect::from_size(p.x, p.y, w, h).intersect(self.area);
            for y in seen.t..seen.b {
                let from = ((y - p.y) * w + seen.l - p.x) as usize;
                let to = ((y - self.area.t) * self.area.width() + seen.l - self.area.l) as usize;
                let row = all[to..to + seen.width() as usize].iter_mut().zip(&self.pixels[from..]);
                row.filter(|(_, from)| **from != 0).for_each(|(to, &from)| *to = from);
            }
        }
        all
    }

    /// Draws it into a picture that is about to be copied or saved, and takes it out again afterwards.
    pub fn while_on<R>(&self, picture: &mut Bitmap, then: impl FnOnce(&mut Bitmap) -> R) -> R {
        let r = self.area.intersect(picture.bounds());
        let before: Vec<u32> = (r.t..r.b).flat_map(|y| picture.row(r.l, y, r.width()).to_vec()).collect();
        self.draw(&mut picture.surface());
        let result = then(picture);
        for (y, row) in (r.t..r.b).zip(before.chunks_exact(r.width().max(1) as usize)) {
            picture.surface().row(r.l, y, r.width()).copy_from_slice(row);
        }
        result
    }
}

/// One in the middle of the area, and all others that reach into it: in lines beside each other, each one half a step further.
fn places(area: Rect, length: i32, font: i32, (w, h): (i32, i32)) -> Vec<Point> {
    let (along, across) = (length as f32 + (font as f32 * 4.0).max(length as f32 * 0.4), font as f32 * 6.0);
    let (x, y) = ((area.l + area.r) as f32 / 2.0, (area.t + area.b) as f32 / 2.0);
    let reach = (area.width() as f32).hypot(area.height() as f32) / 2.0;
    let (columns, rows) = ((reach / along) as i32 + 2, (reach / across) as i32 + 1);
    let mut all = Vec::new();
    for row in -rows..=rows {
        for column in -columns..=columns {
            let a = (column as f32 + if row % 2 == 0 { 0.0 } else { 0.5 }) * along;
            let b = row as f32 * across;
            let p = Point::new((x + a * COS + b * SIN) as i32 - w / 2, (y - a * SIN + b * COS) as i32 - h / 2);
            if Rect::from_size(p.x, p.y, w, h).intersects(area) {
                all.push(p);
            }
        }
    }
    all
}

/// The text along its line, and how wide that is.
fn render(text: &str, size: i32) -> (Vec<u32>, i32) {
    // Drawn level and larger first, so that it stays smooth when it is turned.
    let font = Font::typed(2 * size);
    let mut level = Bitmap::new(text::width(text, font).max(1), text::line_height(font).max(1));
    text::draw(&mut level.surface(), text, 0, 0, font, 0xFFFF_FFFF);
    let (across, down) = (level.width() as f32 / 2.0, level.height() as f32 / 2.0);
    let edge = (size as f32 / 18.0).max(1.0);
    let half = |a: f32, b: f32| ((a * COS + b * SIN) / 2.0 + edge) as i32 + 1;
    let (w, h) = (2 * half(across, down), 2 * half(down, across));
    let covered = |x: f32, y: f32| {
        let inside = level.bounds().contains(Point::new(x.floor() as i32, y.floor() as i32));
        if inside { (level.at(Point::new(x as i32, y as i32)) & 255) as f32 / 255.0 } else { 0.0 }
    };
    let mut letters = vec![0f32; (w * h) as usize];
    for (i, to) in letters.iter_mut().enumerate() {
        // Four points of each pixel, back on the level text.
        let (x, y) = ((i as i32 % w - w / 2) as f32, (i as i32 / w - h / 2) as f32);
        let points = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
        let sum: f32 = points
            .iter()
            .map(|(dx, dy)| {
                let (x, y) = (x + dx, y + dy);
                covered(2.0 * (x * COS - y * SIN + across / 2.0), 2.0 * (x * SIN + y * COS + down / 2.0))
            })
            .sum();
        *to = sum / 4.0;
    }
    let steps: Vec<(i32, i32)> = (0..8)
        .map(|i| (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos())
        .map(|(y, x)| ((x * edge).round() as i32, (y * edge).round() as i32))
        .collect();
    let at = |x: i32, y: i32| if x >= 0 && x < w && y >= 0 && y < h { letters[(y * w + x) as usize] } else { 0.0 };
    let pixels = (0..w * h).map(|i| {
        let (x, y) = (i % w, i / w);
        let letter = at(x, y);
        let around = steps.iter().map(|(dx, dy)| at(x + dx, y + dy)).fold(letter, f32::max);
        let white = letter * LETTERS;
        let alpha = white + (around - letter) * EDGE;
        (((alpha * 255.0 + 0.5) as u32) << 24) | ((white * 255.0) as u32 * 0x01_0101)
    });
    (pixels.collect(), w)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed(area: Rect, scale: f32, paper: u32) -> Vec<Point> {
        let mut picture = Bitmap::new(1200, 900);
        picture.fill(paper);
        let mut mark = Watermark::new("Cty ABC © 2026");
        assert!(mark.fit(area, scale) && !mark.fit(area, scale));
        mark.draw(&mut picture.surface());
        let all = picture.iter().enumerate().filter(|(_, p)| **p != paper);
        all.map(|(i, _)| Point::new(i as i32 % 1200, i as i32 / 1200)).collect()
    }

    #[test]
    fn it_covers_every_part_of_a_picture_and_nothing_beside_it() {
        for (area, scale) in [(Rect::new(100, 50, 1100, 850), 1.0), (Rect::new(0, 0, 1200, 900), 2.0), (Rect::new(300, 300, 420, 360), 1.0)]
        {
            for paper in [0, 0x0080_8080, 0x00FF_FFFF] {
                let seen = changed(area, scale, paper);
                assert!(seen.iter().all(|p| area.contains(*p)), "{area:?}");
                let share = seen.len() as f32 / (area.width() * area.height()) as f32;
                assert!((0.01..0.4).contains(&share), "{area:?} on {paper:06X}: {share}");
                // Whichever half is cut off, it is still on the other one.
                let middle = Point::new((area.l + area.r) / 2, (area.t + area.b) / 2);
                let halves: [fn(Point, Point) -> bool; 4] = [|p, m| p.x < m.x, |p, m| p.x > m.x, |p, m| p.y < m.y, |p, m| p.y > m.y];
                assert!(halves.iter().all(|half| seen.iter().any(|p| half(*p, middle))));
            }
        }
    }

    #[test]
    fn what_is_below_can_still_be_read() {
        let mut picture = Bitmap::new(600, 400);
        for paper in [0u32, 0x00FF_FFFF] {
            picture.fill(paper);
            let mut mark = Watermark::new("ABC");
            mark.fit(picture.bounds(), 1.0);
            mark.draw(&mut picture.surface());
            let most = picture.iter().map(|p| (p & 255).abs_diff(paper & 255)).max().unwrap();
            assert!((30..110).contains(&most), "{most}");
        }
    }

    #[test]
    fn the_layer_for_videos_is_the_same_as_what_is_drawn() {
        let area = Rect::new(20, 10, 520, 330);
        let mut mark = Watermark::new("ABC");
        mark.fit(area, 1.5);
        let mut drawn = Bitmap::new(600, 400);
        drawn.fill(0x0040_80C0);
        let mut laid = Bitmap::new(600, 400);
        laid.fill(0x0040_80C0);
        mark.draw(&mut drawn.surface());
        for (row, y) in mark.layer().as_chunks::<500>().0.iter().zip(area.t..) {
            for (&from, to) in row.iter().zip(laid.surface().row(area.l, y, 500)) {
                *to = Premultiplied(from).over(*to);
            }
        }
        assert!(drawn[..] == laid[..]);
    }

    #[test]
    fn it_is_only_on_the_copy() {
        let mut picture = Bitmap::new(300, 200);
        picture.fill(0x0012_3456);
        let mut mark = Watermark::new("ABC");
        mark.fit(picture.bounds(), 1.0);
        let copy = mark.while_on(&mut picture, |p| p.to_vec());
        assert!(copy.iter().any(|&p| p != 0x0012_3456) && picture.iter().all(|&p| p == 0x0012_3456));
    }

    #[test]
    fn without_a_text_there_is_none_and_long_ones_are_cut() {
        let mut none = Watermark::new("  \t ");
        assert!(none.is_empty() && !none.fit(Rect::new(0, 0, 600, 400), 1.0) && none.area().is_empty());
        assert_eq!(Watermark::new(&"ả".repeat(200)).text.chars().count(), MAX_LETTERS);
    }
}
