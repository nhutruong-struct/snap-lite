//! What went wrong, in error.log next to the settings.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use crate::platform::local_time;
use crate::state;

const MAX_BYTES: u64 = 256 * 1024;

static FILE: OnceLock<PathBuf> = OnceLock::new();

/// Has to be called before anything is logged.
pub fn open() {
    let _ = FILE.set(state::folder().join("error.log"));
}

pub fn file() -> &'static Path {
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
