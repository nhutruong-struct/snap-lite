//! Shown at the top of the monitor while nothing is selected: what the mouse does, and buttons for whole areas.

use crate::geometry::{Rect, scaled};
use crate::strings;
use crate::text::{self, Font};

use super::buttons::{Button, ButtonId};

pub struct StartBar {
    pub monitor: Rect,
    pub scale: f32,
    pub panel: Rect,
    pub hint: Rect,
    pub hint_text: &'static str,
    pub buttons: Vec<Button>,
    pub font: Font,
    pub key_font: Font,
    /// Space before and after the text of a button.
    pub inset: i32,
    /// Side of the small square with the key at the end of a button.
    pub key_box: i32,
}

impl StartBar {
    /// `record` when choosing what to record rather than what to capture; `windows` when it is known where they are; `last` when
    /// there is an area to choose again.
    pub fn new(monitor: Rect, scale: f32, record: bool, windows: bool, last: bool) -> Self {
        let mut hint_text = match (record, windows) {
            (false, true) => strings::start_hint(),
            (true, true) => strings::record_hint(),
            (false, false) => strings::drag_hint(),
            (true, false) => strings::drag_record_hint(),
        };
        let (font, key_font) = (Font::label(scaled(13.0, scale)), Font::label(scaled(11.0, scale)));
        let (inset, key_box) = (scaled(10.0, scale), scaled(18.0, scale));
        let (pad, height) = (scaled(5.0, scale), scaled(32.0, scale));
        let ids = [ButtonId::FullScreen, ButtonId::NoTaskbar, ButtonId::LastArea];
        let ids = if last { &ids[..] } else { &ids[..2] };
        let widths: Vec<i32> =
            ids.iter().map(|id| inset + text::width(Self::text_of(*id), font) + inset * 3 / 4 + key_box + (height - key_box) / 2).collect();
        let others = 2 * inset + widths.iter().sum::<i32>() + (ids.len() as i32 + 1) * pad;
        // On a narrow monitor the last things are not said; the buttons are always there.
        while text::width(hint_text, font) + others > monitor.width()
            && let Some((most, _)) = hint_text.rsplit_once(strings::BETWEEN_HINTS)
        {
            hint_text = most;
        }
        let hint = text::width(hint_text, font) + 2 * inset;

        let width = hint - 2 * inset + others;
        let panel = Rect::from_size(monitor.l + (monitor.width() - width) / 2, monitor.t + scaled(16.0, scale), width, height + 2 * pad);
        let hint = Rect::from_size(panel.l + pad, panel.t + pad, hint, height);
        let mut x = hint.r;
        let mut buttons = Vec::with_capacity(ids.len());
        for (&id, w) in ids.iter().zip(widths) {
            buttons.push(Button { id, rect: Rect::from_size(x, hint.t, w, height) });
            x += w + pad;
        }
        Self { monitor, scale, panel, hint, hint_text, buttons, font, key_font, inset, key_box }
    }

    pub fn text_of(id: ButtonId) -> &'static str {
        match id {
            ButtonId::FullScreen => strings::full_screen(),
            ButtonId::NoTaskbar => strings::no_taskbar(),
            _ => strings::last_area(),
        }
    }

    pub fn key_of(id: ButtonId) -> &'static str {
        match id {
            ButtonId::FullScreen => "F",
            ButtonId::NoTaskbar => "W",
            _ => "R",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strings::Language;

    #[test]
    fn on_a_narrow_monitor_the_hint_says_less_and_every_button_stays() {
        for language in [Language::English, Language::Vietnamese, Language::Japanese] {
            strings::set_language(language);
            let bar = |width: i32| StartBar::new(Rect::from_size(100, 0, width, 720), 1.5, false, true, true);
            let wide = bar(4000);
            let room = wide.panel.width() - 1;
            let narrow = bar(room);
            assert_eq!(wide.hint_text, strings::start_hint());
            assert!(narrow.hint_text.len() < wide.hint_text.len() && wide.hint_text.starts_with(narrow.hint_text));
            assert!(narrow.panel.l >= 100 && narrow.panel.r <= 100 + room, "{language:?}: {:?}", narrow.panel);
            assert_eq!(narrow.buttons.len(), 3);
        }
    }
}
