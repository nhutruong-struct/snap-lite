//! What is on the screen while SnapLite is tried: a window of its own process whose every pixel is known, so that a picture tells
//! exactly which part of it was captured. A counter at the top runs along, which shows whether a video moves.

use std::env;
use std::process::{Child, Command, ExitCode};

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::pixels::Bitmap;

use crate::platform;

/// Makes this program the one with the window.
pub const ARGUMENT: &str = "--scene";
/// How long the sides of the coloured squares are.
const CELL: i32 = 20;
const BITS: i32 = 16;
const BIT: i32 = 40;

/// In the picture: a square for each bit of the number of the frame, the lowest one first.
pub const COUNTER: Rect = Rect::from_size(60, 60, BITS * BIT, BIT);

/// In the picture: something that the window tells programs like screen readers about.
pub const PART: Rect = Rect::from_size(705, 505, 430, 310);

/// Without the number of the frame. No colour is so strong that a display could not show it.
pub fn color_at(p: Point) -> u32 {
    let square = (p.x / CELL) as u32 | ((p.y / CELL) as u32) << 16;
    let mixed = (square ^ 0x9E37_79B9).wrapping_mul(0x85EB_CA6B);
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0xC2B2_AE35);
    let channel = |shift: u32| 60 + 45 * ((mixed >> shift) & 3);
    0xFF00_0000 | channel(28) << 16 | channel(24) << 8 | channel(20)
}

fn square_of(bit: i32) -> Rect {
    Rect::from_size(COUNTER.l + bit * BIT, COUNTER.t, BIT, BIT)
}

/// The number of the frame, from something that knows how bright a pixel is.
pub fn read_counter(is_bright: impl Fn(Point) -> bool) -> u32 {
    let middle = |r: Rect| Point::new((r.l + r.r) / 2, (r.t + r.b) / 2);
    (0..BITS).filter(|&bit| is_bright(middle(square_of(bit)))).fold(0, |number, bit| number | 1 << bit)
}

/// Paints the picture, or only its counter when the rest is there already.
pub fn paint(picture: &mut Bitmap, frame: u32) {
    let bounds = picture.bounds();
    if frame == 0 {
        for y in 0..bounds.b {
            for x in 0..bounds.r {
                picture[(y * bounds.r + x) as usize] = color_at(Point::new(x, y));
            }
        }
    }
    for bit in 0..BITS {
        let r = square_of(bit).intersect(bounds);
        let color = if frame >> bit & 1 == 1 { 0xFFFF_FFFF } else { 0xFF00_0000 };
        for y in r.t..r.b {
            for x in r.l..r.r {
                picture[(y * bounds.r + x) as usize] = color;
            }
        }
    }
}

/// How far the window that scrolls goes, in pixels.
pub const SCROLLED: i32 = 900;
const SCROLL_STEP: i32 = 5;
/// For how many frames it stands still at each end, as a page does that cannot go further.
const STILL: u32 = 90;

/// Where in the picture the window that scrolls begins. It does so by itself: wheels turn differently on every system.
fn scrolled_at(frame: u32) -> i32 {
    let way = (SCROLLED / SCROLL_STEP) as u32;
    let step = frame % (2 * (STILL + way));
    let down = step.saturating_sub(STILL).min(way);
    let up = step.saturating_sub(2 * STILL + way);
    (down - up) as i32 * SCROLL_STEP
}

/// How long it takes to go down and up again, in seconds.
pub const SCROLL_TIME: f32 = 2.0 * (STILL as i32 + SCROLLED / SCROLL_STEP) as f32 / 60.0;

/// The same picture without a counter, as a long page in a window that shows a part of it.
fn paint_scrolling(picture: &mut Bitmap, frame: u32) {
    let (bounds, from) = (picture.bounds(), scrolled_at(frame));
    if frame > 0 && from == scrolled_at(frame - 1) {
        return;
    }
    for y in 0..bounds.b {
        for x in 0..bounds.r {
            picture[(y * bounds.r + x) as usize] = color_at(Point::new(x, y + from));
        }
    }
}

/// What the window with the scene is like.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    /// It goes down and up again by itself all the time.
    Scrolling,
    /// The system rounds its corners.
    Round,
}

/// The window, for as long as this lives.
pub struct Scene {
    process: Child,
    /// Where it is on the screen.
    pub area: Rect,
}

impl Scene {
    pub fn show(area: Rect, kind: Kind) -> Result<Self, String> {
        let program = env::current_exe().map_err(|e| e.to_string())?;
        let place = [area.l, area.t, area.width(), area.height(), kind as i32].map(|n| n.to_string());
        let process = Command::new(program).arg(ARGUMENT).args(place).spawn().map_err(|e| format!("the scene: {e}"))?;
        Ok(Self { process, area })
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// The process with the window: left, top, width and height follow, and its kind.
pub fn run(arguments: impl Iterator<Item = String>) -> ExitCode {
    let numbers: Vec<i32> = arguments.filter_map(|a| a.parse().ok()).collect();
    if let [x, y, w, h, kind] = numbers[..] {
        let paint = if kind == Kind::Scrolling as i32 { paint_scrolling } else { paint };
        platform::show_scene(Rect::from_size(x, y, w, h), PART, kind == Kind::Round as i32, paint);
    }
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counter_can_be_read_back() {
        let mut picture = Bitmap::new(800, 200);
        for frame in [0, 1, 2, 777, 65_535] {
            paint(&mut picture, frame);
            assert_eq!(read_counter(|p| picture.at(p) & 0xFF > 128), frame);
        }
        assert_eq!(picture.at(Point::new(5, 5)), color_at(Point::new(5, 5)));
    }

    #[test]
    fn the_page_goes_down_and_up_again_step_by_step() {
        let all: Vec<i32> = (0..1000).map(scrolled_at).collect();
        assert!(all[..STILL as usize].iter().all(|&at| at == 0));
        assert_eq!(all.iter().max(), Some(&SCROLLED));
        assert!(all.iter().filter(|&&at| at == SCROLLED).count() > STILL as usize);
        assert!(all.windows(2).all(|two| (two[0] - two[1]).abs() <= SCROLL_STEP));
        assert_eq!(all[(SCROLL_TIME * 60.0).round() as usize], 0);
    }

    #[test]
    fn squares_beside_each_other_mostly_differ() {
        let differ = |dx: i32, dy: i32| {
            let all = (0..60).flat_map(|x| (0..40).map(move |y| Point::new(x * CELL, y * CELL)));
            all.filter(|p| color_at(*p) != color_at(Point::new(p.x + dx * CELL, p.y + dy * CELL))).count()
        };
        assert!(differ(1, 0) > 2200 && differ(0, 1) > 2200 && differ(1, 1) > 2200);
    }
}
