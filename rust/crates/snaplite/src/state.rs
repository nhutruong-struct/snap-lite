//! The settings, which the windows on the main thread share.

use std::cell::RefCell;
use std::path::PathBuf;
use std::{fs, io};

use snaplite_core::app::settings::{FILE_NAME, Settings};
use snaplite_core::strings;

use crate::platform;

thread_local! {
    static SETTINGS: RefCell<Option<Settings>> = const { RefCell::new(None) };
}

/// A settings file next to the program wins over the one of the user, which makes the app portable.
pub fn folder() -> PathBuf {
    beside().unwrap_or_else(|| platform::settings_folder().join("SnapLite"))
}

fn beside() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_owned();
    folder.join(FILE_NAME).exists().then_some(folder)
}

/// Whether the settings are next to the program, as for a copy to try.
#[cfg(windows)]
pub fn is_portable() -> bool {
    beside().is_some()
}

pub fn is_first_run() -> bool {
    !folder().join(FILE_NAME).exists()
}

/// Forgets what is not saved.
pub fn read_again() {
    SETTINGS.set(None);
    settings(|_| ());
}

/// To a temporary file first, so that a failure does not leave half of them.
pub fn save() -> io::Result<()> {
    let (folder, text) = (folder(), settings(|s| s.to_text()));
    fs::create_dir_all(&folder)?;
    let (file, temporary) = (folder.join(FILE_NAME), folder.join(format!("{FILE_NAME}.tmp")));
    let written = fs::write(&temporary, text).and_then(|()| fs::rename(&temporary, &file));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

fn load() -> Settings {
    let mut settings = Settings::new(platform::pictures_folder(), platform::videos_folder());
    if let Ok(file) = fs::read(folder().join(FILE_NAME)) {
        settings.read(&file);
    }
    // The language is one for all threads. Tests run side by side, each with its own settings, and would change it for one another.
    if !cfg!(test) {
        strings::set_language(settings.language);
    }
    settings
}

/// `use_them` must not ask for them again.
pub fn settings<R>(use_them: impl FnOnce(&mut Settings) -> R) -> R {
    SETTINGS.with_borrow_mut(|s| use_them(s.get_or_insert_with(load)))
}
