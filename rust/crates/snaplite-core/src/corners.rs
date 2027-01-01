//! The rounded corners of a window: what is outside them belongs to whatever is behind the window, and is left out of a picture of it.

use crate::geometry::{Point, Rect};
use crate::pixels::Bitmap;
use crate::recording::frame;
use crate::recording::plan::VideoPlan;

/// How much of a pixel of a GIF has to belong to the window, of 255: there it is seen or not.
const SEEN: u8 = 192;

/// How much of each pixel of one corner belongs to the window, row by row. 0 is all of what is behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Corner {
    /// In the image.
    place: Rect,
    /// From the corner to the middle of the window: 1 or -1.
    inward: Point,
    shares: Vec<u8>,
}

impl Corner {
    /// Beside the corner everything belongs to the window.
    fn share(&self, p: Point) -> u8 {
        let place = self.place;
        if place.contains(p) { self.shares[((p.y - place.t) * place.width() + p.x - place.l) as usize] } else { 255 }
    }
}

/// The corners of one window that are not square.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Corners(Vec<Corner>);

impl Corners {
    /// `share` tells how much of a pixel belongs to the window, by how many pixels it is away from the two edges at a corner:
    /// first left or right, then top or bottom.
    fn new(frame: Rect, size: i32, share: impl Fn(Point, i32, i32) -> u8) -> Self {
        // Never beyond the middle, where the next corner begins.
        let most = size.clamp(0, frame.width().min(frame.height()) / 2);
        let corner = |right: bool, bottom: bool| {
            let inward = Point::new(if right { -1 } else { 1 }, if bottom { -1 } else { 1 });
            // No larger than it has to be.
            let is_whole = |i: i32| (0..most).all(|k| share(inward, i, k) == 255 && share(inward, k, i) == 255);
            let size = (0..most).rev().find(|&i| !is_whole(i)).map_or(0, |last| last + 1);
            let steps = |i: i32, from_end: bool| if from_end { size - 1 - i } else { i };
            let shares: Vec<u8> = (0..size * size).map(|i| share(inward, steps(i % size, right), steps(i / size, bottom))).collect();
            let (l, t) = (if right { frame.r - size } else { frame.l }, if bottom { frame.b - size } else { frame.t });
            (size > 0).then_some(Corner { place: Rect::from_size(l, t, size, size), inward, shares })
        };
        let all = [(false, false), (true, false), (false, true), (true, true)];
        Self(all.into_iter().filter_map(|(right, bottom)| corner(right, bottom)).collect())
    }

