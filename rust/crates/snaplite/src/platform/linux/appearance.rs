//! Light or dark, as the desktop or the user wants it.

use std::cell::Cell;

use snaplite_core::app::theme::{Palette, ThemeChoice};

use super::{bus, portal, settings_window};

thread_local! {
    static CHOICE: Cell<ThemeChoice> = const { Cell::new(ThemeChoice::System) };
    /// `None` until the desktop was asked.
    static IS_DARK: Cell<Option<bool>> = const { Cell::new(None) };
}

pub fn choose(theme: ThemeChoice) {
    CHOICE.set(theme);
}

pub fn colors() -> &'static Palette {
    let choice = CHOICE.get();
    // Asked only if it matters: the answer comes from another program.
    let is_dark = choice == ThemeChoice::System
        && IS_DARK.get().unwrap_or_else(|| {
            let is_dark = portal::is_dark();
            IS_DARK.set(Some(is_dark));
            is_dark
        });
    choice.palette(is_dark)
}

/// Follows the desktop when the user changes it.
pub fn follow() {
    let listening = bus::listen(portal::PATH, "org.freedesktop.portal.Settings", "SettingChanged", |m| {
        if let [_, name, value] = &m.body[..]
            && name.text() == Some("color-scheme")
        {
            IS_DARK.set(value.number().map(|n| n == 1));
            settings_window::repaint();
        }
    });
    std::mem::forget(listening); // for as long as the program runs
}
