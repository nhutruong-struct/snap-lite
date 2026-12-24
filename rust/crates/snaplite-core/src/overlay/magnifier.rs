//! Enlarged pixels beside the mouse, with the colour under it: for exact edges and for picking a colour.

use crate::bar;
use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, Rect, scaled};
use crate::pixels::{Bitmap, Surface};
use crate::strings;
use crate::text::{self, Font};

// Odd, so that there is a pixel in the middle.
const COLUMNS: i32 = 19;
const ROWS: i32 = 11;

struct Sizes {
    cell: i32,
    pad: i32,
    font: Font,
}

fn sizes(scale: f32) -> Sizes {
    Sizes { cell: scaled(7.0, scale), pad: scaled(6.0, scale), font: Font::label(scaled(12.0, scale)) }
}

/// The colour as designers and programmers write it.
pub fn color_at(image: &Bitmap, p: Point) -> String {
    format!("#{:06X}", image.at(p) & 0xFF_FFFF)
}

/// Below and to the right of the mouse, or on the other side where the monitor ends. `hint` when there is a line for what the C
/// key does.
pub fn place(mouse: Point, monitor: Rect, scale: f32, hint: bool) -> Rect {
    let Sizes { cell, pad, font } = sizes(scale);
    let (line, away) = (text::line_height(font), scaled(20.0, scale));
    let text = if hint { text::width(strings::copy_color_hint(), font).max(text::width(strings::color_copied(), font)) } else { 0 };
    let w = (COLUMNS * cell).max(text) + 2 * pad;
    let h = ROWS * cell + if hint { 2 } else { 1 } * line + 3 * pad;
    let beside = |at: i32, size: i32, low: i32, high: i32| if at + away + size > high { low.max(at - away - size) } else { at + away };
    Rect::from_size(beside(mouse.x, w, monitor.l, monitor.r), beside(mouse.y, h, monitor.t, monitor.b), w, h)
}

/// `hint` is what the C key does or has just done.
pub fn paint(s: &mut Surface, panel: Rect, image: &Bitmap, mouse: Point, scale: f32, hint: Option<&str>) {
    if !panel.inflate(bar::reach(scale)).intersects(s.area()) {
        return;
    }
    let Sizes { cell, pad, font } = sizes(scale);
    let line = text::line_height(font);
    let (left, top) = (panel.l + (panel.width() - COLUMNS * cell) / 2, panel.t + pad);
    bar::panel(&mut Canvas::new(s, Align::Edges), panel, 10.0, scale);

    for y in 0..ROWS {
        for x in 0..COLUMNS {
            let p = Point::new(mouse.x + x - COLUMNS / 2, mouse.y + y - ROWS / 2);
            let color = if image.bounds().contains(p) { image.at(p) } else { bar::HOVER };
            s.fill(Rect::from_size(left + x * cell, top + y * cell, cell, cell), color);
        }
    }
    // The pixel under the mouse, in a frame that shows on light and on dark.
    let thin = (scale as i32).max(1);
    let middle = Rect::from_size(left + COLUMNS / 2 * cell, top + ROWS / 2 * cell, cell, cell);
    let color = image.at(mouse);
    s.fill(middle.inflate(2 * thin), 0);
    s.fill(middle.inflate(thin), 0x00FF_FFFF);
    s.fill(middle, color);

    let (below, swatch) = (top + ROWS * cell + pad, scaled(10.0, scale));
    let patch = Rect::from_size(left, below + (line - swatch) / 2, swatch, swatch);
    Canvas::new(s, Align::Edges).bordered_rect(patch, 2.0 * scale, color | 0xFF00_0000, bar::INK_OFF);
    text::draw(s, &color_at(image, mouse), left + swatch + pad, below, font, bar::INK);
    if let Some(hint) = hint {
        text::draw(s, hint, left, below + line, font, bar::INK_DIM);
    }
}
