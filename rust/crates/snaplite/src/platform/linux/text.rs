//! Letters by Pango and Cairo, which the desktop has for its own windows: they know its fonts and find another one for characters
//! that a font lacks.

use std::ffi::{CStr, c_char, c_double, c_int, c_uchar, c_void};
use std::ptr::null_mut;
use std::sync::{Mutex, MutexGuard, PoisonError};

use snaplite_core::text::{Engine, Font, Letters, Metrics};

use super::library::library;

type Object = *mut c_void;

/// Pango counts in parts of a pixel.
const SCALE: i32 = 1024;
const A8: c_int = 2; // CAIRO_FORMAT_A8
const NORMAL: c_int = 400;
const SEMIBOLD: c_int = 600;

/// The first that is there is taken, letter by letter. All of them are drawn for screens and about as wide as each other.
const FAMILIES: &CStr = c"Inter,Noto Sans,Ubuntu Sans,Ubuntu,Cantarell,Adwaita Sans,Open Sans,Roboto,Liberation Sans,Sans";
const JAPANESE_FAMILIES: &CStr = c"Noto Sans CJK JP,Noto Sans JP,IPAPGothic,VL PGothic,TakaoPGothic,Sans";

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PangoRect {
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
}

library!(Pango, [c"libpango-1.0.so.0"], {
    fn pango_font_map_create_context(Object) -> Object;
    fn pango_context_set_language(Object, *const c_void);
    fn pango_context_get_metrics(Object, *const c_void, *const c_void) -> Object;
    fn pango_font_metrics_get_ascent(Object) -> c_int;
    fn pango_font_metrics_get_descent(Object) -> c_int;
    fn pango_font_metrics_unref(Object);
    fn pango_language_from_string(*const c_char) -> *const c_void;
    fn pango_font_description_new() -> Object;
    fn pango_font_description_set_family_static(Object, *const c_char);
    fn pango_font_description_set_weight(Object, c_int);
    fn pango_font_description_set_absolute_size(Object, c_double);
    fn pango_font_description_free(Object);
    fn pango_layout_new(Object) -> Object;
    fn pango_layout_set_text(Object, *const c_char, c_int);
    fn pango_layout_set_font_description(Object, *const c_void);
    fn pango_layout_set_single_paragraph_mode(Object, c_int);
    fn pango_layout_get_pixel_extents(Object, *mut PangoRect, *mut PangoRect);
    fn pango_layout_get_baseline(Object) -> c_int;
});
library!(PangoCairo, [c"libpangocairo-1.0.so.0"], {
    fn pango_cairo_font_map_new() -> Object;
    fn pango_cairo_show_layout(Object, Object);
});
library!(Cairo, [c"libcairo.so.2"], {
    fn cairo_image_surface_create_for_data(*mut c_uchar, c_int, c_int, c_int, c_int) -> Object;
    fn cairo_create(Object) -> Object;
    fn cairo_move_to(Object, c_double, c_double);
    fn cairo_destroy(Object);
    fn cairo_surface_flush(Object);
    fn cairo_surface_destroy(Object);
});
library!(Objects, [c"libgobject-2.0.so.0"], {
    fn g_object_unref(Object);
});

struct Libraries {
    pango: &'static Pango,
    pango_cairo: &'static PangoCairo,
    cairo: &'static Cairo,
    objects: &'static Objects,
}

/// What Pango keeps open; made again when it is needed after [`Engine::release`].
struct Fonts {
    map: Object,
    context: Object,
}

// SAFETY: these objects belong to no thread. Only one uses them at a time, which the lock around them sees to.
unsafe impl Send for Fonts {}

pub struct PangoText {
    libraries: Libraries,
    fonts: Mutex<Option<Fonts>>,
}

