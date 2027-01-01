//! All icons, as thin rounded lines on a 20×20 grid. Drawn rather than loaded: they stay sharp at every scale, take any
//! colour, and there is no file to ship.

use crate::canvas::{Align, Canvas};
use crate::geometry::{PointF, Rect};
use crate::overlay::shapes::HEAD_HALF;
use crate::pixels::Bitmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    // drawing
    Pen,
    Line,
    Arrow,
    Box,
    Ellipse,
    Marker,
    Text,
    Step,
    Pixelate,
    Tick,
    /// There is more to choose from below.
    More,
    Color,
    Undo,
    Redo,
    // what to do with a picture or a video
    Copy,
    Save,
    /// A long page that is scrolled.
    Scroll,
    Pin,
    Close,
    Trash,
    // what to capture
    Region,
    Screen,
    ScreenNoTaskbar,
    LastArea,
    Timer,
    // recording
    SystemSound,
    Microphone,
    Pointer,
    ClickMark,
    ClickSound,
    Countdown,
    FrameRate,
    Film,
    Gif,
    Record,
    Stop,
    Pause,
    Play,
    Grip,
    // windows and menus
    Image,
    Video,
    Keyboard,
    Sliders,
    Folder,
    Info,
    Exit,
}

/// On an empty ground, with premultiplied alpha, as menus want it.
pub fn picture(glyph: Glyph, size: i32, ink: u32) -> Vec<u32> {
    // Drawing only goes over a picture. What an icon looks like on black and on white tells how much it covers.
    let [black, white] = [0, 0x00FF_FFFF].map(|ground| {
        let mut b = Bitmap::new(size, size);
        b.fill(ground);
        let area = b.bounds();
        draw(&mut Canvas::new(&mut b.surface(), Align::Edges), glyph, area, ink, size as f32 / 20.0, 0);
        b
    });
    let cover = |black: u32, white: u32| {
        let green = |c: u32| c >> 8 & 255;
        let alpha = 255 - green(white).saturating_sub(green(black));
        alpha << 24 | black & 0x00FF_FFFF
    };
    black.iter().zip(white.iter()).map(|(&b, &w)| cover(b, w)).collect()
}

