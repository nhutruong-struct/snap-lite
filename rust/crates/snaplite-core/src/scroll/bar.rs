//! The bar shown while a long picture grows, relative to its top left corner: what to do or how long it is, and buttons that say in
//! words what becomes of it. The keys stay with the app that is scrolled, so there are none for these.

use crate::bar;
use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, Rect, scaled};
use crate::icons::{self, Glyph};
use crate::pixels::Surface;
use crate::strings;
use crate::text::{self, Font};

use super::Step;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollButton {
    Cancel,
    Save,
    Copy,
}

/// What the bar says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Progress {
    #[default]
    Waiting,
    /// So many rows by now.
    Growing(i32),
    /// It was scrolled too far at once.
    Lost,
    Full(i32),
}

impl Progress {
    /// After another look; `height` is that of the long picture.
    pub fn after(self, step: Step, height: i32) -> Self {
        match step {
            Step::Grown => Self::Growing(height),
            Step::Lost => Self::Lost,
            Step::Full => Self::Full(height),
            // Back where it was seen before, or still there.
            Step::Within if self == Self::Lost => Self::Growing(height),
            Step::Within | Step::Still => self,
        }
    }

    fn text(self) -> String {
        match self {
            Self::Waiting => strings::scroll_now().into(),
            Self::Growing(rows) => strings::scrolled_so_far(rows),
            Self::Lost => strings::scrolled_too_far().into(),
            Self::Full(rows) => strings::scrolled_to_the_limit(rows),
        }
    }
}

pub struct ScrollBar {
    pub panel: Rect,
    icon: Rect,
    text: Rect,
    divider: Rect,
    buttons: [(ScrollButton, Rect); 3],
    pub scale: f32,
}

impl ScrollBar {
    pub fn new(scale: f32) -> Self {
        let (pad, cell, gap) = (scaled(bar::PAD, scale), scaled(bar::CELL, scale), scaled(12.0, scale));
        let font = Self::font(scale);
        let icon = Rect::from_size(pad, pad, cell, cell);
        // Wide enough for everything that is ever said, so that the buttons stay where they are.
        let said = [Progress::Waiting, Progress::Growing(88_888), Progress::Lost, Progress::Full(88_888)];
        let widest = said.into_iter().map(|p| text::width(&p.text(), font)).max().unwrap_or(0);
        let text = Rect::from_size(icon.r, pad, widest, cell);
        let divider = Rect::from_size(text.r + gap, 3 * pad, 1, cell - 4 * pad);
        let mut x = divider.r + pad;
        let buttons = [ScrollButton::Cancel, ScrollButton::Save, ScrollButton::Copy].map(|button| {
            let rect = Rect::from_size(x, pad, text::width(word(button), font) + 2 * gap, cell);
            x = rect.r;
            (button, rect)
        });
        Self { panel: Rect::new(0, 0, x + pad, cell + 2 * pad), icon, text, divider, buttons, scale }
    }

    fn font(scale: f32) -> Font {
        Font::label(scaled(14.0, scale))
    }

    pub fn button_at(&self, p: Point) -> Option<ScrollButton> {
        self.buttons.iter().find(|(_, rect)| rect.contains(p)).map(|(button, _)| *button)
    }

    pub fn rect_of(&self, button: ScrollButton) -> Rect {
        self.buttons.iter().find(|(id, _)| *id == button).map(|(_, rect)| *rect).unwrap_or_default()
    }

