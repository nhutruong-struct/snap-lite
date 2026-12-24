//! What went wrong, in error.log next to the settings, and the last thing that happens when the program finds itself in a state it
//! was never meant to be in. Without that it would be gone without a word, or worse, leave its picture of the screen in front of
//! everything.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use snaplite_core::strings;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_SETFOREGROUND, MB_TOPMOST};

use super::{local_time, message, overlay, state};

const MAX_BYTES: u64 = 256 * 1024;

static BROKEN: AtomicBool = AtomicBool::new(false);
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// Windows still sends messages while the user reads what happened, but nothing may work with what is broken.
pub fn is_broken() -> bool {
    BROKEN.load(Ordering::Relaxed)
}

pub fn watch() {
    let _ = FILE.set(state::folder().join("error.log"));
    // The program is aborted when this returns.
    panic::set_hook(Box::new(|what| {
        if BROKEN.swap(true, Ordering::Relaxed) {
            return;
        }
        let file = file();
        let _ = write(file, &what.to_string());
        overlay::hide();
        message(None, &strings::crashed(&file.display().to_string()), MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST);
    }));
}

fn file() -> &'static Path {
    FILE.get().map_or(Path::new("error.log"), PathBuf::as_path)
}

/// From any thread. When this fails, there is nowhere left to report it.
pub fn log(what: &str) {
    static WRITING: Mutex<()> = Mutex::new(()); // when the disk is full, picture and sound of a recording fail at the same moment
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = write(file(), what);
}

fn write(file: &Path, what: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    if fs::metadata(file).is_ok_and(|f| f.len() > MAX_BYTES) {
        fs::remove_file(file)?;
    }
    let (version, time) = (env!("CARGO_PKG_VERSION"), local_time().file_name());
    writeln!(OpenOptions::new().create(true).append(true).open(file)?, "{time} SnapLite {version}: {what}\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    /// When the disk is full, the recording and its sound fail at the same moment, each on its own thread.
    #[test]
    fn errors_of_several_threads_at_once_are_all_kept() {
        const THREADS: usize = 8;
        const EACH: usize = 25;
        let path = std::env::temp_dir().join(format!("snaplite-test-{}-error.log", std::process::id()));
        let _ = fs::remove_file(&path);
        assert!(FILE.set(path.clone()).is_ok(), "no other test may write into the log of the user");
        thread::scope(|s| {
            for t in 0..THREADS {
                s.spawn(move || (0..EACH).for_each(|i| log(&format!("error {t}-{i}."))));
            }
        });
        let log = fs::read_to_string(&path).unwrap();
        fs::remove_file(path).unwrap();
        for n in 0..THREADS * EACH {
            assert!(log.contains(&format!("error {}-{}.", n / EACH, n % EACH)));
        }
    }
}
