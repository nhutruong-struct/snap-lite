//! The last thing that happens when the program finds itself in a state it was never meant to be in. Its windows disappear with it;
//! a second process tells the user, because this one can do nothing any more.

use std::panic;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use snaplite_core::strings;

use super::{dialog, own_program};
use crate::error_log;

/// What the second process is started with.
pub const REPORT: &str = "--report-crash";

pub fn watch() {
    static BROKEN: AtomicBool = AtomicBool::new(false);
    error_log::open();
    // The program is aborted when this returns.
    panic::set_hook(Box::new(|what| {
        if BROKEN.swap(true, Ordering::Relaxed) {
            return;
        }
        error_log::log(&what.to_string());
        eprintln!("{what}");
        let is_report = std::env::args().nth(1).as_deref() == Some(REPORT);
        if let Ok(program) = own_program()
            && !is_report
        {
            let _ = Command::new(program).arg(REPORT).spawn();
        }
    }));
}

pub fn report() {
    crate::state::settings(|_| ()); // for the language
    super::be_in_the_background();
    dialog::message(&strings::crashed(&error_log::file().display().to_string()));
}
