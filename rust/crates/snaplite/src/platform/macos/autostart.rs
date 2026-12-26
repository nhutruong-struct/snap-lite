//! Whether SnapLite starts when the user logs in: macOS keeps a list of such apps, which the user also sees in System Settings.

use std::path::PathBuf;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSBundle};
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use crate::error_log;

/// Names of Apple events: the one that opens an app, what it may bring along, and that this was the login.
const OPEN: u32 = u32::from_be_bytes(*b"oapp");
const ABOUT: u32 = u32::from_be_bytes(*b"prdt");
const LOGIN: u32 = u32::from_be_bytes(*b"lgit");

pub fn is_on() -> bool {
    // SAFETY: only asks.
    unsafe { SMAppService::mainAppService().status() == SMAppServiceStatus::Enabled }
}

pub fn set(on: bool) {
    if on == is_on() {
        return;
    }
    // SAFETY: this is about the app that is running.
    let done = unsafe {
        let app = SMAppService::mainAppService();
        if on { app.registerAndReturnError() } else { app.unregisterAndReturnError() }
    };
    if let Err(e) = done {
        error_log::log(&format!("start at login: {}", e.localizedDescription()));
    }
    // The user has turned it off there, so only the user can turn it on again.
    // SAFETY: only asks, and shows a page.
    unsafe {
        if on && SMAppService::mainAppService().status() == SMAppServiceStatus::RequiresApproval {
            SMAppService::openSystemSettingsLoginItems();
        }
    }
}

/// Whether it was the login that started SnapLite, not the user. Only known while macOS says that the app has started.
pub fn is_login() -> bool {
    let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() else { return false };
    // SAFETY: the kinds are those that Apple gives for these.
    let (id, about): (u32, Option<Retained<NSAppleEventDescriptor>>) =
        unsafe { (msg_send![&*event, eventID], msg_send![&*event, paramDescriptorForKeyword: ABOUT]) };
    id == OPEN && about.is_some_and(|a| a.enumCodeValue() == LOGIN)
}

/// The app as the user sees it in Finder.
pub fn program() -> PathBuf {
    NSBundle::mainBundle().bundleURL().to_file_path().unwrap_or_else(|| "SnapLite.app".into())
}
