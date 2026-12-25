//! Two thin dashed lines through the mouse, across the whole monitor, to line up the edges of a selection with what is on the
//! screen.

use crate::geometry::{Point, Rect, scaled};
use crate::pixels::Surface;

const LIGHT: u32 = 0xFFFF_FFFF;
const DARK: u32 = 0xFF1B_1E24;

/// Empty when they are not shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crosshair {
    pub at: Point,
    pub monitor: Rect,
    pub scale: f32,
}

impl Crosshair {
    /// The one from the left to the right, and the one from the top to the bottom.
    pub fn lines(&self) -> [Rect; 2] {
        let Self { at, monitor, scale } = *self;
        let thin = (scale as i32).max(1);
        let lines = [Rect { t: at.y, b: at.y + thin, ..monitor }, Rect { l: at.x, r: at.x + thin, ..monitor }];
        lines.map(|line| line.intersect(monitor))
    }

    /// Light dashes with dark ones between them: on any picture one of the two is seen.
    pub fn paint(&self, s: &mut Surface) {
        let dash = scaled(4.0, self.scale).max(1);
        for line in self.lines() {
            let seen = line.intersect(s.area());
            if seen.is_empty() {
                continue;
            }
            s.fill(seen, DARK);
            // The dashes stand still while the line moves.
            let is_flat = line.width() > line.height();
            let (start, from, to) = if is_flat { (line.l, seen.l, seen.r) } else { (line.t, seen.t, seen.b) };
            let first = start + (from - start) / (2 * dash) * (2 * dash);
            for d in (first..to).step_by(2 * dash as usize) {
                let part = if is_flat { Rect { l: d, r: d + dash, ..seen } } else { Rect { t: d, b: d + dash, ..seen } };
                s.fill(part.intersect(seen), LIGHT);
            }
        }
    }
}
