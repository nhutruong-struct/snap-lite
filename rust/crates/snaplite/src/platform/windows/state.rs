//! The settings, which the windows on the main thread share.

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

use snaplite_core::app::settings::{FILE_NAME, Settings};
use snaplite_core::strings;
use windows::Win32::UI::Shell::{FOLDERID_Pictures, FOLDERID_RoamingAppData, FOLDERID_Videos};

use super::known_folder;

thread_local! {
    static SETTINGS: RefCell<Option<Settings>> = const { RefCell::new(None) };
}

/// A settings file next to the exe wins over the one of the user, which makes the app portable.
pub fn folder() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_owned()));
    beside
        .filter(|folder| folder.join(FILE_NAME).exists())
        .unwrap_or_else(|| known_folder(&FOLDERID_RoamingAppData).unwrap_or_default().join("SnapLite"))
}

fn load() -> Settings {
    let mut settings =
        Settings::new(known_folder(&FOLDERID_Pictures).unwrap_or_default(), known_folder(&FOLDERID_Videos).unwrap_or_default());
    if let Ok(file) = fs::read(folder().join(FILE_NAME)) {
        settings.read(&file);
    }
    strings::set_language(settings.language);
    settings
}

/// `use_them` must not ask for them again.
pub fn settings<R>(use_them: impl FnOnce(&mut Settings) -> R) -> R {
    SETTINGS.with_borrow_mut(|s| use_them(s.get_or_insert_with(load)))
}
