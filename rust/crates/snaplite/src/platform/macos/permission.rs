//! What the user has to allow before macOS shows an app the screen.

use std::cell::Cell;

use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use snaplite_core::strings;

use super::{dialog, files, regions};
use crate::settings_layout::Permission;

const SCREEN_PAGE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

pub fn sees_screen() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// macOS asks by itself, but only once; from then on the user would see nothing at all.
pub fn ask_for_screen() {
    thread_local!(static HAS_ASKED: Cell<bool> = const { Cell::new(false) });
    let is_allowed = CGRequestScreenCaptureAccess();
    if !is_allowed && HAS_ASKED.replace(true) {
        dialog::message(strings::screen_unreadable());
        files::open_page(SCREEN_PAGE);
    }
}

/// What is missing, the more important first.
pub fn missing() -> Vec<Permission> {
    let all = [(Permission::Screen, sees_screen()), (Permission::Parts, regions::are_allowed(false))];
    all.into_iter().filter(|p| !p.1).map(|p| p.0).collect()
}

/// The user has pressed the button for it.
pub fn ask(what: Permission) {
    match what {
        Permission::Screen => {
            CGRequestScreenCaptureAccess(); // also puts SnapLite in the list there
            files::open_page(SCREEN_PAGE);
        }
        Permission::Parts => _ = regions::are_allowed(true),
    }
}
