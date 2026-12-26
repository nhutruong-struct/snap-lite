//! What the registry has about the user, and the entry there that starts the app with Windows.

use std::ffi::c_void;
use std::path::Path;

use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::state;

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("SnapLite");

/// Tells a start by Windows, which stays silent, from one by the user.
pub const AUTOSTART: &str = "--autostart";

pub fn number(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut value, mut bytes) = (0u32, 4u32);
    // SAFETY: the value has room for the four bytes that are asked for.
    let error = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some((&raw mut value).cast::<c_void>()), Some(&mut bytes))
    };
    error.is_ok().then_some(value)
}

fn text(key: PCWSTR, name: PCWSTR) -> Option<String> {
    let mut value = vec![0u16; 1024];
    let mut bytes = size_of_val(&value[..]) as u32;
    // SAFETY: Windows writes no more than the size it is given, with a zero at the end.
    let error = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_SZ, None, Some(value.as_mut_ptr().cast::<c_void>()), Some(&mut bytes))
    };
    error.is_ok().then(|| String::from_utf16_lossy(value.split(|&c| c == 0).next().unwrap_or_default()))
}

fn command() -> Option<String> {
    Some(format!("\"{}\" {AUTOSTART}", std::env::current_exe().ok()?.display()))
}

pub fn starts_with_windows() -> bool {
    text(RUN, NAME).is_some()
}

pub fn start_with_windows(on: bool) {
    // SAFETY: the text lives until the call returns, and its length includes the zero at its end.
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
        } else if let Some(command) = command() {
            let command = HSTRING::from(command);
            let bytes = (command.len() as u32 + 1) * 2;
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(command.as_ptr().cast::<c_void>()), bytes);
        }
    }
}

/// The program that an entry starts.
fn program_of(entry: &str) -> &str {
    entry.strip_prefix('"').and_then(|rest| rest.split_once('"')).map_or(entry, |(program, _)| program)
}

/// Whether an entry or a shortcut that starts `other`, not the program that runs, is changed to start this one. It is, as in 1.6: a newer
/// version that the browser saved as `SnapLite (1).exe` is the one that starts with Windows from then on. Only a portable copy, which has
/// its settings next to it, such as one to try, leaves one to another program alone while that is still there.
pub fn follows(other: &Path, is_portable: bool) -> bool {
    !is_portable || !other.exists()
}

/// Follows the exe that runs, also if the user moved it since it was made to start with Windows.
pub fn refresh_start_with_windows() {
    let Some(entry) = text(RUN, NAME) else { return };
    if Some(&entry) != command().as_ref() && follows(Path::new(program_of(&entry)), state::is_portable()) {
        start_with_windows(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_found_in_the_entry() {
        assert_eq!(program_of(r#""C:\Programs\SnapLite.exe" --autostart"#), r"C:\Programs\SnapLite.exe");
        assert_eq!(program_of(r"C:\SnapLite.exe"), r"C:\SnapLite.exe");
    }

    #[test]
    fn the_program_that_runs_is_followed_unless_it_is_portable() {
        let there = std::env::current_exe().unwrap();
        let gone = there.with_file_name("SnapLite that is gone.exe");
        assert!(follows(&there, false), "an installed one takes over from another version");
        assert!(follows(&gone, false));
        assert!(!follows(&there, true), "a copy to try leaves the one of the user alone");
        assert!(follows(&gone, true), "but follows one that was moved");
    }
}
