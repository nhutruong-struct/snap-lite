//! Text on a picture. Letters come from the system, which knows its fonts; they are laid down here, so that text looks and is
//! cut off the same everywhere.
//!
//! "Typed" text is what the user writes on the image: semibold, and the same font in every interface language.
//! A recording draws the time into the video on one thread and its bar on another, so the letters are behind a lock.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use crate::geometry::Rect;
use crate::pixels::{Premultiplied, Surface};
use crate::strings::{self, Language};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Font {
    /// Height of the letters with their accents, in pixels.
    pub px: i32,
    pub typed: bool,
    /// Japanese labels need a font that has their letters; typed text does not, see [`Engine`].
    pub japanese: bool,
}

impl Font {
    /// For labels and buttons, in the language of the interface.
    pub fn label(px: i32) -> Self {
        Self { px, typed: false, japanese: strings::language() == Language::Japanese }
    }

    pub fn typed(px: i32) -> Self {
        Self { px, typed: true, japanese: false }
    }
}

/// Of a line, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Metrics {
    pub height: i32,
    /// From the top to the line that the letters stand on.
    pub ascent: i32,
    /// The part of the height above the capitals, for accents.
    pub accents: i32,
}

impl Metrics {
    /// See [`centre`].
    pub fn centre(&self, top: i32, height: i32) -> i32 {
        (top as f32 + height as f32 / 2.0 + (self.height - self.accents) as f32 / 3.0).round() as i32 - self.ascent
    }
}

/// How much of every pixel a line of text covers.
#[derive(Default)]
pub struct Letters {
    /// Where the first pixel is, seen from the top left corner of the line. Letters may reach out on both sides.
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// `width * height` values from 0 to 255.
    pub coverage: Vec<u8>,
}

impl Letters {
    /// From a picture of a line without the empty rows and columns around its letters. `left` and `top` are where the picture is,
    /// seen from the line.
    pub fn cut_out(picture: &[u8], stride: usize, left: i32, top: i32) -> Self {
        let (mut l, mut r, mut first, mut last) = (stride, 0, usize::MAX, 0);
        for (y, row) in picture.chunks_exact(stride).enumerate() {
            if let (Some(from), Some(to)) = (row.iter().position(|&c| c != 0), row.iter().rposition(|&c| c != 0)) {
                (l, r) = (l.min(from), r.max(to + 1));
                (first, last) = (first.min(y), y + 1);
            }
        }
        if r <= l {
            return Self::default(); // only spaces
        }
        let coverage = (first..last).flat_map(|y| &picture[y * stride + l..y * stride + r]).copied().collect();
        Self { left: left + l as i32, top: top + first as i32, width: (r - l) as i32, height: (last - first) as i32, coverage }
    }
}

/// The fonts of the system. It has to find other fonts by itself for characters that its own lack.
pub trait Engine: Send + Sync {
    fn metrics(&self, font: Font) -> Metrics;
    /// Of one line.
    fn width(&self, text: &str, font: Font) -> i32;
    /// Of one line.
    fn letters(&self, text: &str, font: Font) -> Letters;
    /// The fonts will not be needed for a while.
    fn release(&self);
}

static ENGINE: OnceLock<Box<dyn Engine>> = OnceLock::new();

/// Has to be called once, before anything is measured or drawn.
pub fn install(engine: Box<dyn Engine>) {
    let _ = ENGINE.set(engine);
}

#[cfg(not(test))]
fn engine() -> &'static dyn Engine {
    ENGINE.get().expect("no fonts were installed").as_ref()
}

#[cfg(test)]
fn engine() -> &'static dyn Engine {
    ENGINE.get_or_init(|| Box::new(tests::Blocks)).as_ref()
}

type Drawn = HashMap<(String, Font), Arc<Letters>>;

/// Labels are drawn again with every repaint, but there are only a few of them.
static DRAWN: Mutex<Option<Drawn>> = Mutex::new(None);
const MAX_DRAWN: usize = 200;

fn letters(text: &str, font: Font) -> Arc<Letters> {
    let mut drawn = DRAWN.lock().unwrap_or_else(|e| e.into_inner());
    let drawn = drawn.get_or_insert_default();
    let key = (text.to_owned(), font);
    if let Some(found) = drawn.get(&key) {
        return found.clone();
    }
    if drawn.len() == MAX_DRAWN {
        drawn.clear();
    }
    let new = Arc::new(engine().letters(text, font));
    drawn.insert(key, new.clone());
    new
}

/// Gives back all memory for text.
pub fn release() {
    *DRAWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    engine().release();
}

pub fn line_height(font: Font) -> i32 {
    engine().metrics(font).height
}

/// The top of a line that looks centred in a height. Centring its box puts the letters too low, because the box has room for
/// accents over the capitals but hardly any under the letters. What the eye takes for their middle is a third of their size
/// above the line they stand on: between the middle of capitals and that of words with a g or a y.
pub fn centre(top: i32, height: i32, font: Font) -> i32 {
    engine().metrics(font).centre(top, height)
}

pub fn width(text: &str, font: Font) -> i32 {
    if text.is_empty() { 0 } else { engine().width(text, font) }
}

