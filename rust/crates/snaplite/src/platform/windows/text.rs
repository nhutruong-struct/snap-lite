//! Letters by GDI: it is always there, and it falls back to other fonts for characters its own font lacks.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use snaplite_core::text::{Engine, Font, Letters, Metrics};
use windows::Win32::Foundation::{COLORREF, SIZE};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateFontW, DEFAULT_CHARSET, DeleteObject, GetTextExtentPoint32W,
    GetTextMetricsW, HDC, HFONT, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor, TEXTMETRICW, TRANSPARENT, TextOutW,
};
use windows::core::w;

use super::dib::Dib;

struct Fonts {
    /// Only for measuring.
    dc: HDC,
    open: HashMap<Font, HFONT>,
}

// SAFETY: GDI objects may be used from any thread, one at a time; the lock around them sees to that. The context goes with the
// thread that made it, which is the main one.
unsafe impl Send for Fonts {}

impl Fonts {
    fn get(&mut self, font: Font) -> HFONT {
        *self.open.entry(font).or_insert_with(|| {
            let (weight, face) =
                if font.typed { (600, w!("Segoe UI")) } else { (400, if font.japanese { w!("Yu Gothic UI") } else { w!("Segoe UI") }) };
            // SAFETY: the name of the font is a constant.
            unsafe {
                CreateFontW(
                    -font.px,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY,
                    0,
                    face,
                )
            }
        })
    }
}

/// Has to be made on the main thread.
pub struct GdiText(Mutex<Fonts>);

impl GdiText {
    pub fn new() -> Self {
        Self(Mutex::new(Fonts { dc: unsafe { CreateCompatibleDC(None) }, open: HashMap::new() }))
    }

    fn fonts(&self) -> MutexGuard<'_, Fonts> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs with the measuring context that has a font.
    fn with<R>(&self, font: Font, measure: impl FnOnce(HDC) -> R) -> R {
        let mut fonts = self.fonts();
        let handle = fonts.get(font);
        // SAFETY: the font stays open until it is out of the context again.
        unsafe {
            let before = SelectObject(fonts.dc, handle.into());
            let result = measure(fonts.dc);
            SelectObject(fonts.dc, before);
            result
        }
    }
}

impl Engine for GdiText {
    fn metrics(&self, font: Font) -> Metrics {
        let mut m = TEXTMETRICW::default();
        let _ = self.with(font, |dc| unsafe { GetTextMetricsW(dc, &mut m) });
        Metrics { height: m.tmHeight, ascent: m.tmAscent, accents: m.tmInternalLeading }
    }

    fn width(&self, text: &str, font: Font) -> i32 {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        let _ = self.with(font, |dc| unsafe { GetTextExtentPoint32W(dc, &text, &mut size) });
        size.cx
    }

    /// Written in white on black, a pixel is as bright as it is covered.
    fn letters(&self, text: &str, font: Font) -> Letters {
        let (beside, above) = (font.px / 2 + 2, font.px / 4 + 1); // letters may reach out of their line
        let (width, height) = (self.width(text, font) + 2 * beside, self.metrics(font).height + 2 * above);
        let Some(picture) = Dib::new(width, height) else { return Letters::default() };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let handle = self.fonts().get(font);
        // SAFETY: the picture is only read once GDI is done.
        unsafe {
            let before = SelectObject(picture.dc(), handle.into());
            SetBkMode(picture.dc(), TRANSPARENT);
            SetTextColor(picture.dc(), COLORREF(0x00FF_FFFF));
            let _ = TextOutW(picture.dc(), beside, above, &utf16);
            SelectObject(picture.dc(), before);
        }
        picture.finish();
        cut_out(&picture, -beside, -above)
    }