/// Draws an icon in the middle of an area.
///
/// `scale` is the size of one unit of the grid in pixels. `fill` is the colour that [`Glyph::Color`] shows, and that of the dot
/// in [`Glyph::Record`].
pub fn draw(g: &mut Canvas, glyph: Glyph, area: Rect, ink: u32, scale: f32, fill: u32) {
    let k = scale;
    let (ox, oy) = (area.l as f32 + (area.width() as f32 - 20.0 * k) / 2.0, area.t as f32 + (area.height() as f32 - 20.0 * k) / 2.0);
    let w = 1.5 * k;
    let p = |x: f32, y: f32| PointF::new(ox + x * k, oy + y * k);
    let x = |x: f32| ox + x * k;
    let y = |y: f32| oy + y * k;

    match glyph {
        Glyph::Pen => {
            g.polygon(ink, w, &[p(3.5, 16.5), p(4.4, 12.6), p(13.1, 3.9), p(16.1, 6.9), p(7.4, 15.6)]);
            g.lines(ink, w, &[p(11.0, 6.0), p(14.0, 9.0)]);
        }
        Glyph::Line => {
            g.lines(ink, w * 1.15, &[p(4.0, 16.0), p(16.0, 4.0)]);
        }
        Glyph::Arrow => {
            // With the filled head of the arrow that it draws.
            let (tip, head) = (16.8, 7.0);
            let (back, side) = (tip - head, head * HEAD_HALF);
            g.lines(ink, w * 1.1, &[p(3.8, 16.2), p(back + 1.0, 20.0 - back - 1.0)]);
            g.fill_polygon(ink, &[p(tip, 20.0 - tip), p(back - side, 20.0 - back - side), p(back + side, 20.0 - back + side)]);
        }
        Glyph::Box => {
            g.round_frame(ink, w, x(3.0), y(4.5), 14.0 * k, 11.0 * k, 2.0 * k);
        }
        Glyph::Ellipse => {
            g.ellipse(ink, w, x(2.8), y(4.2), 14.4 * k, 11.6 * k);
        }
        Glyph::Marker => {
            g.polygon(ink, w, &[p(7.0, 9.5), p(12.5, 3.2), p(16.6, 6.8), p(11.0, 13.0)]);
            g.fill_polygon(ink, &[p(7.0, 9.5), p(11.0, 13.0), p(8.6, 14.2), p(5.2, 14.2)]);
            g.lines(0xFFFF_D60A, 2.2 * k, &[p(4.0, 17.3), p(16.0, 17.3)]);
        }
        Glyph::Text => {
            g.lines(ink, w, &[p(4.5, 6.5), p(4.5, 4.0), p(15.5, 4.0), p(15.5, 6.5)]);
            g.lines(ink, w, &[p(10.0, 4.0), p(10.0, 16.0)]);
            g.lines(ink, w, &[p(7.8, 16.0), p(12.2, 16.0)]);
        }
        Glyph::Step => {
            g.ellipse(ink, w, x(3.0), y(3.0), 14.0 * k, 14.0 * k);
            g.lines(ink, w, &[p(8.5, 7.9), p(10.4, 6.5), p(10.4, 13.5)]);
        }
        Glyph::Pixelate => {
            for i in 0..16 {
                let (column, row) = (i % 4, i / 4);
                let alpha = match (column + row) % 2 == 0 {
                    true => 0xFF,
                    false if column * row % 3 == 0 => 0x40,
                    false => 0x80,
                };
                let (left, top) = (4.0 + column as f32 * 3.0, 4.0 + row as f32 * 3.0);
                let corners = [p(left, top), p(left + 3.0, top), p(left + 3.0, top + 3.0), p(left, top + 3.0)];
                g.fill_polygon(alpha << 24 | ink & 0xFF_FFFF, &corners);
            }
        }
        Glyph::Tick => {
            g.lines(ink, w * 1.3, &[p(4.0, 10.6), p(8.2, 14.8), p(16.0, 5.6)]);
        }
        Glyph::More => {
            g.lines(ink, w, &[p(7.2, 8.8), p(10.0, 11.6), p(12.8, 8.8)]);
        }
        Glyph::Color => {
            g.fill_ellipse(fill, x(4.0), y(4.0), 12.0 * k, 12.0 * k);
            g.ellipse(0xFFFF_FFFF, w, x(2.8), y(2.8), 14.4 * k, 14.4 * k);
        }
        Glyph::Undo => {
            g.lines(ink, w, &[p(4.0, 7.5), p(12.0, 7.5)]);
            g.arc(ink, w, x(8.0), y(7.5), 8.0 * k, 8.0 * k, -90.0, 180.0);
            g.lines(ink, w, &[p(12.0, 15.5), p(7.5, 15.5)]);
            g.lines(ink, w, &[p(7.3, 4.2), p(4.0, 7.5), p(7.3, 10.8)]);
        }
        Glyph::Redo => {
            g.lines(ink, w, &[p(16.0, 7.5), p(8.0, 7.5)]);
            g.arc(ink, w, x(4.0), y(7.5), 8.0 * k, 8.0 * k, 90.0, 180.0);
            g.lines(ink, w, &[p(8.0, 15.5), p(12.5, 15.5)]);
            g.lines(ink, w, &[p(12.7, 4.2), p(16.0, 7.5), p(12.7, 10.8)]);
        }
        Glyph::Copy => {
            g.round_frame(ink, w, x(7.0), y(7.0), 10.0 * k, 10.0 * k, 2.0 * k);
            g.lines(
                ink,
                w,
                &[p(4.6, 13.0), p(4.0, 13.0), p(3.0, 12.0), p(3.0, 4.0), p(4.0, 3.0), p(12.0, 3.0), p(13.0, 4.0), p(13.0, 4.6)],
            );
        }
        Glyph::Save => {
            g.lines(ink, w, &[p(10.0, 3.0), p(10.0, 12.2)]);
            g.lines(ink, w, &[p(6.2, 8.6), p(10.0, 12.4), p(13.8, 8.6)]);
            g.lines(ink, w, &[p(3.5, 13.5), p(3.5, 16.7), p(16.5, 16.7), p(16.5, 13.5)]);
        }
        Glyph::Scroll => {
            // A page that goes on below, and the way it moves.
            g.lines(ink, w, &[p(4.0, 16.8), p(4.0, 3.2), p(12.2, 3.2), p(12.2, 16.8)]);
            g.lines(ink, w, &[p(6.6, 6.6), p(9.6, 6.6)]);
            g.lines(ink, w, &[p(6.6, 9.8), p(9.6, 9.8)]);
            g.lines(ink, w, &[p(6.6, 13.0), p(9.6, 13.0)]);
            g.lines(ink, w, &[p(16.2, 5.0), p(16.2, 15.6)]);
            g.lines(ink, w, &[p(14.4, 13.6), p(16.2, 15.8), p(18.0, 13.6)]);
        }
        Glyph::Pin => {
            g.lines(ink, w, &[p(6.6, 3.2), p(13.4, 3.2)]);
            g.lines(ink, w, &[p(8.0, 3.2), p(8.0, 8.2), p(5.4, 11.6), p(14.6, 11.6), p(12.0, 8.2), p(12.0, 3.2)]);
            g.lines(ink, w, &[p(10.0, 11.6), p(10.0, 17.0)]);
        }
        Glyph::Close => {
            g.lines(ink, w * 1.1, &[p(5.0, 5.0), p(15.0, 15.0)]);
            g.lines(ink, w * 1.1, &[p(15.0, 5.0), p(5.0, 15.0)]);
        }
        Glyph::Trash => {
            g.lines(ink, w, &[p(3.8, 5.6), p(16.2, 5.6)]);
            g.lines(ink, w, &[p(7.8, 5.4), p(8.2, 3.2), p(11.8, 3.2), p(12.2, 5.4)]);
            g.lines(ink, w, &[p(5.3, 5.6), p(6.2, 16.8), p(13.8, 16.8), p(14.7, 5.6)]);
            g.lines(ink, w * 0.8, &[p(8.5, 8.6), p(8.7, 13.8)]);
            g.lines(ink, w * 0.8, &[p(11.5, 8.6), p(11.3, 13.8)]);
        }
        Glyph::Region => {
            for (x, y, dx, dy) in [(3.5, 3.5, 4.0, 4.0), (16.5, 3.5, -4.0, 4.0), (3.5, 16.5, 4.0, -4.0), (16.5, 16.5, -4.0, -4.0)] {
                g.lines(ink, w, &[p(x + dx, y), p(x, y), p(x, y + dy)]);
            }
            g.lines(ink, w, &[p(10.0, 7.4), p(10.0, 12.6)]);
            g.lines(ink, w, &[p(7.4, 10.0), p(12.6, 10.0)]);
        }
        Glyph::Screen | Glyph::ScreenNoTaskbar => {
            g.round_frame(ink, w, x(2.8), y(3.6), 14.4 * k, 10.4 * k, 1.8 * k);
            g.lines(ink, w, &[p(7.0, 17.0), p(13.0, 17.0)]);
            g.lines(ink, w, &[p(10.0, 14.0), p(10.0, 17.0)]);
            if glyph == Glyph::ScreenNoTaskbar {
                g.lines(ink, w * 0.9, &[p(5.6, 11.2), p(14.4, 11.2)]);
            }
        }
        Glyph::LastArea => {
            g.arc(ink, w, x(3.6), y(3.6), 12.8 * k, 12.8 * k, -160.0, 300.0);
            g.lines(ink, w, &[p(3.4, 3.8), p(3.8, 7.8), p(7.8, 7.4)]);
            g.lines(ink, w, &[p(10.0, 6.8), p(10.0, 10.4), p(12.6, 11.8)]);
        }
        Glyph::Timer => {
            g.ellipse(ink, w, x(3.6), y(4.6), 12.8 * k, 12.8 * k);
            g.lines(ink, w, &[p(10.0, 7.8), p(10.0, 11.0), p(12.4, 12.6)]);
            g.lines(ink, w, &[p(8.0, 1.9), p(12.0, 1.9)]);
        }
        Glyph::SystemSound => {
            g.fill_polygon(ink, &[p(1.8, 7.0), p(5.2, 7.0), p(10.0, 2.8), p(10.0, 17.2), p(5.2, 13.0), p(1.8, 13.0)]);
            g.arc(ink, w, x(8.6), y(6.4), 6.0 * k, 7.2 * k, -60.0, 120.0);
            g.arc(ink, w, x(6.2), y(3.0), 12.0 * k, 14.0 * k, -55.0, 110.0);
        }
        Glyph::Microphone => {
            g.lines(ink, 6.0 * k, &[p(10.0, 4.8), p(10.0, 9.2)]);
            g.arc(ink, w, x(4.2), y(3.2), 11.6 * k, 11.6 * k, 10.0, 160.0);
            g.lines(ink, w, &[p(10.0, 14.8), p(10.0, 17.8)]);
            g.lines(ink, w, &[p(6.6, 17.8), p(13.4, 17.8)]);
        }
        Glyph::Pointer => {
            g.fill_polygon(ink, &[p(5.0, 2.5), p(5.0, 15.6), p(8.3, 12.6), p(10.6, 17.6), p(13.0, 16.5), p(10.7, 11.7), p(15.0, 11.4)]);
        }
        Glyph::ClickMark => {
            // a ring around the tip of the pointer, open where the pointer is
            g.arc(ink, w, x(2.4), y(1.8), 13.2 * k, 13.2 * k, 108.0, 282.0);
            g.fill_polygon(ink, &[p(9.0, 8.4), p(9.0, 17.6), p(11.3, 15.5), p(12.9, 19.0), p(14.6, 18.2), p(13.0, 14.8), p(16.0, 14.6)]);
        }
        Glyph::ClickSound => {
            // the pointer, and the sound that goes out from its tip
            g.fill_polygon(ink, &[p(3.0, 6.0), p(3.0, 17.0), p(5.8, 14.5), p(7.7, 18.7), p(9.7, 17.8), p(7.8, 13.7), p(11.4, 13.4)]);
            g.arc(ink, w, x(-4.4), y(-0.4), 14.8 * k, 14.8 * k, -50.0, 78.0);
            g.arc(ink, w, x(-8.6), y(-4.6), 23.2 * k, 23.2 * k, -38.0, 66.0);
        }
        Glyph::Countdown => {
            // the timer with room for the seconds
            g.ellipse(ink, w, x(2.8), y(3.8), 14.4 * k, 14.4 * k);
            g.lines(ink, w, &[p(8.0, 1.4), p(12.0, 1.4)]);
        }
        Glyph::FrameRate => {
            // a gauge with room for the number
            g.arc(ink, w, x(2.8), y(3.4), 14.4 * k, 14.4 * k, 130.0, 280.0);
            g.lines(ink, w, &[p(10.0, 3.4), p(10.0, 5.4)]);
        }
        Glyph::Film => {
            g.round_frame(ink, w, x(1.8), y(3.4), 16.4 * k, 13.2 * k, 2.2 * k);
            for (x, inner) in [(1.8, 5.8), (14.2, 14.2)] {
                g.lines(ink, w * 0.9, &[p(inner, 3.6), p(inner, 16.4)]);
                g.lines(ink, w * 0.9, &[p(x + 0.2, 7.8), p(x + 3.8, 7.8)]);
                g.lines(ink, w * 0.9, &[p(x + 0.2, 12.2), p(x + 3.8, 12.2)]);
            }
        }
        Glyph::Gif => {
            // a frame with room for the word
            g.round_frame(ink, w, x(1.8), y(3.4), 16.4 * k, 13.2 * k, 2.2 * k);
        }
        Glyph::Record => {
            g.ellipse(ink, w, x(3.0), y(3.0), 14.0 * k, 14.0 * k);
            g.fill_ellipse(if fill == 0 { 0xFFFF_453A } else { fill }, x(6.4), y(6.4), 7.2 * k, 7.2 * k);
        }
        Glyph::Stop => {
            g.fill_polygon(ink, &[p(5.5, 5.5), p(14.5, 5.5), p(14.5, 14.5), p(5.5, 14.5)]);
            g.polygon(ink, w, &[p(5.5, 5.5), p(14.5, 5.5), p(14.5, 14.5), p(5.5, 14.5)]);
        }
        Glyph::Pause => {
            g.lines(ink, 2.4 * k, &[p(7.0, 5.5), p(7.0, 14.5)]);
            g.lines(ink, 2.4 * k, &[p(13.0, 5.5), p(13.0, 14.5)]);
        }
        Glyph::Grip => {
            for i in 0..6 {
                g.fill_ellipse(ink, x((i % 2) as f32 * 5.0 + 6.4), y((i / 2) as f32 * 5.0 + 3.9), 2.2 * k, 2.2 * k);
            }
        }
        Glyph::Play => {
            g.fill_polygon(ink, &[p(7.0, 5.0), p(15.0, 10.0), p(7.0, 15.0)]);
            g.polygon(ink, w, &[p(7.0, 5.0), p(15.0, 10.0), p(7.0, 15.0)]);
        }
        Glyph::Image => {
            g.round_frame(ink, w, x(2.8), y(3.8), 14.4 * k, 12.4 * k, 2.2 * k);
            g.ellipse(ink, w * 0.9, x(12.0), y(6.2), 2.2 * k, 2.2 * k);
            g.lines(ink, w, &[p(3.4, 14.2), p(7.6, 9.4), p(10.8, 13.0), p(12.4, 11.4), p(16.0, 15.0)]);
        }
        Glyph::Video => {
            g.round_frame(ink, w, x(2.6), y(5.2), 10.2 * k, 9.6 * k, 2.0 * k);
            g.lines(ink, w, &[p(12.8, 9.0), p(17.2, 6.4), p(17.2, 13.6), p(12.8, 11.0)]);
        }
        Glyph::Keyboard => {
            g.round_frame(ink, w, x(2.2), y(5.0), 15.6 * k, 10.0 * k, 2.0 * k);
            for i in 0..4 {
                g.fill_ellipse(ink, x(4.6 + i as f32 * 3.0), y(7.4), 1.7 * k, 1.7 * k);
            }
            g.lines(ink, w, &[p(7.0, 12.2), p(13.0, 12.2)]);
        }
        Glyph::Sliders => {
            for (row, knob) in [(5.0, 12.5), (10.0, 6.5), (15.0, 11.0)] {
                g.lines(ink, w, &[p(3.0, row), p(knob - 2.0, row)]);
                g.lines(ink, w, &[p(knob + 2.0, row), p(17.0, row)]);
                g.ellipse(ink, w, x(knob - 2.0), y(row - 2.0), 4.0 * k, 4.0 * k);
            }
        }
        Glyph::Folder => {
            g.polygon(
                ink,
                w,
                &[
                    p(2.8, 5.0),
                    p(3.4, 4.4),
                    p(7.8, 4.4),
                    p(9.6, 6.4),
                    p(16.6, 6.4),
                    p(17.2, 7.0),
                    p(17.2, 15.0),
                    p(16.6, 15.6),
                    p(3.4, 15.6),
                    p(2.8, 15.0),
                ],
            );
        }
        Glyph::Info => {
            g.ellipse(ink, w, x(2.8), y(2.8), 14.4 * k, 14.4 * k);
            g.lines(ink, w, &[p(10.0, 9.4), p(10.0, 13.8)]);
            g.fill_ellipse(ink, x(9.0), y(5.8), 2.0 * k, 2.0 * k);
        }
        Glyph::Exit => {
            g.arc(ink, w, x(3.4), y(3.8), 13.2 * k, 13.2 * k, -55.0, 290.0);
            g.lines(ink, w, &[p(10.0, 2.8), p(10.0, 9.4)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_in_menus_have_soft_edges_and_an_empty_ground() {
        for ink in [0xFFF1_F4F8, 0xFF1B_1E24] {
            let pixels = picture(Glyph::Region, 27, ink);
            let alphas: Vec<u32> = pixels.iter().map(|p| p >> 24).collect();
            assert_eq!(alphas[0], 0);
            assert!(alphas.iter().any(|&a| a > 200));
            assert!(alphas.iter().any(|&a| a > 20 && a < 235));
            // Premultiplied: no colour is brighter than its alpha.
            assert!(pixels.iter().all(|p| (0..3).all(|i| p >> (8 * i) & 255 <= (p >> 24) + 1)));
        }
    }
}