/// Size of text that may contain line breaks.
pub fn measure(text: &str, font: Font) -> (i32, i32) {
    let (mut widest, mut lines) = (0, 0);
    for line in text.split('\n') {
        widest = widest.max(width(line, font));
        lines += 1;
    }
    (widest, lines * line_height(font))
}

/// A text in lines of at most that width, if its words allow it.
pub fn wrap(text: &str, room: i32, font: Font) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        // Japanese has no spaces, so it may break after every letter.
        for word in paragraph.split_inclusive(|c: char| c == ' ' || c as u32 >= 0x3000) {
            if !line.is_empty() && width((line.clone() + word).trim_end(), font) > room {
                lines.push(line.trim_end().to_owned());
                line.clear();
            }
            line.push_str(word);
        }
        lines.push(line.trim_end().to_owned());
    }
    lines
}

/// Draws text that may contain line breaks, with its top left corner at a point.
pub fn draw(s: &mut Surface, text: &str, x: i32, y: i32, font: Font, argb: u32) {
    if s.area().is_empty() || text.is_empty() {
        return;
    }
    let (height, color) = (line_height(font), Premultiplied::new(argb | 0xFF00_0000));
    for (line, top) in text.split('\n').zip((y..).step_by(height.max(1) as usize)) {
        // Accents and tails may reach a little out of the line.
        if line.is_empty() || top - height > s.area().b || top + 2 * height < s.area().t {
            continue;
        }
        let l = letters(line, font);
        let all = Rect::from_size(x + l.left, top + l.top, l.width, l.height);
        let seen = all.intersect(s.area());
        for y in seen.t..seen.b {
            let start = ((y - all.t) * l.width + seen.l - all.l) as usize;
            s.blend_row(seen.l, y, color, &l.coverage[start..start + seen.width() as usize]);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::geometry::Point;
    use crate::pixels::Bitmap;

    /// Letters for tests, the same on every system: a block for each character, its pattern different for each.
    pub struct Blocks;

    fn advance(c: char, font: Font) -> i32 {
        // About the widths of a real font, so that bars come out as wide as they really are.
        let share = match c {
            'i' | 'l' | 'j' | '.' | ',' | ':' | ' ' | '|' => 0.27,
            'm' | 'w' | 'M' | 'W' => 0.85,
            c if c as u32 >= 0x2E80 => 1.0,
            _ => 0.53,
        };
        (share * font.px as f32).round() as i32
    }

    impl Engine for Blocks {
        fn metrics(&self, font: Font) -> Metrics {
            let part = |share: f32| (share * font.px as f32).round() as i32;
            Metrics { height: part(1.33), ascent: part(1.08), accents: part(0.33) }
        }

        fn width(&self, text: &str, font: Font) -> i32 {
            text.chars().map(|c| advance(c, font)).sum()
        }

        fn letters(&self, text: &str, font: Font) -> Letters {
            let m = self.metrics(font);
            let (width, top) = (self.width(text, font), m.ascent - (font.px as f32 * 0.7) as i32);
            let height = m.ascent - top;
            let mut coverage = vec![0; (width * height) as usize];
            let mut x0 = 0;
            for c in text.chars() {
                let w = advance(c, font);
                for y in 0..if c == ' ' { 0 } else { height } {
                    for x in 0..w - 1 {
                        let part = (c as i32 + x * 3 / w + y * 5 / height * 3) % 4;
                        coverage[(y * width + x0 + x) as usize] = [255, 200, 90, 255][part as usize];
                    }
                }
                x0 += w;
            }
            Letters { left: 0, top, width, height, coverage }
        }

        fn release(&self) {}
    }

    #[test]
    fn long_texts_are_broken_into_lines_that_fit() {
        let font = Font::label(14);
        let text = "A rather long sentence that does not fit into one line.\n\n長い文章も同じように折り返されなければなりません。";
        let lines = wrap(text, 120, font);
        assert!(lines.len() > 6 && lines.iter().any(String::is_empty));
        assert!(lines.iter().all(|l| width(l, font) <= 120), "{lines:?}");
        let letters = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        assert_eq!(letters(&lines.concat()), letters(text));
    }

    #[test]
    fn text_in_pieces_is_the_text_in_one() {
        let text = "Two lines\nof text";
        let font = Font::typed(20);
        let draw_at = |s: &mut Surface| draw(s, text, 5, 3, font, 0xFF20_4060);
        let mut whole = Bitmap::new(140, 70);
        whole.surface().fill(Rect::new(0, 0, 140, 70), 0x00E0_E0E0);
        let mut pieces = Bitmap::new(140, 70);
        pieces.surface().fill(Rect::new(0, 0, 140, 70), 0x00E0_E0E0);
        draw_at(&mut whole.surface());
        for y in (0..70).step_by(9) {
            for x in (0..140).step_by(31) {
                draw_at(&mut pieces.surface().clip(Rect::from_size(x, y, 31, 9)));
            }
        }
        assert!(whole[..] == pieces[..]);
        assert_eq!(measure(text, font), (width("Two lines", font), 2 * line_height(font)));
        assert_eq!(whole.at(Point::new(5 + width("of text", font) + 3, 3 + line_height(font) + 10)), 0x00E0_E0E0);
    }
}
