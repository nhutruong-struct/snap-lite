//! The bar at an area that is about to be recorded: what goes into the video, how it starts, and the button to start. All
//! buttons are icons of the same size; what a button does and what is chosen is said in its tooltip.

use crate::bar;
use crate::geometry::{Rect, scaled};
use crate::input::Key;
use crate::recording::setup::RecordingSetup;
use crate::strings;

use super::buttons::{self, Button, ButtonId};

const CHOICES: [ButtonId; 8] = [
    ButtonId::SystemSound,
    ButtonId::Microphone,
    ButtonId::Pointer,
    ButtonId::ClickMark,
    ButtonId::ClickSound,
    ButtonId::Countdown,
    ButtonId::FrameRate,
    ButtonId::Format,
];

pub struct RecordBar {
    pub panel: Rect,
    /// The line between the choices and the buttons that act.
    pub divider: Rect,
    pub buttons: Vec<Button>,
    pub scale: f32,
}

impl RecordBar {
    /// `work` is the monitor without its taskbar. The choices about clicks are left out where nobody can tell of clicks.
    pub fn new(selection: Rect, work: Rect, scale: f32, clicks_unknown: bool) -> Self {
        let (pad, cell) = (scaled(bar::PAD, scale), scaled(bar::CELL, scale));
        let line = 2 * pad + 1;
        let is_left_out = |id: &ButtonId| clicks_unknown && matches!(id, ButtonId::ClickMark | ButtonId::ClickSound);
        let choices: Vec<ButtonId> = CHOICES.into_iter().filter(|id| !is_left_out(id)).collect();
        let count = choices.len() as i32 + 2;
        let panel = buttons::place(selection, work, scaled(10.0, scale), count * cell + line + 2 * pad, cell + 2 * pad);
        let (x, y) = (panel.l + pad, panel.t + pad);
        let after = x + choices.len() as i32 * cell;
        let at = |id: ButtonId, x: i32| Button { id, rect: Rect::from_size(x, y, cell, cell) };
        let mut buttons: Vec<Button> = choices.into_iter().zip((x..).step_by(cell as usize)).map(|(id, x)| at(id, x)).collect();
        buttons.extend([at(ButtonId::Record, after + line), at(ButtonId::Close, after + line + cell)]);
        Self { panel, divider: Rect::from_size(after + pad, y + 2 * pad, 1, cell - 4 * pad), buttons, scale }
    }

    pub fn has(&self, id: ButtonId) -> bool {
        self.buttons.iter().any(|b| b.id == id)
    }

    /// Pixels per unit of the grid that icons are drawn on.
    pub fn icon_scale(&self) -> f32 {
        bar::ICON_UNIT * self.scale
    }
}

/// What is chosen, where a choice has more than on and off: part of its icon. Empty for all others.
pub fn value_of(id: ButtonId, setup: RecordingSetup) -> String {
    match id {
        ButtonId::Countdown if setup.countdown > 0 => setup.countdown.to_string(),
        ButtonId::FrameRate => setup.effective().fps.to_string(),
        ButtonId::Format if setup.gif => "GIF".into(),
        _ => String::new(),
    }
}

/// What a choice does and how it stands, with the key that changes it.
pub fn tip_of(id: ButtonId, setup: RecordingSetup) -> String {
    if !is_enabled(id, setup) {
        return if id == ButtonId::FrameRate {
            strings::frames_per_second(setup.effective().fps)
        } else {
            strings::no_sound_in_gif().into()
        };
    }
    let switch = |what: &str, key: char| {
        let state = if is_on(id, setup) { strings::switched_on() } else { strings::switched_off() };
        format!("{what}: {state} ({key})")
    };
    match id {
        ButtonId::SystemSound => switch(strings::system_sound_tip(), 'S'),
        ButtonId::Microphone => switch(strings::microphone_tip(), 'M'),
        ButtonId::Pointer => switch(strings::pointer_tip(), 'P'),
        ButtonId::ClickMark => switch(strings::click_mark_tip(), 'H'),
        ButtonId::ClickSound => switch(strings::click_sound_tip(), 'C'),
        ButtonId::Countdown if setup.countdown == 0 => format!("{} (T)", strings::no_countdown()),
        ButtonId::Countdown => format!("{} (T)", strings::countdown_seconds(setup.countdown)),
        ButtonId::FrameRate => format!("{} (R)", strings::frames_per_second(setup.fps)),
        _ => format!("{} (G)", if setup.gif { strings::format_gif() } else { strings::format_mp4() }),
    }
}