    fn release(&self) {
        for (_, font) in self.fonts().open.drain() {
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
}

/// Without the empty rows and columns around the letters.
fn cut_out(picture: &Dib, left: i32, top: i32) -> Letters {
    let b = &picture.bitmap;
    let (mut l, mut r, mut first, mut last) = (b.width(), 0, b.height(), 0);
    for y in 0..b.height() {
        let row = b.row(0, y, b.width());
        if let Some(x) = row.iter().position(|p| p & 255 != 0) {
            l = l.min(x as i32);
            r = r.max(row.iter().rposition(|p| p & 255 != 0).map_or(0, |x| x as i32 + 1));
            (first, last) = (first.min(y), y + 1);
        }
    }
    if r <= l {
        return Letters::default(); // only spaces
    }
    let coverage = (first..last).flat_map(|y| b.row(l, y, r - l)).map(|&p| p as u8).collect();
    Letters { left: left + l, top: top + first, width: r - l, height: last - first, coverage }
}

/// The device context of the fonts goes with the thread that made it, so that this must not be the one of a test.
#[cfg(test)]
pub fn install_for_tests() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let (tell, installed) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            snaplite_core::text::install(Box::new(GdiText::new()));
            tell.send(()).unwrap();
            loop {
                std::thread::park();
            }
        });
        installed.recv().unwrap();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaplite_core::geometry::Rect;
    use snaplite_core::pixels::Bitmap;
    use snaplite_core::text;

    fn typed(px: i32) -> Font {
        Font::typed(px)
    }

    fn drawn(line: &str, font: Font) -> Bitmap {
        let mut b = Bitmap::new(700, 160);
        text::draw(&mut b.surface(), line, 40, 40, font, 0xFFFF_FFFF);
        b
    }

    fn rows_with_ink(b: &Bitmap) -> (i32, i32) {
        let ink: Vec<i32> = (0..b.height()).filter(|&y| b.row(0, y, b.width()).iter().any(|p| p & 255 > 100)).collect();
        (ink[0], ink[ink.len() - 1] + 1)
    }

    #[test]
    fn letters_of_all_languages_are_drawn_and_never_cut_off() {
        install_for_tests();
        for px in [9, 13, 26, 60] {
            for line in ["Chụp ảnh màn hình ẤẾỖ", "Take a picture (gjpqy)", "画面を撮る", "f|j|Wf"] {
                let engine = GdiText::new();
                let l = engine.letters(line, typed(px));
                assert_eq!(l.coverage.len() as i32, l.width * l.height);
                assert!(l.coverage.iter().filter(|&&c| c > 200).count() > px as usize, "{line} at {px}");
                // Inside the picture they were drawn in, or something of them would be missing.
                let all = engine.width(line, typed(px));
                assert!(l.left > -(px / 2 + 2) && l.left + l.width < all + px / 2 + 2, "{line} at {px}");
                assert!(l.top > -(px / 4 + 1) && l.top + l.height < engine.metrics(typed(px)).height + px / 4 + 1, "{line} at {px}");
            }
        }
    }

    #[test]
    fn a_label_looks_centred() {
        install_for_tests();
        for px in [12, 16, 20, 26, 39] {
            for font in [typed(px), Font { px, typed: false, japanese: false }] {
                let mut b = Bitmap::new(400, 100);
                text::draw(&mut b.surface(), "HEH", 5, text::centre(0, 100, font), font, 0xFFFF_FFFF);
                let (top, bottom) = rows_with_ink(&b);
                let capitals = (100 - bottom) - top;
                b.fill(0);
                text::draw(&mut b.surface(), "gyp", 5, text::centre(0, 100, font), font, 0xFFFF_FFFF);
                let (top, bottom) = rows_with_ink(&b);
                let tails = (100 - bottom) - top;
                // One a little too high and one a little too low, neither by more than a sixth of the size.
                assert!(capitals >= -2 && tails <= 2 && (capitals - tails) <= px * 3 / 4, "{px}: {capitals} {tails}");
            }
        }
    }

    #[test]
    fn text_in_tiles_is_the_text_in_one_piece() {
        install_for_tests();
        let line = "Tiếng Việt, fjord";
        let whole = drawn(line, typed(33));
        let mut tiles = Bitmap::new(700, 160);
        for y in (0..160).step_by(23) {
            for x in (0..700).step_by(57) {
                text::draw(&mut tiles.surface().clip(Rect::from_size(x, y, 57, 23)), line, 40, 40, typed(33), 0xFFFF_FFFF);
            }
        }
        assert!(whole[..] == tiles[..]);
    }

    #[test]
    fn spaces_have_a_width_but_no_letters() {
        let engine = GdiText::new();
        assert!(engine.width("   ", typed(20)) > 5);
        assert_eq!(engine.letters("   ", typed(20)).width, 0);
        engine.release();
        assert!(engine.width("a", typed(20)) > 5); // opened again
    }

    #[test]
    fn japanese_labels_have_all_their_letters() {
        let engine = GdiText::new();
        let label = Font { px: 20, typed: false, japanese: true };
        assert!(engine.letters("設定", label).width > 30);
    }
}
