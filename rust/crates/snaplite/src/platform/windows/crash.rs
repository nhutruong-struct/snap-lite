//! The last thing that happens when the program finds itself in a state it was never meant to be in. Without that it would be gone
//! without a word, or worse, leave its picture of the screen in front of everything.

use std::panic;
use std::sync::atomic::{AtomicBool, Ordering};

use snaplite_core::strings;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_SETFOREGROUND, MB_TOPMOST};

use super::{message, overlay};
use crate::error_log;
pub use crate::error_log::log;

static BROKEN: AtomicBool = AtomicBool::new(false);

/// Windows still sends messages while the user reads what happened, but nothing may work with what is broken.
pub fn is_broken() -> bool {
    BROKEN.load(Ordering::Relaxed)
}

pub fn watch() {
    error_log::open();
    // The program is aborted when this returns.
    panic::set_hook(Box::new(|what| {
        if BROKEN.swap(true, Ordering::Relaxed) {
            return;
        }
        log(&what.to_string());
        overlay::hide();
        let text = strings::crashed(&error_log::file().display().to_string());
        message(None, &text, MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST);
    }));
}
