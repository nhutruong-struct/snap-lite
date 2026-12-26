//! Letters that are about as wide as those of the system: enough to know where the buttons are that SnapLite puts beside texts.

use std::sync::Mutex;

use snaplite_core::text::{self, Engine, Font, Letters, Metrics};

/// How wide a letter is, in parts of the size of the font.
static WIDTH: Mutex<f32> = Mutex::new(0.52);

struct About;

/// Makes the letters wider or narrower, until something with texts in it is as wide as on the screen.
pub fn fit(is_too_wide: impl Fn() -> bool) {
    let (mut narrow, mut wide) = (0.3, 0.9);
    for _ in 0..12 {
        let middle = (narrow + wide) / 2.0;
        *WIDTH.lock().unwrap_or_else(|e| e.into_inner()) = middle;
        *if is_too_wide() { &mut wide } else { &mut narrow } = middle;
    }
}

impl Engine for About {
    fn metrics(&self, font: Font) -> Metrics {
        let part = |share: f32| (share * font.px as f32).round() as i32;
        Metrics { height: part(1.3), ascent: part(1.0), accents: part(0.3) }
    }

    fn width(&self, text: &str, font: Font) -> i32 {
        (text.chars().count() as f32 * *WIDTH.lock().unwrap_or_else(|e| e.into_inner()) * font.px as f32) as i32
    }

    fn letters(&self, _: &str, _: Font) -> Letters {
        Letters { left: 0, top: 0, width: 0, height: 0, coverage: Vec::new() }
    }

    fn release(&self) {}
}

pub fn install() {
    text::install(Box::new(About));
}
