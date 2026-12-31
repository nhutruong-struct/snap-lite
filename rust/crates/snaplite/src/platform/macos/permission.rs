//! What the user has to allow before macOS shows an app the screen.

use std::cell::Cell;

use objc2::runtime::AnyObject;
use objc2::sel;
use objc2_foundation::{NSDistributedNotificationCenter, NSNotificationSuspensionBehavior, NSString};

use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use snaplite_core::strings;

use super::notifications::{self, Opens};
use super::{dialog, files, regions};
use crate::settings_layout::Permission;

const SCREEN_PAGE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
const PARTS_PAGE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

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

/// macOS tells every app when the list of Accessibility has changed: `target` hears of it by `accessibilityChanged:`. It answers the
/// new way only a moment later.
pub fn listen(target: &AnyObject) {
    // SAFETY: the target has this method, as its caller promises.
    unsafe {
        NSDistributedNotificationCenter::defaultCenter().addObserver_selector_name_object_suspensionBehavior(
            target,
            sel!(accessibilityChanged:),
            Some(&NSString::from_str("com.apple.accessibility.api")),
            None,
            NSNotificationSuspensionBehavior::DeliverImmediately,
        );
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
        Permission::Parts => ask_for_parts(),
    }
}

/// From the menu and from the start window. macOS asks by itself only while SnapLite is not in its list yet, and not again for a while
/// once the user said no: it then drops the question without a word (`recentlyDenied` in the log of `universalAccessAuthWarn`). So
/// the list is always opened, and the user told what to switch on there. Once it is on, the menu and the start window see it the next
/// time they open, without a restart.
fn ask_for_parts() {
    if regions::are_allowed(true) {
        return; // also puts SnapLite in the list
    }
    files::open_page(PARTS_PAGE);
    let (title, text) = strings::parts_how_to_allow(regions::are_allowed_by_app()).split_once('\n').unwrap_or_default();
    notifications::show(title, text, true, Opens::Nothing);
}