/// Whether a choice means anything: a GIF has no sound, and a frame rate of its own.
pub fn is_enabled(id: ButtonId, setup: RecordingSetup) -> bool {
    !setup.gif || !matches!(id, ButtonId::SystemSound | ButtonId::Microphone | ButtonId::ClickSound | ButtonId::FrameRate)
}

/// Whether a choice is on; drawn dim and struck through when it is not.
pub fn is_on(id: ButtonId, setup: RecordingSetup) -> bool {
    let real = setup.effective();
    match id {
        ButtonId::SystemSound => real.system_sound,
        ButtonId::Microphone => real.microphone,
        ButtonId::Pointer => real.pointer,
        ButtonId::ClickMark => real.click_mark,
        ButtonId::ClickSound => real.click_sound,
        ButtonId::Countdown => real.countdown > 0,
        _ => true,
    }
}

/// The setup after a click on a choice.
pub fn change(id: ButtonId, setup: RecordingSetup) -> RecordingSetup {
    let mut new = setup;
    if !is_enabled(id, setup) {
        return new;
    }
    match id {
        ButtonId::SystemSound => new.system_sound ^= true,
        ButtonId::Microphone => new.microphone ^= true,
        ButtonId::Pointer => new.pointer ^= true,
        ButtonId::ClickMark => new.click_mark ^= true,
        ButtonId::ClickSound => new.click_sound ^= true,
        ButtonId::Countdown => new = new.next_countdown(),
        ButtonId::FrameRate => new = new.next_fps(),
        ButtonId::Format => new.gif ^= true,
        _ => {}
    }
    new
}

/// The choice a key changes.
pub fn choice_for(key: Key) -> Option<ButtonId> {
    let Key::Char(letter) = key else { return None };
    Some(match letter {
        'S' => ButtonId::SystemSound,
        'M' => ButtonId::Microphone,
        'P' => ButtonId::Pointer,
        'H' => ButtonId::ClickMark,
        'C' => ButtonId::ClickSound,
        'T' => ButtonId::Countdown,
        'R' => ButtonId::FrameRate,
        'G' => ButtonId::Format,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_stays_on_the_monitor_and_its_buttons_have_one_size() {
        for scale in [1.0, 1.5, 2.0] {
            let monitor = Rect::new(0, 0, (1024.0 * scale) as i32, (768.0 * scale) as i32);
            let corner = Rect::new(monitor.r - 40, monitor.b - 40, monitor.r, monitor.b);
            for area in [monitor, Rect::new(0, 0, 40, 40), corner, Rect::new(200, 100, 700, 500)] {
                for clicks_unknown in [false, true] {
                    let bar = RecordBar::new(area, monitor, scale, clicks_unknown);
                    assert!(monitor.contains_rect(bar.panel), "{area:?}: {:?}", bar.panel);
                    let first = bar.buttons[0].rect;
                    for (i, b) in bar.buttons.iter().enumerate() {
                        assert!(bar.panel.contains_rect(b.rect) && !b.rect.intersects(bar.divider));
                        assert_eq!((b.rect.width(), b.rect.height(), b.rect.t), (first.width(), first.height(), first.t));
                        assert!(i == 0 || b.rect.l >= bar.buttons[i - 1].rect.r);
                    }
                }
            }
        }
    }
}
