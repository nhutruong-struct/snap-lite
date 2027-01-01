//! A message of SnapLite's own in a corner of the monitor, for where the system shows none of its messages.

use crate::bar;
use crate::geometry::{Rect, scaled};
use crate::overlay::Monitor;
use crate::pixels::Surface;
use crate::text::{self, Font};

/// How long it stays.
pub const TIME_MS: u32 = 4000;
/// Of its corners, in pixels at 100 %.
pub const RADIUS: f32 = 12.0;

const WIDTH: f32 = 340.0;
const PAD: f32 = 16.0;

fn fonts(scale: f32) -> (Font, Font) {
    (Font::label(scaled(14.0, scale)), Font::label(scaled(12.0, scale)))
}

/// At the top right, beside menu bar and taskbar.
pub fn place(monitor: &Monitor) -> Rect {
    let (scale, work) = (monitor.scale, monitor.part(false));
    let (title, line) = fonts(scale);
    let height = 2 * scaled(PAD - 3.0, scale) + text::line_height(title) + scaled(3.0, scale) + 2 * text::line_height(line);
    let (gap, width) = (scaled(12.0, scale), scaled(WIDTH, scale).min(work.width()));
    Rect::from_size((work.r - gap - width).max(work.l), work.t + gap, width, height)
}

/// What fits into a width: the end of a path says more than its beginning.
fn end_of(text: &str, font: Font, width: i32) -> String {
    if text::width(text, font) <= width {
        return text.into();
    }
    let ends = text.char_indices().skip(1).map(|(i, _)| format!("…{}", &text[i..]));
    ends.into_iter().find(|end| text::width(end, font) <= width).unwrap_or_default()
}

/// `text` has up to two lines. The surface begins at the corner of the message.
pub fn paint(s: &mut Surface, size: Rect, title: &str, text: &str, scale: f32) {
    s.fill(size, bar::FILL);
    let (title_font, font) = fonts(scale);
    let (x, mut y) = (size.l + scaled(PAD, scale), size.t + scaled(PAD - 3.0, scale));
    let width = size.width() - 2 * scaled(PAD, scale);
    text::draw(s, &end_of(title, title_font, width), x, y, title_font, bar::INK);
    y += text::line_height(title_font) + scaled(3.0, scale);
    for line in text.lines().take(2) {
        text::draw(s, &end_of(line, font, width), x, y, font, bar::INK_DIM);
        y += text::line_height(font);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::Bitmap;

    #[test]
    fn it_is_at_the_top_right_below_the_menu_bar() {
        let bounds = Rect::new(1000, 0, 3000, 1400);
        let monitor = Monitor { bounds, work: Rect { t: 50, ..bounds }, scale: 2.0 };
        let r = place(&monitor);
        assert_eq!((r.r, r.t, r.width()), (3000 - 24, 50 + 24, 680));
        assert!(monitor.work.contains_rect(r));
    }

    #[test]
    fn of_a_long_path_the_end_is_shown_and_nothing_leaves_it() {
        let (_, font) = fonts(1.0);
        let path = "/Users/somebody/Pictures/A folder with a long name/SnapLite/SnapLite_2027-01-01_13-39-42.png";
        let end = end_of(path, font, 308);
        assert!(end.starts_with('…') && end.ends_with("13-39-42.png") && text::width(&end, font) <= 308);
        assert_eq!(end_of("short", font, 308), "short");

        let monitor = Monitor { bounds: Rect::new(0, 0, 800, 600), work: Rect::new(0, 0, 800, 600), scale: 1.0 };
        let size = place(&monitor).offset(-place(&monitor).l, -place(&monitor).t);
        let mut image = Bitmap::new(size.width(), size.height());
        paint(&mut image.surface(), size, "Image saved and copied", &format!("{path}\nClick to open the folder."), 1.0);
        let is_empty = |r: Rect| (r.t..r.b).all(|y| (r.l..r.r).all(|x| image.at(crate::geometry::Point::new(x, y)) == image[0]));
        assert!(!is_empty(size));
        assert!(is_empty(Rect { l: size.r - 12, ..size }) && is_empty(Rect { t: size.b - 8, ..size }));
    }
}
