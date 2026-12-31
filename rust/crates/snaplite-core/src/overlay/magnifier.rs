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

/// Where the magnifier is, seen from the mouse: the quadrants as counted in mathematics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quadrant {
    #[default]
    TopRight,
    TopLeft,
    BottomLeft,
    BottomRight,
}

/// In the order in which they are tried.
const QUADRANTS: [Quadrant; 4] = [Quadrant::TopRight, Quadrant::TopLeft, Quadrant::BottomLeft, Quadrant::BottomRight];

/// Beside the mouse, where it covers nothing of `avoid`: the selection, or where a new one is usually dragged to. Above and to the
/// right comes first, because that is free both before the first point and while dragging down and to the right. `was` is where it
/// is now: it stays there for as long as that is free, so that it does not jump to and fro while a drag is nearly flat. Where no
/// place is free, it goes where it covers least, but never over the mouse. Always inside the monitor. `hint` when there is a line
/// for what the C key does.
pub fn place(mouse: Point, monitor: Rect, scale: f32, hint: bool, avoid: Rect, was: Option<Quadrant>) -> (Rect, Quadrant) {
    let Sizes { cell, pad, font } = sizes(scale);
    let (line, away) = (text::line_height(font), scaled(20.0, scale));
    let text = if hint { text::width(strings::copy_color_hint(), font).max(text::width(strings::color_copied(), font)) } else { 0 };
    let w = (COLUMNS * cell).max(text) + 2 * pad;
    let h = ROWS * cell + if hint { 2 } else { 1 } * line + 3 * pad;
    // The plus that stands for the pointer, and a little room around it.
    let mouse_area = Rect::at(mouse).inflate(away / 2);
    let candidates = QUADRANTS.map(|q| {
        let right = matches!(q, Quadrant::TopRight | Quadrant::BottomRight);
        let below = matches!(q, Quadrant::BottomLeft | Quadrant::BottomRight);
        let x = if right { mouse.x + away } else { mouse.x + 1 - away - w };
        let y = if below { mouse.y + away } else { mouse.y + 1 - away - h };
        let beside = Rect::from_size(x, y, w, h);
        let r =
            beside.offset((monitor.r - beside.r).min(0).max(monitor.l - beside.l), (monitor.b - beside.b).min(0).max(monitor.t - beside.t));
        let covered = r.intersect(avoid);
        let covered = covered.width() as i64 * covered.height() as i64;
        Place { quadrant: q, rect: r, fits: r == beside, hides_mouse: r.intersects(mouse_area), covered }
    });
    let of = |q: Quadrant| candidates[q as usize];
    let free = |p: &Place| p.fits && p.covered == 0;
    if let Some(p) = was.map(of).filter(free).or(candidates.iter().copied().find(free)) {
        return (p.rect, p.quadrant);
    }
    let best = candidates.into_iter().min_by_key(|p| (p.hides_mouse, p.covered, !p.fits)).expect("there are four");
    // Only for a clear gain, or it would jump between two that cover about as much.
    let keep = was.map(of).filter(|p| !p.hides_mouse && p.covered <= best.covered + w as i64 * h as i64 / 8);
    let chosen = keep.unwrap_or(best);
    (chosen.rect, chosen.quadrant)
}

#[derive(Clone, Copy)]
struct Place {
    quadrant: Quadrant,
    rect: Rect,
    /// Nothing had to be moved to keep it on the monitor.
    fits: bool,
    hides_mouse: bool,
    /// Pixels of what it should not cover.
    covered: i64,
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
