//! Where the mouse was clicked over the last moments, for the ring that marks a click in the video.

use std::sync::{Mutex, MutexGuard, PoisonError};

use super::{clock::SECOND, pointer_path};
use crate::geometry::Point;

/// How long a ring grows and fades.
pub const DURATION: i64 = SECOND * 45 / 100;
/// Pictures of one ring: a new one in almost every frame at 60 frames per second.
pub const STEPS: i32 = 24;
/// As many clicks as there can be rings at once.
pub const MOST: usize = 8;

#[derive(Default)]
struct Clicks {
    ring: [(i64, Point); MOST],
    count: usize,
}

/// Written by the thread that follows the mouse and read by the one that records.
#[derive(Default)]
pub struct ClickRings {
    clicks: Mutex<Clicks>,
}

impl ClickRings {
    fn clicks(&self) -> MutexGuard<'_, Clicks> {
        self.clicks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn add(&self, moment: i64, at: Point) {
        let mut clicks = self.clicks();
        let index = clicks.count % MOST;
        clicks.ring[index] = (moment, at);
        clicks.count += 1;
    }

    /// The rings in the picture of a moment, as late as the pointer ([`pointer_path::DELAY`]). Returns how many; the step
    /// of each says how far it has faded.
    pub fn at(&self, moment: i64, rings: &mut [(Point, i32)]) -> usize {
        let moment = moment - pointer_path::DELAY;
        let clicks = self.clicks();
        let mut n = 0;
        for i in clicks.count.saturating_sub(MOST)..clicks.count {
            if n == rings.len() {
                break;
            }
            let (clicked, at) = clicks.ring[i % MOST];
            let age = moment - clicked;
            if (0..DURATION).contains(&age) {
                rings[n] = (at, (age * STEPS as i64 / DURATION) as i32);
                n += 1;
            }
        }
        n
    }
}

/// The width and height of the picture of a ring. `scale` is pixels of the video per 96-dpi pixel of the screen.
pub fn size_of(scale: f32) -> i32 {
    2 * (27.0 * scale).ceil() as i32 + 1
}

/// Draws one step of the ring into `size * size` pixels: yellow, as highlighters are, with premultiplied alpha.
pub fn draw(pixels: &mut [u32], size: i32, step: i32, scale: f32) {
    let t = step as f32 / STEPS as f32;
    let (eased, fade) = (1.0 - (1.0 - t) * (1.0 - t), 1.0 - t * t);
    let (radius, width, c) = ((12.0 + 13.0 * eased) * scale, 2.5 * scale, size as f32 / 2.0);
    for (y, row) in (0..size).zip(pixels.chunks_exact_mut(size.max(1) as usize)) {
        for (x, pixel) in (0..size).zip(row) {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let d = (dx * dx + dy * dy).sqrt();
            let inside = (radius - d + 0.5).clamp(0.0, 1.0);
            let ring = (width / 2.0 - (d - radius).abs() + 0.5).clamp(0.0, 1.0);
            let alpha = fade * (1.0 - (1.0 - 0.30 * inside) * (1.0 - 0.95 * ring));
            let part = |value: u32| (value as f32 * alpha + 0.5) as u32;
            *pixel = part(255) << 24 | part(0xFF) << 16 | part(0xC8) << 8 | part(0x0A);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: i64 = 10_000;

    #[test]
    fn a_ring_starts_with_the_click_grows_and_is_gone_soon() {
        let rings = ClickRings::default();
        let mut found = [(Point::default(), 0); 8];
        let delay = pointer_path::DELAY;
        assert_eq!(rings.at(1000 * MS, &mut found), 0);
        rings.add(1000 * MS, Point::new(10, 20));
        rings.add(1200 * MS, Point::new(30, 40));
        assert_eq!(rings.at(1000 * MS + delay - 1, &mut found), 0); // as late as the pointer
        assert_eq!(rings.at(1000 * MS + delay, &mut found), 1);
        assert_eq!(found[0], (Point::new(10, 20), 0));
        assert_eq!(rings.at(1200 * MS + delay, &mut found), 2);
        assert_eq!(found[1].0, Point::new(30, 40));
        assert!((8..=14).contains(&found[0].1));
        assert_eq!(rings.at(1200 * MS + delay + DURATION, &mut found), 0);
        // More clicks than it remembers.
        for i in 0..50 {
            rings.add((3000 + i) * MS, Point::new(i as i32, 0));
        }
        assert_eq!(rings.at(3050 * MS + delay, &mut found), 8);
    }

    #[test]
    fn every_step_is_inside_its_picture_and_the_last_is_almost_gone() {
        for scale in [1.0, 3.0] {
            let size = size_of(scale);
            let n = size as usize;
            let mut pixels = vec![0; n * n];
            let mut most = 256;
            for step in 0..STEPS {
                draw(&mut pixels, size, step, scale);
                assert!((0..n).all(|i| pixels[i] | pixels[i * n] | pixels[i * n + n - 1] | pixels[(n - 1) * n + i] == 0));
                // premultiplied
                assert!(pixels.iter().all(|p| (p >> 16 & 255) <= p >> 24 && (p >> 8 & 255) <= p >> 24 && (p & 255) <= p >> 24));
                let strongest = pixels.iter().map(|p| p >> 24).max().unwrap();
                assert!(strongest <= most);
                most = strongest;
            }
            assert!((1..=40).contains(&most));
        }
    }
}
