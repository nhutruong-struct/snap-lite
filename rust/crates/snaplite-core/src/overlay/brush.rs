//! The pointer while there is something to draw with: a ring as large as the line, in its colour. The plus of the system would look
//! as if an area were chosen. It is empty, so that what is under the mouse can be seen.

use super::shapes::{Form, GREEN, RED, Shape, Sign};
use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, Rect};
use crate::pixels::Surface;

const LIGHT: u32 = 0xFFFF_FFFF;
const DARK: u32 = 0x9910_1418;

/// What is empty in the middle is at least this wide, or the ring would be hard to see.
const SMALLEST: f32 = 8.0;
/// The widths of the colour, of it with its light edges, and of both with the dark ones.
const WIDTHS: [f32; 3] = [1.5, 2.5, 3.25];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brush {
    at: Point,
    color: u32,
    /// Of what is empty in the middle.
    size: f32,
    scale: f32,
}

impl Brush {
    /// The one that fits what is drawn, or what a click would leave.
    pub fn of(shape: &Shape, at: Point, scale: f32) -> Self {
        let (color, size) = match shape {
            Shape::Stretched { form: Form::Pixelate { .. }, .. } => (LIGHT, 0.0),
            Shape::Stroke { color, width, .. } | Shape::Stretched { color, width, .. } => (*color, *width),
            Shape::Step { color, radius, .. } => (*color, radius * 2.0),
            Shape::Mark { sign, size, .. } => (if *sign == Sign::Tick { GREEN } else { RED }, size * 2.0),
            Shape::Text { color, .. } => (*color, 0.0),
        };
        Self { at, color: color | 0xFF00_0000, size: size.max(SMALLEST * scale), scale }
    }

    /// Every pixel it can touch.
    pub fn bounds(&self) -> Rect {
        Rect::at(self.at).inflate((self.size / 2.0 + WIDTHS[2] * self.scale) as i32 + 2)
    }

    pub fn paint(&self, s: &mut Surface) {
        let [color, light, dark] = WIDTHS.map(|width| width * self.scale);
        let across = self.size + dark;
        let (x, y) = (self.at.x as f32 - across / 2.0, self.at.y as f32 - across / 2.0);
        let mut g = Canvas::new(s, Align::Middles);
        for (ink, width) in [(DARK, dark), (LIGHT, light), (self.color, color)] {
            g.ellipse(ink, width, x, y, across, across);
        }
    }
}
