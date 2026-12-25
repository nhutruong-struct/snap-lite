//! The toolbar at a selection: drawing tools, their colour and history, and what to do with the picture. Tools of a kind share a
//! button, which shows the one used last; a small arrow beside it opens the others.

use crate::geometry::{Rect, scaled};
use crate::strings;
use crate::text::{self, Font};

use super::buttons::{self, Button, ButtonId};

/// Tools that share a button.
pub struct Kind {
    /// The arrow that opens all of them.
    pub more: ButtonId,
    pub tools: &'static [ButtonId],
}

pub const KINDS: [Kind; 3] = [
    Kind { more: ButtonId::MorePens, tools: &[ButtonId::Pen, ButtonId::Marker] },
    Kind { more: ButtonId::MoreForms, tools: &[ButtonId::Line, ButtonId::Arrow, ButtonId::Box, ButtonId::Ellipse] },
    Kind { more: ButtonId::MoreMarks, tools: &[ButtonId::Tick, ButtonId::Cross, ButtonId::Step] },
];

/// The kind of a tool, or the one that an arrow opens. Some tools have a button of their own.
pub fn kind_of(id: ButtonId) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.more == id || kind.tools.contains(&id))
}

/// Remembers a tool as the one that its button shows. Returns whether that is another one than before.
pub fn remember(shown: &mut [ButtonId; 3], tool: ButtonId) -> bool {
    let place = KINDS.iter().position(|kind| kind.tools.contains(&tool));
    place.is_some_and(|i| std::mem::replace(&mut shown[i], tool) != tool)
}

/// Those beside the kinds.
const TOOLS: [ButtonId; 2] = [ButtonId::Text, ButtonId::Pixelate];
const HISTORY: [ButtonId; 3] = [ButtonId::Color, ButtonId::Undo, ButtonId::Redo];
const PICTURE: [ButtonId; 5] = [ButtonId::Scroll, ButtonId::Pin, ButtonId::Save, ButtonId::Copy, ButtonId::Close];

pub struct Toolbar {
    pub panel: Rect,
    /// The lines between the groups.
    pub dividers: Vec<Rect>,
    pub buttons: Vec<Button>,
    pub scale: f32,
}

impl Toolbar {
    /// `tools` are those that the buttons of the kinds show, `scrolls` says whether there can be long pictures.
    pub fn new(selection: Rect, monitor: Rect, scale: f32, tools: [ButtonId; 3], scrolls: bool) -> Self {
        let (cell, arrow, pad) = (scaled(34.0, scale), scaled(16.0, scale), scaled(5.0, scale));
        let divider = 2 * pad + 1;
        // Copying is what most captures end with, so its button says so in a word.
        let copy = scaled(38.0, scale) + text::width(strings::copy_short(), Self::font(scale));
        let shared = KINDS.iter().zip(tools).flat_map(|(kind, tool)| [tool, kind.more]);
        let groups: [Vec<ButtonId>; 3] = [shared.chain(TOOLS).collect(), HISTORY.into(), PICTURE[usize::from(!scrolls)..].into()];
        // The width of a button, and the space on both sides of it.
        let size_of = |id: ButtonId| match id {
            ButtonId::Copy => (copy, pad),
            _ if KINDS.iter().any(|kind| kind.more == id) => (arrow, 0),
            _ => (cell, 0),
        };
        let all: i32 = groups.iter().flatten().map(|&id| size_of(id)).map(|(w, space)| w + 2 * space).sum();
        let width = 2 * pad + all + (groups.len() as i32 - 1) * divider;
        let panel = buttons::place(selection, monitor, scaled(10.0, scale), width, cell + 2 * pad);

        let (mut buttons, mut dividers) = (Vec::with_capacity(16), Vec::with_capacity(groups.len() - 1));
        let (mut x, y) = (panel.l + pad, panel.t + pad);
        for (i, group) in groups.iter().enumerate() {
            if i > 0 {
                dividers.push(Rect::from_size(x + pad, y + 2 * pad, 1, cell - 4 * pad));
                x += divider;
            }
            for &id in group {
                let (w, space) = size_of(id);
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

    /// Puts a tool on the button of its kind.
    pub fn show(&mut self, tool: ButtonId) {
        let Some(kind) = kind_of(tool) else { return };
        if let Some(button) = self.buttons.iter_mut().find(|b| kind.tools.contains(&b.id)) {
            button.id = tool;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::DrawingStyle;
    use crate::overlay::flyout::Flyout;
    use crate::overlay::palette::Palette;
    use crate::strings::Language;

    fn toolbar(selection: Rect, monitor: Rect, scale: f32) -> Toolbar {
        Toolbar::new(selection, monitor, scale, DrawingStyle::default().tools, true)
    }

    #[test]
    fn the_toolbar_and_what_opens_from_it_stay_on_the_monitor() {
        for scale in [1.0, 2.0] {
            let monitor = Rect::new(0, 0, 2560, 1440);
            for x in (0..2560).step_by(160) {
                for y in (0..1440).step_by(120) {
                    for (w, h) in [(5, 5), (120, 40), (900, 700), (2560, 1440)] {
                        let sel = Rect::from_size(x, y, w, h).intersect(monitor);
                        let ui = toolbar(sel, monitor, scale);
                        assert!(monitor.contains_rect(ui.panel), "{sel:?}");
                        let palette = Palette::new(ui.rect_of(ButtonId::Color), ui.panel, monitor, scale);
                        assert!(monitor.contains_rect(palette.panel) && !palette.panel.intersects(ui.panel), "{sel:?}");
                        for kind in &KINDS {
                            let list = Flyout::new(kind.more, &ui, monitor);
                            assert!(monitor.contains_rect(list.panel) && !list.panel.intersects(ui.panel), "{sel:?}");
                        }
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
                let ui = toolbar(small, small, scale);
                assert!(small.contains_rect(ui.panel) && ui.buttons.iter().all(|b| ui.panel.contains_rect(b.rect)), "{language:?}");
                assert!(ui.buttons.windows(2).all(|b| b[1].rect.l >= b[0].rect.r));
            }
            strings::set_language(Language::Vietnamese);
        }
    }

    #[test]
    fn sharing_buttons_makes_the_toolbar_shorter_than_one_button_for_each_tool() {
        let monitor = Rect::new(0, 0, 2560, 1440);
        let ui = toolbar(monitor, monitor, 1.0);
        let tools: usize = KINDS.iter().map(|kind| kind.tools.len()).sum::<usize>() + TOOLS.len();
        let first = ui.dividers[0].l - ui.panel.l;
        assert!(first < tools as i32 * 34 * 2 / 3, "{first}");
    }

    #[test]
    fn a_kind_shows_the_tool_that_was_used_last() {
        let mut shown = DrawingStyle::default().tools;
        assert!(remember(&mut shown, ButtonId::Ellipse) && !remember(&mut shown, ButtonId::Ellipse));
        assert!(!remember(&mut shown, ButtonId::Text)); // has a button of its own
        assert_eq!(shown, [ButtonId::Pen, ButtonId::Ellipse, ButtonId::Tick]);
        let monitor = Rect::new(0, 0, 2560, 1440);
        let mut ui = toolbar(monitor, monitor, 1.0);
        let place = ui.rect_of(ButtonId::Arrow);
        ui.show(ButtonId::Ellipse);
        assert_eq!((ui.rect_of(ButtonId::Ellipse), ui.rect_of(ButtonId::Arrow)), (place, Rect::default()));
    }
}