impl PangoText {
    /// `None` where these libraries are not installed.
    pub fn new() -> Option<Self> {
        let libraries = Libraries { pango: Pango::get()?, pango_cairo: PangoCairo::get()?, cairo: Cairo::get()?, objects: Objects::get()? };
        Some(Self { libraries, fonts: Mutex::new(None) })
    }

    fn fonts(&self) -> MutexGuard<'_, Option<Fonts>> {
        self.fonts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs with a context for the language of the font, and the description of the font.
    fn with<R>(&self, font: Font, use_them: impl FnOnce(Object, Object) -> R) -> R {
        let mut fonts = self.fonts();
        let pango = self.libraries.pango;
        // SAFETY: the objects live until they are given back below, or in `release`, which waits for the lock.
        unsafe {
            let fonts = fonts.get_or_insert_with(|| {
                let map = (self.libraries.pango_cairo.pango_cairo_font_map_new)();
                Fonts { map, context: (pango.pango_font_map_create_context)(map) }
            });
            // The same characters look different in Japanese and Chinese.
            let language = (pango.pango_language_from_string)(if font.japanese { c"ja" } else { c"vi" }.as_ptr());
            (pango.pango_context_set_language)(fonts.context, language);
            let about = (pango.pango_font_description_new)();
            let families = if font.japanese { JAPANESE_FAMILIES } else { FAMILIES };
            (pango.pango_font_description_set_family_static)(about, families.as_ptr());
            (pango.pango_font_description_set_weight)(about, if font.typed { SEMIBOLD } else { NORMAL });
            (pango.pango_font_description_set_absolute_size)(about, (font.px * SCALE) as f64);
            let result = use_them(fonts.context, about);
            (pango.pango_font_description_free)(about);
            result
        }
    }

    /// The same with a line of text. `use_it` gets its layout and its width.
    fn with_line<R>(&self, text: &str, font: Font, use_it: impl FnOnce(Object, i32) -> R) -> R {
        let pango = self.libraries.pango;
        self.with(font, |context, about| {
            // SAFETY: the text is read while it is set, and the layout is given back after its use.
            unsafe {
                let layout = (pango.pango_layout_new)(context);
                (pango.pango_layout_set_single_paragraph_mode)(layout, 1);
                (pango.pango_layout_set_font_description)(layout, about);
                (pango.pango_layout_set_text)(layout, text.as_ptr().cast(), text.len() as c_int);
                let mut logical = PangoRect::default();
                (pango.pango_layout_get_pixel_extents)(layout, null_mut(), &mut logical);
                let result = use_it(layout, logical.width);
                (self.libraries.objects.g_object_unref)(layout);
                result
            }
        })
    }
}

impl Engine for PangoText {
    fn metrics(&self, font: Font) -> Metrics {
        let pango = self.libraries.pango;
        // SAFETY: what the function returns is given back.
        let (ascent, descent) = self.with(font, |context, about| unsafe {
            let m = (pango.pango_context_get_metrics)(context, about, null_mut());
            let both = ((pango.pango_font_metrics_get_ascent)(m), (pango.pango_font_metrics_get_descent)(m));
            (pango.pango_font_metrics_unref)(m);
            both
        });
        let pixels = |length: c_int| (length + SCALE / 2) / SCALE;
        let (ascent, height) = (pixels(ascent), pixels(ascent) + pixels(descent));
        Metrics { height, ascent, accents: (height - font.px).max(0) }
    }

    fn width(&self, text: &str, font: Font) -> i32 {
        self.with_line(text, font, |_, width| width)
    }

