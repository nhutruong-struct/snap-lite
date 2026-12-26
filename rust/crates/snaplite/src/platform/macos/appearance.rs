//! Light or dark, as macOS or the user wants it.

use std::cell::Cell;

use objc2_app_kit::{NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication};
use snaplite_core::app::theme::{Palette, ThemeChoice};

use super::main_thread;

thread_local!(static CHOICE: Cell<ThemeChoice> = const { Cell::new(ThemeChoice::System) });

/// The frames of windows, menus and dialogs follow too.
pub fn choose(theme: ThemeChoice) {
    CHOICE.set(theme);
    // SAFETY: these are names of the system.
    let name = unsafe {
        match theme {
            ThemeChoice::System => None,
            ThemeChoice::Light => Some(NSAppearanceNameAqua),
            ThemeChoice::Dark => Some(NSAppearanceNameDarkAqua),
        }
    };
    let appearance = name.and_then(NSAppearance::appearanceNamed);
    NSApplication::sharedApplication(main_thread()).setAppearance(appearance.as_deref());
}

pub fn colors() -> &'static Palette {
    let name = NSApplication::sharedApplication(main_thread()).effectiveAppearance().name();
    CHOICE.get().palette(name.to_string().contains("Dark"))
}
