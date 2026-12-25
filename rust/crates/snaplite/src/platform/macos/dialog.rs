//! Messages and questions that wait for an answer.

use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSApplication, NSModalResponse, NSScreenSaverWindowLevel};
use objc2_foundation::NSString;
use snaplite_core::strings;

use super::main_thread;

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
    // The overlay may be open.
    alert.window().setLevel(NSScreenSaverWindowLevel + 1);
    // An app without a place in the Dock would open it behind the windows of others.
    NSApplication::sharedApplication(thread).activate();
    alert.runModal()
}

pub fn message(text: &str) {
    run(text, &[strings::close_dialog()]);
}

/// Returns whether the answer was yes. The likely answer is the one for Enter.
pub fn ask(question: &str, yes: &str, no: &str, yes_is_likely: bool) -> bool {
    let is_first = run(question, &if yes_is_likely { [yes, no] } else { [no, yes] }) == NSAlertFirstButtonReturn;
    is_first == yes_is_likely
}
