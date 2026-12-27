//! Messages and questions that wait for an answer.

use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSModalResponse, NSScreenSaverWindowLevel};
use objc2_foundation::NSString;
use snaplite_core::strings;

use super::{event_loop, main_thread};

/// The first button is the one for Enter, the last one that for Esc.
fn run(text: &str, buttons: &[&str]) -> NSModalResponse {
    let thread = main_thread();
    let alert = NSAlert::new(thread);
    // The first line says what it is about, and is shown bold.
    let (title, rest) = text.split_once('\n').unwrap_or(("SnapLite", text));
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(rest.trim_start()));
    for (i, words) in buttons.iter().enumerate() {
        let button = alert.addButtonWithTitle(&NSString::from_str(words));
        if i > 0 && i == buttons.len() - 1 {
            button.setKeyEquivalent(&NSString::from_str("\u{1b}"));
        }
    }
    // An app without a place in the Dock would open it behind the windows of others.
    super::be_the_active_app();
    stay_above_overlay();
    alert.runModal()
}

/// Has to be called right before a dialog begins to wait. AppKit puts it on the level for dialogs then, whatever it had, and that is far
/// below the overlay, which would hide it. So this happens as the first thing while it waits.
pub fn stay_above_overlay() {
    event_loop::post(|| {
        if let Some(window) = NSApplication::sharedApplication(main_thread()).modalWindow() {
            window.setLevel(NSScreenSaverWindowLevel + 1);
        }
    });
}

/// Whether a dialog waits for an answer, which comes to the front then. Meanwhile no other window of SnapLite hears of the mouse and the
/// keyboard, so an overlay would cover the display and do nothing.
pub fn is_waiting() -> bool {
    let waiting = NSApplication::sharedApplication(main_thread()).modalWindow();
    if let Some(window) = &waiting {
        super::be_the_active_app();
        window.makeKeyAndOrderFront(None);
    }
    waiting.is_some()
}

pub fn message(text: &str) {
    run(text, &[strings::close_dialog()]);
}

/// Returns whether the answer was yes. The likely answer is the one for Enter.
pub fn ask(question: &str, yes: &str, no: &str, yes_is_likely: bool) -> bool {
    let is_first = run(question, &if yes_is_likely { [yes, no] } else { [no, yes] }) == NSAlertFirstButtonReturn;
    is_first == yes_is_likely
}
