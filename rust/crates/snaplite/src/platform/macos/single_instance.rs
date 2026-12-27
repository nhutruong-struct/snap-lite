//! At most one SnapLite runs. macOS sees to that by itself when the same app is opened again; this is about a copy in another folder.
//! The first one holds a lock and says in that file which version it is; others tell it what they want and end.

use std::ffi::c_int;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use objc2::runtime::AnyObject;
use objc2::sel;
use objc2_foundation::{NSDistributedNotificationCenter, NSNotificationSuspensionBehavior, NSString};
use snaplite_core::app::instance;
use snaplite_core::strings;

use super::{VERSION, be_in_the_background, dialog, settings_folder};
use crate::error_log;
use crate::state::settings;

/// What the running copy hears.
const SHOW: &str = "io.github.nhutruong-struct.SnapLite.show";
const EXIT: &str = "io.github.nhutruong-struct.SnapLite.exit";
/// How long another copy may take to close; it may be finishing a video.
const CLOSE_MS: u64 = 15_000;
const STEP_MS: u64 = 100;

/// For as long as the program runs.
static LOCK: OnceLock<File> = OnceLock::new();

fn own_version() -> (u16, u16, u16) {
    let mut parts = VERSION.split('.').map(|p| p.parse().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    (next(), next(), next())
}

fn open() -> io::Result<File> {
    let folder = settings_folder().join("SnapLite");
    fs::create_dir_all(&folder)?;
    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(folder.join("running"))
}

/// Returns whether this is the only one now.
fn try_be_first(mut file: File) -> io::Result<Option<File>> {
    // SAFETY: the file is open.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) as c_int } != 0 {
        return Ok(Some(file));
    }
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(VERSION.as_bytes())?;
    let _ = LOCK.set(file);
    Ok(None)
}

/// Returns whether this process is the one to run.
pub fn enter() -> bool {
    let mut other = match open().and_then(try_be_first) {
        Ok(None) => return true,
        Ok(Some(file)) => file,
        Err(e) => {
            error_log::log(&format!("only one copy: {e}"));
            return true;
        }
    };
    let mut version = String::new();
    let _ = other.read_to_string(&mut version);
    settings(|_| ()); // for the language
    be_in_the_background();
    if instance::is_newer(own_version(), &format!("{} {version}", instance::NAME))
        && dialog::ask(&strings::replace_older(VERSION), strings::yes(), strings::no(), true)
    {
        tell(EXIT);
        if wait_for_the_end() {
            return true;
        }
        dialog::message(strings::older_still_runs());
        return false;
    }
    tell(SHOW);
    false
}

fn wait_for_the_end() -> bool {
    for _ in 0..CLOSE_MS / STEP_MS {
        thread::sleep(Duration::from_millis(STEP_MS));
        if matches!(open().and_then(try_be_first), Ok(None)) {
            return true;
        }
    }
    false
}

fn tell(what: &str) {
    let center = NSDistributedNotificationCenter::defaultCenter();
    // SAFETY: nothing goes along with it.
    unsafe { center.postNotificationName_object_userInfo_deliverImmediately(&NSString::from_str(what), None, None, true) };
}

/// `target` has `showAgain:` and `exitForOther:`, and lives as long as the program.
pub fn listen(target: &AnyObject) {
    let center = NSDistributedNotificationCenter::defaultCenter();
    for (what, method) in [(SHOW, sel!(showAgain:)), (EXIT, sel!(exitForOther:))] {
        // SAFETY: the target has these methods, as its caller promises.
        unsafe {
            center.addObserver_selector_name_object_suspensionBehavior(
                target,
                method,
                Some(&NSString::from_str(what)),
                None,
                NSNotificationSuspensionBehavior::DeliverImmediately,
            );
        }
    }
}
