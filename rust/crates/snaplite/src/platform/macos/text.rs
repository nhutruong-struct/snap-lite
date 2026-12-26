//! Letters by CoreText. It finds other fonts by itself for characters that the font of the system lacks.

use objc2::rc::Retained;
use objc2_app_kit::{NSFont, NSFontWeightRegular, NSFontWeightSemibold};
use objc2_core_foundation::{CFAttributedString, CFDictionary, CFRetained, CFString, CFType};
use objc2_core_graphics::{CGBitmapContextCreate, CGContext, CGImageAlphaInfo};
use objc2_core_text::{CTFont, CTLine, kCTFontAttributeName, kCTLanguageAttributeName};
use snaplite_core::text::{Engine, Font, Letters, Metrics};

pub struct CoreText;

/// The font of the system in the size and weight that is asked for.
fn font_of(font: Font) -> Retained<NSFont> {
    // SAFETY: these are only numbers.
    let weight = unsafe { if font.typed { NSFontWeightSemibold } else { NSFontWeightRegular } };
    NSFont::systemFontOfSize_weight(font.px as f64, weight)
}

/// To CoreText both are the same.
fn as_core_text(font: &NSFont) -> &CTFont {
    // SAFETY: Apple promises that the one can be used as the other.
    unsafe { &*std::ptr::from_ref(font).cast() }
}

fn line_of(text: &str, font: Font) -> CFRetained<CTLine> {
    let system = font_of(font);
    let (text, language) = (CFString::from_str(text), CFString::from_static_str(if font.japanese { "ja" } else { "vi" }));
    // SAFETY: the values are what CoreText wants under these names.
    unsafe {
        // The same characters look different in Japanese and Chinese.
        let about = CFDictionary::<CFString, CFType>::from_slices(
            &[kCTFontAttributeName, kCTLanguageAttributeName],
            &[as_core_text(&system).as_ref(), language.as_ref()],
        );
        let text = CFAttributedString::new(None, Some(&text), Some(about.as_opaque())).expect("there is memory for a line");
        CTLine::with_attributed_string(&text)
    }
}

fn width_of(line: &CTLine) -> i32 {
    let none = std::ptr::null_mut();
    // SAFETY: what is not wanted may be left out.
    unsafe { line.typographic_bounds(none, none, none) }.ceil() as i32
}

impl Engine for CoreText {
    fn metrics(&self, font: Font) -> Metrics {
        let system = font_of(font);
        // SAFETY: only reads from the font.
        let (ascent, descent) = unsafe { (as_core_text(&system).ascent(), as_core_text(&system).descent()) };
        let (ascent, descent) = (ascent.round() as i32, descent.round() as i32);
        let height = ascent + descent;
        Metrics { height, ascent, accents: (height - font.px).max(0) }
    }

    fn width(&self, text: &str, font: Font) -> i32 {
        width_of(&line_of(text, font))
    }

    fn letters(&self, text: &str, font: Font) -> Letters {
        let (line, m) = (line_of(text, font), self.metrics(font));
        let (beside, above) = (font.px / 2 + 2, font.px / 4 + 1); // letters may reach out of their line
        let (width, height) = ((width_of(&line) + 2 * beside) as usize, (m.height + 2 * above) as usize);
        let mut picture = vec![0u8; width * height];
        // SAFETY: the picture is as large as it says, and only read once the context is gone.
        unsafe {
            // Only how much is covered: without a colour, macOS does not make the letters bolder either.
            let only_alpha = CGImageAlphaInfo::Only.0;
            let context = CGBitmapContextCreate(picture.as_mut_ptr().cast(), width, height, 8, width, None, only_alpha);
            if let Some(context) = context {
                // Counted from the bottom.
                CGContext::set_text_position(Some(&context), beside as f64, height as f64 - (above + m.ascent) as f64);
                line.draw(&context);
            }
        }
        Letters::cut_out(&picture, width, -beside, -above)
    }

    /// The system keeps its fonts for all apps.
    fn release(&self) {}
}

#[cfg(test)]
pub fn install_for_tests() {
    snaplite_core::text::install(Box::new(CoreText));
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaplite_core::pixels::Bitmap;
    use snaplite_core::text;

    #[test]
    fn letters_of_all_languages_are_drawn_and_never_cut_off() {
        for px in [9, 13, 26, 60] {
            for line in ["Chụp ảnh màn hình ẤẾỖ", "Take a picture (gjpqy)", "画面を撮る", "f|j|Wf"] {
                let font = Font::typed(px);
                let l = CoreText.letters(line, font);
                assert_eq!(l.coverage.len() as i32, l.width * l.height);
                assert!(l.coverage.iter().filter(|&&c| c > 200).count() > px as usize, "{line} at {px}");
                // Inside the picture they were drawn in, or something of them would be missing.
                let all = CoreText.width(line, font);
                assert!(l.left > -(px / 2 + 2) && l.left + l.width < all + px / 2 + 2, "{line} at {px}");
                assert!(l.top > -(px / 4 + 1) && l.top + l.height < CoreText.metrics(font).height + px / 4 + 1, "{line} at {px}");
            }
        }
    }

    #[test]
    fn a_label_looks_centred() {
        install_for_tests();
        let rows_with_ink = |b: &Bitmap| {
            let ink: Vec<i32> = (0..b.height()).filter(|&y| b.row(0, y, b.width()).iter().any(|p| p & 255 > 100)).collect();
            (ink[0], ink[ink.len() - 1] + 1)
        };
        for px in [12, 16, 20, 26, 39] {
            for font in [Font::typed(px), Font { px, typed: false, japanese: false }] {
                let off_centre = |word: &str| {
                    let mut b = Bitmap::new(400, 100);
                    text::draw(&mut b.surface(), word, 5, text::centre(0, 100, font), font, 0xFFFF_FFFF);
                    let (top, bottom) = rows_with_ink(&b);
                    (100 - bottom) - top
                };
                let (capitals, tails) = (off_centre("HEH"), off_centre("gyp"));
                // One a little too high and one a little too low, neither by more than a sixth of the size.
                assert!(capitals >= -2 && tails <= 2 && capitals - tails <= px * 3 / 4, "{px}: {capitals} {tails}");
            }
        }
    }

    #[test]
    fn spaces_have_a_width_but_no_letters() {
        assert!(CoreText.width("   ", Font::typed(20)) > 5);
        assert_eq!(CoreText.letters("   ", Font::typed(20)).width, 0);
    }

    #[test]
    fn japanese_labels_do_not_look_chinese() {
        let label = |japanese| CoreText.letters("直角", Font { px: 40, typed: false, japanese });
        assert!(label(true).width > 60);
        assert!(label(true).coverage != label(false).coverage);
    }
}
