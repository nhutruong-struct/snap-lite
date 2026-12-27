//! Puts a newer SnapLite.exe in the place of this one. Windows does not let a program that runs be written over or deleted, but it can
//! be given another name; the new one deletes it.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use crate::update::{Installed, arguments, swap};

/// Longer than SnapLite takes to end.
const END_MS: u32 = 20_000;
/// A program for virus protection may still look at the old file for a moment.
const TRIES: u32 = 20;
const TRY_MS: u64 = 100;

/// The new exe, beside the one that runs.
pub struct Ready(PathBuf);

/// The exe with something behind its name, which may be another one than ours: the user is free to change it.
fn beside(ending: &str) -> io::Result<PathBuf> {
    let mut name = OsString::from(std::env::current_exe()?);
    name.push(ending);
    Ok(name.into())
}

fn new_file() -> io::Result<PathBuf> {
    beside(".new")
}

fn old_file() -> io::Result<PathBuf> {
    beside(".old")
}

/// Where only an administrator may write, such as in `Program Files`, there is no file for this copy. The name is that of the
/// release, as `build.ps1` writes it; the new exe takes the name of the one that runs, whatever that is.
pub fn file_name(version: &str) -> Option<String> {
    let file = new_file().ok()?;
    fs::write(&file, []).ok()?;
    let _ = fs::remove_file(file);
    Some(format!("SnapLite-{version}-windows-x64.exe"))
}

pub fn place_for(_name: &str) -> io::Result<PathBuf> {
    let file = new_file()?;
    fs::write(&file, [])?;
    Ok(file)
}

/// Named with its folder, or Windows would look beside our exe first.
pub fn curl() -> PathBuf {
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&windows).join(r"System32\curl.exe")
}

pub fn without_window(program: &mut Command) -> &mut Command {
    program.creation_flags(CREATE_NO_WINDOW.0)
}

pub fn make_ready(file: &Path, _version: &str) -> io::Result<Ready> {
    let mut start = [0; 2];
    let is_exe = io::Read::read(&mut fs::File::open(file)?, &mut start).is_ok_and(|n| n == 2) && start == *b"MZ";
    if is_exe { Ok(Ready(file.to_owned())) } else { Err(io::Error::other("it is no exe")) }
}

pub fn install(new: Ready) -> io::Result<Installed> {
    let (exe, old) = (std::env::current_exe()?, old_file()?);
    let _ = fs::remove_file(&old); // from an update before, if it could not be deleted then
    swap(&exe, &new.0, &old, || Command::new(&exe).args(arguments()).spawn().map(|_| ()))?;
    Ok(Installed::Started)
}

pub fn wait_for_end(process: u32) {
    // SAFETY: the handle is closed again. Without one, the process has ended, or may not be waited for, and is not.
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, process) {
            WaitForSingleObject(process, END_MS);
            let _ = CloseHandle(process);
        }
    }
}

/// Deletes the old exe, and what else an update has left.
pub fn clean_up() {
    for file in [new_file(), old_file()].into_iter().flatten() {
        for _ in 0..TRIES {
            match fs::remove_file(&file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => thread::sleep(Duration::from_millis(TRY_MS)),
                _ => break,
            }
        }
    }
}
