//! At most one SnapLite runs. Opening the exe again is a request to see something, so it always ends in a window: that of the
//! running copy, the question whether to replace an older one, or a message why there is none.

use std::thread;
use std::time::Duration;

use snaplite_core::app::instance::{self, CLOSING};
use snaplite_core::strings;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, IDYES, MB_DEFBUTTON2, MB_ICONINFORMATION, MB_ICONQUESTION,
    MB_SETFOREGROUND, MB_YESNO, PostMessageW, WM_CLOSE,
};
use windows::core::{PCWSTR, w};

use super::main_window::{self, SHOW_START};
use super::recording::BAR_CLASS;
use super::{message, window_text};
use crate::state::settings;

/// How long another copy may take to close; it may be finishing a video.
const CLOSE_TIME: u32 = 15_000;
const STEP_TIME: u64 = 100;
/// How long opening the exe may stay without an answer.
const PATIENCE_TIME: u64 = 6_000;

const VERSION: (u16, u16, u16) =
    (number(env!("CARGO_PKG_VERSION_MAJOR")), number(env!("CARGO_PKG_VERSION_MINOR")), number(env!("CARGO_PKG_VERSION_PATCH")));

const fn number(text: &str) -> u16 {
    let (bytes, mut i, mut n) = (text.as_bytes(), 0, 0);
    while i < bytes.len() {
        n = n * 10 + (bytes[i] - b'0') as u16;
        i += 1;
    }
    n
}

pub fn version() -> String {
    let (major, minor, build) = VERSION;
    format!("{major}.{minor}.{build}")
}

/// Of the hidden main window, by which other copies learn the version.
pub fn title() -> String {
    instance::title(VERSION.0, VERSION.1, VERSION.2)
}

fn find(class: PCWSTR) -> Option<HWND> {
    unsafe { FindWindowW(class, PCWSTR::null()) }.ok().filter(|w| !w.is_invalid())
}

/// Returns whether this process is the one to run. `silent` when it was started by Windows: if another copy runs, there is nothing
/// to tell.
pub fn enter(silent: bool) -> bool {
    let mut waited = 0;
    while !try_be_first() {
        let other = find(main_window::CLASS).map(|hwnd| (hwnd, window_text(hwnd))).filter(|(_, title)| title != CLOSING);
        if let Some((hwnd, title)) = other {
            if silent {
                return false;
            }
            settings(|_| ()); // for the language
            if !instance::is_newer(VERSION, &title) {
                return show(hwnd);
            }
            let replace = ask_to_replace();
            if find(main_window::CLASS) != Some(hwnd) {
                continue; // gone or replaced while the question was open
            }
            if !replace {
                return show(hwnd);
            }
            if !close(hwnd) {
                return tell(strings::older_still_runs());
            }
        } else if waited >= PATIENCE_TIME {
            settings(|_| ());
            return !silent && tell(strings::still_closing());
        }
        thread::sleep(Duration::from_millis(STEP_TIME)); // it is opening or closing right now
        waited += STEP_TIME;
    }
    true
}

fn try_be_first() -> bool {
    // SAFETY: the mutex stays open for as long as this process runs, unless another one has it.
    unsafe {
        // Refused when a copy that runs as administrator has it.
        let Ok(mutex) = CreateMutexW(None, false, w!(r"Local\SnapLite.SingleInstance")) else { return false };
        let is_first = GetLastError() != ERROR_ALREADY_EXISTS;
        if !is_first {
            let _ = CloseHandle(mutex); // or it would live on through this process
        }
        is_first
    }
}

/// Returns false, for "do not run".
fn show(other: HWND) -> bool {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        PostMessageW(Some(other), SHOW_START, WPARAM(0), LPARAM(0)).is_err() && tell(strings::running_out_of_reach())
    }
}

/// Asks it to exit, as its menu does, and waits until its settings are written and its shortcuts are free.
fn close(other: HWND) -> bool {
    // SAFETY: the handle is closed again.
    unsafe {
        let mut id = 0;
        GetWindowThreadProcessId(other, Some(&mut id));
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, id) else { return false };
        let closed =
            PostMessageW(Some(other), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() && WaitForSingleObject(process, CLOSE_TIME) == WAIT_OBJECT_0;
        let _ = CloseHandle(process);
        closed
    }
}

fn ask_to_replace() -> bool {
    let mut style = MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND;
    let mut question = strings::replace_older(&version());
    if find(BAR_CLASS).is_some() {
        question = question + "\n\n" + strings::replace_stops_recording();
        style |= MB_DEFBUTTON2; // Enter that is still held down from opening the exe must not end a video
    }
    message(None, &question, style) == IDYES
}

/// Returns false, for "do not run".
fn tell(text: &str) -> bool {
    message(None, text, MB_ICONINFORMATION | MB_SETFOREGROUND);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_tells_other_copies_the_version() {
        assert!(!instance::is_newer(VERSION, &title()));
        assert!(instance::is_newer(VERSION, "SnapLite 1.6.1"));
        assert_ne!(title(), CLOSING);
        assert_eq!(title(), format!("SnapLite {}", version()));
    }
}
