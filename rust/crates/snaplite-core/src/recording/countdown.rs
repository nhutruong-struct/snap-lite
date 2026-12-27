//! The seconds left until something is captured, as a large number in a ring that empties.

use super::clock::SECOND;
use crate::bar;
use crate::canvas::{Align, Canvas};
use crate::geometry::{Rect, scaled};
use crate::pixels::Surface;
use crate::text::{self, Font};

/// Of the square that it is painted in.
pub fn size_of(scale: f32) -> i32 {
    scaled(132.0, scale)
}

/// The number to show when so much time is left: 3 for the whole first second of three.
pub fn number_for(left: i64) -> i64 {
    (left + SECOND - 1) / SECOND
}

pub fn place(area: Rect, monitor: Rect, scale: f32) -> Rect {
    Rect::in_middle(area, monitor, size_of(scale), size_of(scale))
}

/// `part` is how much of the whole time is left, from 1 to 0.
pub fn paint(s: &mut Surface, number: i64, part: f32, scale: f32) {
    let size = size_of(scale);
    s.fill(Rect::new(0, 0, size, size), bar::FILL);
    let (at, width) = (14.0 * scale, 5.0 * scale);
    let d = size as f32 - 2.0 * at;
    let g = &mut Canvas::new(s, Align::Edges);
    g.ellipse(bar::BORDER, width, at, at, d, d);
    if part > 0.0 {
        g.arc(bar::ACCENT, width, at, at, d, d, -90.0, 360.0 * part.min(1.0));
    }
    let (text, font) = (number.to_string(), Font::typed(scaled(60.0, scale)));
    text::draw(s, &text, (size - text::width(&text, font)) / 2, text::centre(0, size, font), font, bar::INK);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;
    use crate::pixels::Bitmap;

    #[test]
    fn each_number_is_shown_for_a_whole_second() {
        let left = [3 * SECOND, 2 * SECOND + 1, 2 * SECOND, SECOND + 1, SECOND, 1];
        assert_eq!(left.map(number_for), [3, 3, 2, 2, 1, 1]);
    }

    #[test]
    fn it_is_in_the_middle_of_the_area_but_never_leaves_the_monitor() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        let middle = place(Rect::new(400, 200, 1400, 800), monitor, 1.0);
        assert_eq!(((middle.l + middle.r) / 2, (middle.t + middle.b) / 2), (900, 500));
        for area in [Rect::new(0, 0, 20, 20), Rect::new(1900, 1060, 1920, 1080)] {
            assert!(monitor.contains_rect(place(area, monitor, 1.5)));
        }
    }

    #[test]
    fn the_ring_empties_as_the_time_runs_out() {
        let lit = |part, number| {
            let size = size_of(1.5);
            let mut face = Bitmap::new(size, size);
            paint(&mut face.surface(), number, part, 1.5);
            assert_ne!(face.at(Point::new(size / 2, size / 2)) & 0x00FF_FFFF, 0);
            face.iter().filter(|&&p| p & 0x00FF_FFFF == bar::ACCENT & 0x00FF_FFFF).count()
        };
        let (full, some, little) = (lit(1.0, 10), lit(0.6, 3), lit(0.1, 1));
        assert!(full > some && some > little && little > 0, "{full}, {some}, {little}");
    }
}