    fn letters(&self, text: &str, font: Font) -> Letters {
        let m = self.metrics(font);
        let (beside, above) = (font.px / 2 + 2, font.px / 4 + 1); // letters may reach out of their line
        let (pango, cairo, pango_cairo) = (self.libraries.pango, self.libraries.cairo, self.libraries.pango_cairo);
        self.with_line(text, font, |layout, width| {
            let (width, height) = ((width + 2 * beside + 3) & !3, m.height + 2 * above);
            // Rows of whole fours, as Cairo wants them.
            let mut picture = vec![0u32; (width / 4 * height) as usize];
            // SAFETY: the picture is as large as Cairo is told, and only read once that is done.
            unsafe {
                let surface = (cairo.cairo_image_surface_create_for_data)(picture.as_mut_ptr().cast(), A8, width, height, width);
                let context = (cairo.cairo_create)(surface);
                // Fonts that stand in for others may be taller, but all stand on the same line.
                let top = (above + m.ascent) as f64 - (pango.pango_layout_get_baseline)(layout) as f64 / SCALE as f64;
                (cairo.cairo_move_to)(context, beside as f64, top.round());
                (pango_cairo.pango_cairo_show_layout)(context, layout);
                (cairo.cairo_destroy)(context);
                (cairo.cairo_surface_flush)(surface);
                (cairo.cairo_surface_destroy)(surface);
            }
            let bytes: Vec<u8> = picture.into_iter().flat_map(u32::to_ne_bytes).collect();
            cut_out(&bytes, width as usize, -beside, -above)
        })
    }

    fn release(&self) {
        if let Some(fonts) = self.fonts().take() {
            // SAFETY: nobody uses them any more.
            unsafe {
                (self.libraries.objects.g_object_unref)(fonts.context);
                (self.libraries.objects.g_object_unref)(fonts.map);
            }
        }
    }
}

/// Without the empty rows and columns around the letters.
fn cut_out(picture: &[u8], stride: usize, left: i32, top: i32) -> Letters {
    let (mut l, mut r, mut first, mut last) = (stride, 0, usize::MAX, 0);
    for (y, row) in picture.chunks_exact(stride).enumerate() {
        if let (Some(from), Some(to)) = (row.iter().position(|&c| c != 0), row.iter().rposition(|&c| c != 0)) {
            (l, r) = (l.min(from), r.max(to + 1));
            (first, last) = (first.min(y), y + 1);
        }
    }
    if r <= l {
        return Letters::default(); // only spaces
    }
    let coverage = (first..last).flat_map(|y| &picture[y * stride + l..y * stride + r]).copied().collect();
    Letters { left: left + l as i32, top: top + first as i32, width: (r - l) as i32, height: (last - first) as i32, coverage }
}

#[cfg(test)]
pub fn install_for_tests() {
    snaplite_core::text::install(Box::new(PangoText::new().expect("the tests need Pango")));
}

#[cfg(test)]
mod tests {
    use super::*;
    use snaplite_core::pixels::Bitmap;
    use snaplite_core::text;

    fn engine() -> PangoText {
        PangoText::new().expect("the tests need Pango")
    }

    #[test]
    fn letters_of_all_languages_are_drawn_and_never_cut_off() {
        let engine = engine();
        for px in [9, 13, 26, 60] {
            for line in ["Chụp ảnh màn hình ẤẾỖ", "Take a picture (gjpqy)", "f|j|Wf"] {
                let font = Font::typed(px);
                let l = engine.letters(line, font);
                assert_eq!(l.coverage.len() as i32, l.width * l.height);
                assert!(l.coverage.iter().filter(|&&c| c > 200).count() > px as usize, "{line} at {px}");
                // Inside the picture they were drawn in, or something of them would be missing.
                let all = engine.width(line, font);
                assert!(l.left > -(px / 2 + 2) && l.left + l.width < all + px / 2 + 2, "{line} at {px}");
                assert!(l.top > -(px / 4 + 1) && l.top + l.height < engine.metrics(font).height + px / 4 + 1, "{line} at {px}");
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
        let engine = engine();
        assert!(engine.width("   ", Font::typed(20)) > 5);
        assert_eq!(engine.letters("   ", Font::typed(20)).width, 0);
        engine.release();
        assert!(engine.width("a", Font::typed(20)) > 5); // opened again
    }
}
