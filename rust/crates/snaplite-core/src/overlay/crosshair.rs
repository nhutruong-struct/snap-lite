//! Two fine dashed lines through the mouse, across the whole monitor, to line up the edges of a selection with what is on the
//! screen, and a plus where they meet. The plus takes the place of the pointer of the system, which looks different everywhere and
//! would not keep up with the lines.

use crate::geometry::{Point, Rect, scaled};
use crate::pixels::Surface;

const LIGHT: u32 = 0xFFFF_FFFF;
const DARK: u32 = 0xFF1B_1E24;
const BLACK: u32 = 0xFF00_0000;

/// How far the plus goes from the mouse, with its edge.
const REACH: f32 = 11.0;

/// Empty when they are not shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crosshair {
    pub at: Point,
    pub monitor: Rect,
    pub scale: f32,
}

impl Crosshair {
    pub fn is_shown(&self) -> bool {
        !self.monitor.is_empty()
    }

    /// One pixel of the monitor up to 300 %: fine, but still a whole pixel, so it stays sharp.
    fn thin(&self) -> i32 {
        scaled(0.5, self.scale).max(1)
    }

    /// The one from the left to the right, and the one from the top to the bottom.
    pub fn lines(&self) -> [Rect; 2] {
        let Self { at, monitor, .. } = *self;
        let thin = self.thin();
        let lines = [Rect { t: at.y, b: at.y + thin, ..monitor }, Rect { l: at.x, r: at.x + thin, ..monitor }];
        lines.map(|line| line.intersect(monitor))
    }

    /// The two arms of the plus with their edge, also where they leave the monitor.
    fn plus(&self) -> [Rect; 2] {
        let (at, thin, reach) = (self.at, self.thin(), scaled(REACH, self.scale));
        let middle = Rect::from_size(at.x, at.y, thin, thin);
        [
            Rect { l: middle.l - reach, r: middle.r + reach, t: middle.t - thin, b: middle.b + thin },
            Rect { l: middle.l - thin, r: middle.r + thin, t: middle.t - reach, b: middle.b + reach },
        ]
    }

    /// Everything that has to be painted again when this comes or goes.
    pub fn parts(&self) -> impl Iterator<Item = Rect> + use<> {
        let monitor = self.monitor;
        self.lines().into_iter().chain(self.plus().map(|arm| arm.intersect(monitor)))
    }

    /// Black with a white edge, to be seen on any picture.
    pub fn paint_plus(&self, s: &mut Surface) {
        if !self.is_shown() {
            return;
        }
        let (arms, area) = (self.plus(), self.monitor.intersect(s.area()));
        arms.into_iter().for_each(|arm| s.fill(arm.intersect(area), LIGHT));
        arms.into_iter().for_each(|arm| s.fill(arm.inflate(-self.thin()).intersect(area), BLACK));
    }

    /// Light dashes with dark ones between them: on any picture one of the two is seen.
    pub fn paint_lines(&self, s: &mut Surface) {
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
