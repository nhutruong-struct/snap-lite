//! Puts a newer SnapLite in the place of this one. A program in a folder of the user, where `install.sh` puts it, is replaced. One that
//! came as a package belongs to the system: there the new package is loaded and handed to the installer of the desktop, which asks for
//! the password.

use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use super::{autostart, downloads_folder, files};
use crate::update::{Installed, arguments, run, swap};

/// Longer than SnapLite takes to end.
const END_MS: u64 = 20_000;
const STEP_MS: u64 = 50;
const NAME: &str = "snaplite";
/// Where the packages put it.
const OF_SYSTEM: &str = "/usr/bin/snaplite";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Archive,
    Deb,
    Rpm,
}

/// What was loaded.
pub struct Ready {
    kind: Kind,
    /// The new program, or the package.
    file: PathBuf,
}

/// How this copy was installed, if a newer one can come the same way.
fn kind() -> Option<Kind> {
    if !cfg!(target_arch = "x86_64") || std::env::var_os("APPIMAGE").is_some() {
        return None; // there are no such files
    }
    let program = autostart::program();
    if program == Path::new(OF_SYSTEM) {
        return match () {
            _ if Path::new("/var/lib/dpkg/info/snaplite.list").exists() => Some(Kind::Deb),
            _ if Path::new("/usr/bin/rpm").exists() => Some(Kind::Rpm),
            _ => None,
        };
    }
    let folder = CString::new(program.parent()?.as_os_str().as_bytes()).ok()?;
    // SAFETY: the text ends with a zero.
    (unsafe { libc::access(folder.as_ptr(), libc::W_OK) } == 0).then_some(Kind::Archive)
}

/// Beside the program, because a file can be moved only within a file system.
fn workplace() -> PathBuf {
    autostart::program().with_file_name(".snaplite-update")
}

pub fn file_name(version: &str) -> Option<String> {
    let name = release_name(version);
    kind().map(|kind| match kind {
        Kind::Archive => format!("{name}.tar.gz"),
        Kind::Deb => format!("{name}.deb"),
        Kind::Rpm => format!("{name}.rpm"),
    })
}

/// Named as the files for Windows and macOS are, as `tools/linux-packages.py` writes them; the folder in the archive too. Inside the
/// packages, `snaplite` keeps the lower case that their systems ask for.
fn release_name(version: &str) -> String {
    format!("SnapLite-{version}-linux-x64")
}

pub fn place_for(name: &str) -> io::Result<PathBuf> {
    // The user may want to find the package again, and some installers cannot look into hidden folders.
    let folder = if kind() == Some(Kind::Archive) { workplace() } else { downloads_folder() };
    clean_up(); // from an update that was cut short
    fs::create_dir_all(&folder)?;
    Ok(folder.join(name))
}

pub fn curl() -> PathBuf {
    "curl".into()
}

pub fn without_window(program: &mut Command) -> &mut Command {
    program
}

pub fn make_ready(file: &Path, version: &str) -> io::Result<Ready> {
    let kind = kind().ok_or(io::ErrorKind::Unsupported)?;
    if kind != Kind::Archive {
        return Ok(Ready { kind, file: file.to_owned() });
    }
    let folder = file.parent().ok_or(io::ErrorKind::NotFound)?;
    let inside = format!("{}/{NAME}", release_name(version));
    run(Command::new("tar")
        .args(["--extract", "--gzip", "--no-same-owner", "--strip-components=1", "--file"])
        .arg(file)
        .arg("--directory")
        .arg(folder)
        .arg(inside))?;
    let program = folder.join(NAME);
    // This also tells whether it runs here at all: it may need a newer system.
    let said = run(Command::new(&program).arg("--version"))?;
    let said = String::from_utf8_lossy(&said.stdout).trim().to_owned();
    if said == format!("SnapLite {version}") { Ok(Ready { kind, file: program }) } else { Err(io::Error::other(format!("it is {said}"))) }
}

pub fn install(new: Ready) -> io::Result<Installed> {
    if new.kind != Kind::Archive {
        files::open(&new.file.to_string_lossy());
        return Ok(Installed::Handed);
    }
    let program = autostart::program();
    let old = new.file.with_file_name("old");
    swap(&program, &new.file, &old, || {
        let quiet = Command::new(&program).args(arguments()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        quiet.map(|_| ())
    })?;
    Ok(Installed::Started)
}

pub fn wait_for_end(process: i32) {
    for _ in 0..END_MS / STEP_MS {
        // SAFETY: this signal does nothing but ask.
        if process <= 0 || unsafe { libc::kill(process, 0) } != 0 {
            return;
        }
        thread::sleep(Duration::from_millis(STEP_MS));
    }
}

/// Removes the old program, and what else an update has left. Packages stay where the user can find them.
pub fn clean_up() {
    let _ = fs::remove_dir_all(workplace());
}
