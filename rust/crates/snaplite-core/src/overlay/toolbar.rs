//! The toolbar at a selection: drawing tools, their colour and history, and what to do with the picture.

use crate::geometry::{Rect, scaled};
use crate::strings;
use crate::text::{self, Font};

use super::buttons::{self, Button, ButtonId};

const GROUPS: [&[ButtonId]; 3] = [
    &[
        ButtonId::Pen,
        ButtonId::Line,
        ButtonId::Arrow,
        ButtonId::Box,
        ButtonId::Ellipse,
        ButtonId::Marker,
        ButtonId::Text,
        ButtonId::Step,
        ButtonId::Pixelate,
    ],
    &[ButtonId::Color, ButtonId::Undo, ButtonId::Redo],
    &[ButtonId::Pin, ButtonId::Save, ButtonId::Copy, ButtonId::Close],
];

pub struct Toolbar {
    pub panel: Rect,
    /// The lines between the groups.
    pub dividers: Vec<Rect>,
    pub buttons: Vec<Button>,
    pub scale: f32,
}

impl Toolbar {
    pub fn new(selection: Rect, monitor: Rect, scale: f32) -> Self {
        let (cell, pad) = (scaled(34.0, scale), scaled(5.0, scale));
        let divider = 2 * pad + 1;
        // Copying is what most captures end with, so its button says so in a word.
        let copy = scaled(38.0, scale) + text::width(strings::copy_short(), Self::font(scale));
        let count: usize = GROUPS.iter().map(|g| g.len()).sum();
        let width = 2 * pad + (count as i32 - 1) * cell + copy + 2 * pad + (GROUPS.len() as i32 - 1) * divider;
        let panel = buttons::place(selection, monitor, scaled(10.0, scale), width, cell + 2 * pad);

        let (mut buttons, mut dividers) = (Vec::with_capacity(count), Vec::with_capacity(GROUPS.len() - 1));
        let (mut x, y) = (panel.l + pad, panel.t + pad);
        for (i, group) in GROUPS.iter().enumerate() {
            if i > 0 {
                dividers.push(Rect::from_size(x + pad, y + 2 * pad, 1, cell - 4 * pad));
                x += divider;
            }
            for &id in *group {
                let (space, w) = if id == ButtonId::Copy { (pad, copy) } else { (0, cell) };
                buttons.push(Button { id, rect: Rect::from_size(x + space, y, w, cell) });
                x += w + 2 * space;
            }
        }
        Self { panel, dividers, buttons, scale }
    }

    /// Of the word on the button to copy.
    pub fn font(scale: f32) -> Font {
        Font::label(scaled(14.0, scale))
    }

    pub fn rect_of(&self, id: ButtonId) -> Rect {
        buttons::rect_of(&self.buttons, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::palette::Palette;
    use crate::strings::Language;

    #[test]
    fn the_toolbar_and_the_palette_stay_on_the_monitor() {
        for scale in [1.0, 2.0] {
            let monitor = Rect::new(0, 0, 2560, 1440);
            for x in (0..2560).step_by(160) {
                for y in (0..1440).step_by(120) {
                    for (w, h) in [(5, 5), (120, 40), (900, 700), (2560, 1440)] {
                        let sel = Rect::from_size(x, y, w, h).intersect(monitor);
                        let ui = Toolbar::new(sel, monitor, scale);
                        assert!(monitor.contains_rect(ui.panel), "{sel:?}");
                        let palette = Palette::new(ui.rect_of(ButtonId::Color), ui.panel, monitor, scale);
                        assert!(monitor.contains_rect(palette.panel) && !palette.panel.intersects(ui.panel), "{sel:?}");
                        // Not over what is selected, unless there is no other place.
                        let room = (100.0 * scale) as i32;
                        if sel.b + room < monitor.b || sel.t > room {
                            assert!(!ui.panel.intersects(sel), "{sel:?}");
                        }
                    }
                }
            }
            let small = Rect::new(0, 0, (1024.0 * scale) as i32, (768.0 * scale) as i32);
            for language in Language::ALL {
                strings::set_language(language);
                let ui = Toolbar::new(small, small, scale);
                assert!(small.contains_rect(ui.panel) && ui.buttons.iter().all(|b| ui.panel.contains_rect(b.rect)), "{language:?}");
                assert!(ui.buttons.windows(2).all(|b| b[1].rect.l >= b[0].rect.r));
            }
            strings::set_language(Language::Vietnamese);
        }
    }
}