    /// Onto a surface that shows the panel.
    pub fn paint(&self, s: &mut Surface, progress: Progress, hover: Option<ScrollButton>) {
        let (scale, font) = (self.scale, Self::font(self.scale));
        let ink = if matches!(progress, Progress::Lost | Progress::Full(_)) { bar::YELLOW } else { bar::INK };
        {
            let g = &mut Canvas::new(s, Align::Edges);
            g.bordered_rect(self.panel, 8.0 * scale, bar::FILL, bar::BORDER);
            icons::draw(g, Glyph::Scroll, self.icon, ink, bar::ICON_UNIT * scale * 0.8, 0);
            for (button, rect) in self.buttons {
                let is_hovered = hover == Some(button);
                match button {
                    ScrollButton::Copy => bar::tile(g, rect, scale, if is_hovered { bar::ACCENT_HOVER } else { bar::ACCENT }),
                    _ if is_hovered => bar::tile(g, rect, scale, bar::HOVER),
                    _ => {}
                }
            }
        }
        s.fill(self.divider, bar::BORDER);
        let mut say = |words: &str, x: i32, at: Rect, ink: u32| {
            text::draw(s, words, x, text::centre(at.t, at.height(), font), font, ink);
        };
        say(&progress.text(), self.text.l, self.text, ink);
        for (button, rect) in self.buttons {
            let words = word(button);
            let x = rect.l + (rect.width() - text::width(words, font)) / 2;
            say(words, x, rect, if button == ScrollButton::Copy { bar::WHITE } else { bar::INK });
        }
    }
}

fn word(button: ScrollButton) -> &'static str {
    match button {
        ScrollButton::Cancel => strings::cancel(),
        ScrollButton::Save => strings::save_short(),
        ScrollButton::Copy => strings::copy_short(),
    }
}

/// What is left of an area above or below a bar that has no other place than in it, for systems that cannot leave a window out of
/// pictures.
pub fn area_beside(area: Rect, bar: Rect, scale: f32) -> Rect {
    if !area.intersects(bar) {
        return area;
    }
    let gap = scaled(4.0, scale);
    let (above, below) = (Rect { b: bar.t - gap, ..area }, Rect { t: bar.b + gap, ..area });
    if above.height() >= below.height() { above } else { below }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::Bitmap;
    use crate::strings::Language;

    #[test]
    fn everything_it_says_has_room_in_every_language() {
        for language in Language::ALL {
            strings::set_language(language);
            for scale in [1.0, 1.5, 2.0] {
                let bar = ScrollBar::new(scale);
                for progress in [Progress::Waiting, Progress::Growing(30_000), Progress::Lost, Progress::Full(30_000)] {
                    assert!(text::width(&progress.text(), ScrollBar::font(scale)) <= bar.text.width(), "{language:?} {progress:?}");
                }
                assert!(bar.panel.r <= (1000.0 * scale) as i32, "{language:?}: {}", bar.panel.r);
                for (button, rect) in bar.buttons {
                    assert!(bar.panel.contains_rect(rect));
                    assert_eq!(bar.button_at(Point::new((rect.l + rect.r) / 2, (rect.t + rect.b) / 2)), Some(button));
                }
                let mut picture = Bitmap::new(bar.panel.width(), bar.panel.height());
                bar.paint(&mut picture.surface(), Progress::Lost, Some(ScrollButton::Copy));
                assert!(picture.contains(&(bar::ACCENT_HOVER & 0xFF_FFFF)));
            }
        }
        strings::set_language(Language::English);
    }

    #[test]
    fn it_says_that_it_was_too_fast_until_the_place_is_found_again() {
        let lost = Progress::Growing(900).after(Step::Lost, 900);
        assert_eq!(lost, Progress::Lost);
        assert_eq!(lost.after(Step::Still, 900), Progress::Lost);
        assert_eq!(lost.after(Step::Within, 900), Progress::Growing(900));
        assert_eq!(lost.after(Step::Grown, 950), Progress::Growing(950));
        assert_eq!(Progress::Waiting.after(Step::Still, 400), Progress::Waiting);
    }

    #[test]
    fn a_bar_that_lies_in_the_area_takes_its_part_of_it() {
        let area = Rect::new(0, 0, 1920, 1080);
        assert_eq!(area_beside(area, Rect::new(500, 1000, 1400, 1056), 1.0), Rect::new(0, 0, 1920, 996));
        assert_eq!(area_beside(area, Rect::new(500, 20, 1400, 76), 1.0), Rect::new(0, 80, 1920, 1080));
        let small = Rect::new(0, 0, 600, 400);
        assert_eq!(area_beside(small, Rect::new(0, 410, 600, 470), 1.0), small);
    }
}
