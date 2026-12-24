//! The last thing that happens when the program finds itself in a state it was never meant to be in. Without this it would be gone
//! without a word, or worse, leave its picture of the screen in front of everything.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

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
        let file = FILE.get().map(PathBuf::as_path).unwrap_or(Path::new("error.log"));
        let _ = write(file, what); // there is nowhere left to report that this failed
        overlay::hide();
        message(None, &strings::crashed(&file.display().to_string()), MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST);
    }));
}

fn write(file: &Path, what: &PanicHookInfo) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    if fs::metadata(file).is_ok_and(|f| f.len() > MAX_BYTES) {
        fs::remove_file(file)?;
    }
    let (version, time) = (env!("CARGO_PKG_VERSION"), local_time().file_name());
    writeln!(OpenOptions::new().create(true).append(true).open(file)?, "{time} SnapLite {version}: {what}\n")
}