    /// Parts of a circle, all four the same. `frame` is where the window is in the image; it may reach beyond that.
    pub fn round(frame: Rect, radius: f32) -> Self {
        Self::new(frame, radius.ceil() as i32, |_, x, y| {
            let (dx, dy) = (radius - x as f32 - 0.5, radius - y as f32 - 0.5);
            if dx <= 0.0 || dy <= 0.0 { 255 } else { ((radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8 }
        })
    }

    /// As a picture of the window alone has them, whose top bytes are its alpha. No corner is larger than `most`.
    pub fn of_window(frame: Rect, picture: &Bitmap, most: i32) -> Self {
        if (picture.width(), picture.height()) != (frame.width(), frame.height()) {
            return Self::default(); // it has another size by now
        }
        let most = most.min(frame.width().min(frame.height()) / 2);
        if most <= 0 {
            return Self::default();
        }
        let alpha = |inward: Point, x: i32, y: i32| {
            let from = |i: i32, inward: i32, length: i32| if inward > 0 { i } else { length - 1 - i };
            picture.at(Point::new(from(x, inward.x, frame.width()), from(y, inward.y, frame.height()))) >> 24
        };
        // A window that lets something shine through all over is not to be cut for that.
        let share = |inward: Point, x: i32, y: i32| match alpha(inward, most - 1, most - 1) {
            0 => 255,
            all => (alpha(inward, x, y) * 255 / all).min(255) as u8,
        };
        Self::new(frame, most, share)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The same in a picture where everything is moved.
    pub fn offset(mut self, dx: i32, dy: i32) -> Self {
        self.0.iter_mut().for_each(|corner| corner.place = corner.place.offset(dx, dy));
        self
    }

    /// As one word, for another process.
    pub fn to_word(&self) -> String {
        let corner = |c: &Corner| {
            let mut numbers = vec![c.place.l, c.place.t, c.place.width(), c.inward.x, c.inward.y];
            // Most pixels are like the one before: each share comes with how many have it.
            c.shares.chunk_by(|a, b| a == b).for_each(|run| numbers.extend([run[0] as i32, run.len() as i32]));
            numbers.iter().map(i32::to_string).collect::<Vec<_>>().join(",")
        };
        if self.0.is_empty() { "-".into() } else { self.0.iter().map(corner).collect::<Vec<_>>().join(";") }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        if word == "-" {
            return Some(Self::default());
        }
        let corner = |text: &str| {
            let numbers: Vec<i32> = text.split(',').map(|n| n.parse().ok()).collect::<Option<_>>()?;
            let (&[l, t, size, x, y], runs) = numbers.split_first_chunk::<5>()?;
            let all = usize::try_from(size.checked_mul(size).filter(|_| size > 0)?).ok()?;
            let mut shares = Vec::new();
            for run in runs.chunks(2) {
                let &[share, count] = run else { return None };
                let count = usize::try_from(count).ok().filter(|&c| shares.len() + c <= all)?;
                shares.resize(shares.len() + count, u8::try_from(share).ok()?);
            }
            (shares.len() == all).then(|| Corner { place: Rect::from_size(l, t, size, size), inward: Point::new(x, y), shares })
        };
        word.split(';').map(corner).collect::<Option<_>>().map(Self)
    }

    /// Where they are in the frames of a video, and how much of each pixel there belongs to the window. They have to be in the
    /// coordinates of the screen.
    fn in_video(&self, plan: VideoPlan) -> impl Iterator<Item = (Rect, Vec<u8>)> {
        let (x, y) = frame::video_scale(plan);
        let source = plan.source;
        self.0.iter().filter(move |c| c.place.intersects(source)).map(move |c| {
            let place = c.place.offset(-source.l, -source.t);
            let (from, to) =
                (|v: i32, scale: f32| (v as f32 * scale).floor() as i32, |v: i32, scale: f32| (v as f32 * scale).ceil() as i32);
            let place = Rect::new(from(place.l, x), from(place.t, y), to(place.r, x), to(place.b, y));
            // Where it is smaller than on the screen, a pixel shows several of those.
            const STEPS: i32 = 4;
            let inside = |v: i32, step: i32, scale: f32| ((v as f32 + (step as f32 + 0.5) / STEPS as f32) / scale).floor() as i32;
            let share = |p: Point| {
                let at = |i: i32| Point::new(inside(p.x, i % STEPS, x) + source.l, inside(p.y, i / STEPS, y) + source.t);
                ((0..STEPS * STEPS).map(|i| c.share(at(i)) as i32).sum::<i32>() / (STEPS * STEPS)) as u8
            };
            (place, points(place).map(share).collect())
        })
    }

    /// Black over what is outside of them, with premultiplied alpha, and where it goes in the frames of a video: a video has no
    /// alpha, and black is what players have around it.
    pub fn covers(&self, plan: VideoPlan) -> Vec<(Rect, Vec<u32>)> {
        let cover = |(place, shares): (Rect, Vec<u8>)| (place, shares.into_iter().map(|s| (255 - s as u32) << 24).collect());
        self.in_video(plan).map(cover).collect()
    }

    /// The pixels outside of them in the frames of a video, by their number: those that a GIF leaves transparent.
    pub fn holes(&self, plan: VideoPlan) -> Vec<usize> {
        let all = Rect::new(0, 0, plan.width, plan.height);
        let outside = |(place, shares): (Rect, Vec<u8>)| {
            let outside = points(place).zip(shares).filter(|&(p, share)| share < SEEN && all.contains(p));
            outside.map(|(p, _)| p.y as usize * plan.width as usize + p.x as usize).collect::<Vec<_>>()
        };
        self.in_video(plan).flat_map(outside).collect()
    }

    /// Leaves out corners that cannot be seen, because something else is in front of them.
    pub fn uncover(&mut self, is_covered: impl Fn(Rect) -> bool) {
        self.0.retain(|corner| !is_covered(corner.place));
    }

    /// What is to be left out of an area of the image.
    pub fn cut(&self, image: &Bitmap, area: Rect) -> Cutout {
        let seen = area.intersect(image.bounds());
        let part = |corner: &Corner| {
            let place = corner.place.intersect(seen);
            let share = |p: Point| corner.share(p);
            let pixels = points(place).filter(|&p| share(p) < 255).map(|p| {
                // At the edge a pixel shows some of what is behind the window. The nearest one that shows the window alone lends its
                // colour, or there would be a thin line of another colour around the corner.
                let mut inside = p;
                while share(inside) < 255 {
                    inside = Point::new(inside.x + corner.inward.x, inside.y + corner.inward.y);
                }
                Pixel { at: p, share: share(p), lender: seen.clamp(inside) }
            });
            pixels.collect::<Vec<_>>()
        };
        Cutout(self.0.iter().flat_map(part).collect())
    }
}

fn points(r: Rect) -> impl Iterator<Item = Point> {
    (r.t..r.b).flat_map(move |y| (r.l..r.r).map(move |x| Point::new(x, y)))
}

#[derive(Clone, Copy)]
struct Pixel {
    at: Point,
    share: u8,
    /// Whose colour it gets.
    lender: Point,
}

/// The pixels of a picture that are not opaque.
#[derive(Default)]
pub struct Cutout(Vec<Pixel>);

impl Cutout {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Leaves out only the pixels that are not kept: what was drawn over a corner stays whole.
    pub fn keep(&mut self, is_kept: impl Fn(Point) -> bool) {
        self.0.retain(|p| !is_kept(p.at));
    }

    /// The same for a picture that was cut out of this one, with its top left corner at a point.
    pub fn from(&self, corner: Point) -> Self {
        let moved = |p: Point| Point::new(p.x - corner.x, p.y - corner.y);
        Self(self.0.iter().map(|p| Pixel { at: moved(p.at), share: p.share, lender: moved(p.lender) }).collect())
    }

    /// The colours that the image has there now, to tell later which of them something was drawn over.
    pub fn colors(&self, image: &Bitmap) -> Vec<(Point, u32)> {
        self.0.iter().map(|p| (p.at, image.at(p.at))).collect()
    }

    /// Where the pixels are in the image, and their colours with alpha, not multiplied by it.
    pub fn pixels<'a>(&'a self, image: &'a Bitmap) -> impl Iterator<Item = (Point, u32)> + 'a {
        self.0.iter().map(|p| (p.at, if p.share == 0 { 0 } else { (p.share as u32) << 24 | image.at(p.lender) & 0x00FF_FFFF }))
    }
}

/// Whether a window has square corners in a picture of the screen, whatever the system says of it: its edges then reach into the
/// corners with the colour they have further on.
pub fn look_square(image: &Bitmap, frame: Rect, radius: f32) -> bool {
    const NEAR: u32 = 4;
    let size = radius.ceil() as i32;
    let near = |a: u32, b: u32| (0..3).all(|i| (a >> (8 * i) & 255).abs_diff(b >> (8 * i) & 255) <= NEAR);
    // Of a circle, the outermost third of the edge shows nothing.
    let reach = (size / 3).max(1);
    let mut corners = 0;
    for (x, dx) in [(frame.l, 1), (frame.r - 1, -1)] {
        for (y, dy) in [(frame.t, 1), (frame.b - 1, -1)] {
            let all = Rect::spanning(Point::new(x, y), Point::new(x + dx * size * 2, y + dy * size * 2));
            if !image.bounds().contains_rect(all) {
                continue;
            }
            corners += 1;
            let along = |i: i32| (image.at(Point::new(x + dx * i, y)), image.at(Point::new(x, y + dy * i)));
            let further = along(size + 1);
            if !(0..reach).all(|i| near(along(i).0, further.0) && near(along(i).1, further.1)) {
                return false;
            }
        }
    }
    corners > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: Rect = Rect::new(20, 10, 120, 90);
    const BEHIND: u32 = 0x00FF_0000;
    const WINDOW: u32 = 0x0010_20C0;

    /// A window with round corners on a screen, painted as a system does.
    fn screen(radius: f32) -> Bitmap {
        let mut image = Bitmap::from_pixels(160, 120, vec![BEHIND; 160 * 120]);
        image.surface().fill(FRAME, WINDOW);
        for corner in Corners::round(FRAME, radius).0 {
            for (p, &share) in points(corner.place).zip(&corner.shares) {
                let mix = |shift: u32| {
                    let of = |c: u32| (c >> shift & 255) * if c == WINDOW { share as u32 } else { 255 - share as u32 };
                    ((of(WINDOW) + of(BEHIND)) / 255) << shift
                };
                image.surface().row(p.x, p.y, 1)[0] = mix(16) | mix(8) | mix(0);
            }
        }
        image
    }

    #[test]
    fn nothing_of_what_is_behind_a_window_is_left_and_all_of_the_window_is() {
        let image = screen(10.0);
        let cut: Vec<_> = Corners::round(FRAME, 10.0).cut(&image, FRAME).pixels(&image).collect();
        for corner in [Point::new(20, 10), Point::new(119, 10), Point::new(20, 89), Point::new(119, 89)] {
            assert!(cut.contains(&(corner, 0)), "{corner:?}");
        }
        assert!(cut.iter().any(|c| c.1 >> 24 > 0));
        for &(p, color) in &cut {
            assert!(color == 0 || color & 0x00FF_FFFF == WINDOW, "{p:?} has the colour of the window alone, not {color:08X}");
        }
        for p in points(FRAME).filter(|p| cut.iter().all(|c| c.0 != *p)) {
            assert_eq!(image.at(p), WINDOW, "{p:?}");
        }
        // The same on all four sides.
        for &(p, color) in &cut {
            assert!(cut.contains(&(Point::new(139 - p.x, p.y), color)) && cut.contains(&(Point::new(p.x, 99 - p.y), color)));
        }
    }

    #[test]
    fn the_corners_of_a_picture_of_the_window_alone_are_those_of_the_window() {
        let round = Corners::round(FRAME, 12.0);
        for glass in [255, 180] {
            let mut alone = Bitmap::from_pixels(100, 80, vec![glass << 24; 100 * 80]);
            for corner in &round.0 {
                for (p, &share) in points(corner.place).zip(&corner.shares) {
                    alone.surface().row(p.x - FRAME.l, p.y - FRAME.t, 1)[0] = (share as u32 * glass / 255) << 24;
                }
            }
            let image = screen(12.0);
            let shares = |c: &Corners| c.cut(&image, FRAME).pixels(&image).map(|(p, c)| (p, c >> 24)).collect::<Vec<_>>();
            let (mut found, mut expected) = (shares(&Corners::of_window(FRAME, &alone, 30)), shares(&round));
            found.sort_by_key(|(p, _)| (p.y, p.x));
            expected.sort_by_key(|(p, _)| (p.y, p.x));
            assert_eq!(found.len(), expected.len());
            assert!(found.iter().zip(&expected).all(|(a, b)| a.0 == b.0 && a.1.abs_diff(b.1) <= 2), "a window with alpha {glass}");
        }
        assert!(Corners::of_window(FRAME, &Bitmap::new(99, 80), 30).is_empty(), "the window has another size by now");
        let square = Bitmap::from_pixels(100, 80, vec![0xFF00_0000; 100 * 80]);
        assert!(Corners::of_window(FRAME, &square, 30).is_empty());
    }

    #[test]
    fn only_corners_in_the_area_are_cut() {
        let image = screen(10.0);
        let corners = Corners::round(FRAME, 10.0);
        assert!(corners.cut(&image, Rect::new(40, 10, 100, 90)).is_empty());
        let left = corners.cut(&image, Rect { r: 60, ..FRAME });
        assert!(!left.is_empty() && left.pixels(&image).all(|(p, _)| p.x < 60));
        // A window that reaches beyond the screen has no corners there.
        let beyond = Corners::round(Rect::new(-50, -50, 100, 80), 10.0).cut(&image, image.bounds());
        assert!(!beyond.is_empty() && beyond.pixels(&image).all(|(p, _)| p.x >= 90 && p.y >= 70));
        assert!(Corners::round(FRAME, 0.0).is_empty());
        Corners::round(Rect::new(0, 0, 5, 3), 40.0).cut(&image, image.bounds());
    }

    #[test]
    fn another_process_gets_the_same_corners() {
        for corners in [Corners::default(), Corners::round(FRAME, 11.0), Corners::round(FRAME.offset(-900, -50), 3.5)] {
            let word = corners.to_word();
            assert!(!word.is_empty() && !word.contains(' ') && word.len() < 2000, "{word}");
            assert_eq!(Corners::from_word(&word), Some(corners));
        }
        for wrong in ["", "1", "1,2,3,1,1", "0,0,2,1,1,255,3", "0,0,2,1,1,255,5", "0,0,2,1,1,256,4", "0,0,-2,1,1,0,4", "0,0,2,1,1,0"] {
            assert_eq!(Corners::from_word(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_video_is_black_and_a_gif_transparent_outside_the_corners() {
        let source = FRAME.offset(1000, 500);
        let corners = Corners::round(source, 10.0);
        for (width, height) in [(100, 80), (300, 240), (50, 40)] {
            let plan = VideoPlan { source, width, height };
            let covers = corners.covers(plan);
            assert_eq!(covers.len(), 4);
            let black = |p: Point| {
                let on = covers.iter().find(|(place, _)| place.contains(p));
                on.map_or(0, |(place, pixels)| pixels[((p.y - place.t) * place.width() + p.x - place.l) as usize] >> 24)
            };
            let holes = corners.holes(plan);
            for p in points(Rect::new(0, 0, width, height)) {
                let scale = width as f32 / 100.0;
                let from_edge = |v: i32, length: i32| (v.min(length - 1 - v) as f32 + 0.5) / scale;
                let (dx, dy) = (10.0 - from_edge(p.x, width), 10.0 - from_edge(p.y, height));
                let beyond = if dx > 0.0 && dy > 0.0 { dx.hypot(dy) - 10.0 } else { -10.0 };
                let is_hole = holes.contains(&((p.y * width + p.x) as usize));
                // A pixel of the video is up to two of the screen.
                if beyond > 2.0 {
                    assert_eq!((black(p), is_hole), (255, true), "{p:?} of {width}");
                } else if beyond < -2.0 {
                    assert_eq!((black(p), is_hole), (0, false), "{p:?} of {width}");
                }
            }
        }
        let inside = VideoPlan { source: source.inflate(-20), width: 60, height: 40 };
        assert!(corners.covers(inside).is_empty() && corners.holes(inside).is_empty());
    }

    #[test]
    fn what_is_kept_stays_whole() {
        let image = screen(10.0);
        let mut cut = Corners::round(FRAME, 10.0).cut(&image, FRAME);
        cut.keep(|p| p.x < 60);
        assert!(!cut.is_empty() && cut.pixels(&image).all(|(p, _)| p.x >= 60));
    }

    #[test]
    fn square_corners_are_told_from_round_ones() {
        assert!(!look_square(&screen(8.0), FRAME, 8.0));
        let mut image = screen(0.0);
        assert!(look_square(&image, FRAME, 8.0));
        // With a line around it, on a screen that has many colours.
        image.iter_mut().enumerate().for_each(|(i, p)| *p = if *p == WINDOW { WINDOW } else { (i as u32 * 40_503) & 0x00FF_FFFF });
        image.surface().fill(FRAME, 0x0080_8080);
        image.surface().fill(FRAME.inflate(-1), WINDOW);
        assert!(look_square(&image, FRAME, 8.0));
        assert!(!look_square(&image, image.bounds().inflate(50), 8.0), "none of its corners can be seen");
    }
}
