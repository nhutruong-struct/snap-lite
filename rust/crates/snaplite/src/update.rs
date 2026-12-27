//! Getting a newer version, from the button on the page about the app and never without a click. What is asked and loaded comes from
//! the releases on GitHub, by the program for it that every system has. Then the new program takes the place of the old one, starts,
//! waits until the old one has ended, and removes it.

use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;

use snaplite_core::app::update::{self, Release, ReleaseFile, Update};

use crate::platform::{app, open_page, overlay, replace, scroll_capture};
use crate::{error_log, recording_control, trace};

const ASK: &str = "https://api.github.com/repos/nhutruong-struct/snap-lite/releases/latest";
const RELEASES: &str = "https://github.com/nhutruong-struct/snap-lite/releases";
/// What the new program is started with, before the number of the process that it waits for.
const AFTER: &str = "--after";
/// Many times what a release has.
const MAX_BYTES: u64 = 100_000_000;

static STATE: Mutex<Update> = Mutex::new(Update::Unknown);
/// The file to load, once a newer version was found.
static FILE: Mutex<Option<ReleaseFile>> = Mutex::new(None);
/// What was loaded and verified, on its way to the main thread.
static READY: Mutex<Option<(String, replace::Ready)>> = Mutex::new(None);

/// What became of a new version that was loaded.
pub enum Installed {
    /// The new program has started and waits for this one to end.
    Started,
    /// The installer of the system has it.
    #[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "only Linux has packages"))]
    Handed,
}

pub fn state() -> Update {
    STATE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// May be called from every thread.
fn set(new: Update) {
    trace::start(&format!("update: {new:?}"));
    trace::flush();
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = new;
    app::soon(app::show_update);
}

/// The user has clicked the button. What it does depends on what is known by now, and it says so.
pub fn press() {
    match state() {
        Update::Checking | Update::Loading(_) => {}
        Update::Unknown | Update::Newest | Update::Offline | Update::Handed(_) => work(Update::Checking, || set(check())),
        Update::Found(version) | Update::Busy(version) if is_in_use() => set(Update::Busy(version)),
        Update::Found(version) | Update::Busy(version) => work(Update::Loading(version.clone()), move || match load(&version) {
            Ok(ready) => {
                *READY.lock().unwrap_or_else(PoisonError::into_inner) = Some((version, ready));
                app::soon(install);
            }
            Err(state) => set(state),
        }),
        Update::ByHand(_) | Update::Damaged => {
            open_page(&format!("{RELEASES}/latest"));
            set(Update::Unknown);
        }
    }
}

/// Beside the main thread, which goes on showing windows.
fn work(meanwhile: Update, what: impl FnOnce() + Send + 'static) {
    set(meanwhile);
    if let Err(e) = thread::Builder::new().spawn(what) {
        error_log::log(&format!("update: {e}"));
        set(Update::Offline);
    }
}

/// Whether ending SnapLite would take something away that the user is in the middle of.
fn is_in_use() -> bool {
    recording_control::is_recording() || overlay::is_open() || scroll_capture::is_open()
}

fn check() -> Update {
    let answer = match fetch(&address(ASK, "latest"), None) {
        Ok(answer) => answer,
        Err(e) => {
            error_log::log(&format!("update: {e}"));
            return Update::Offline;
        }
    };
    let Some(release) = Release::read(&String::from_utf8_lossy(&answer)) else {
        error_log::log("update: the answer of GitHub is not understood");
        return Update::Offline;
    };
    if Some(release.version) <= update::version_of(env!("CARGO_PKG_VERSION")) {
        return Update::Newest;
    }
    let version = update::text_of(release.version);
    let file = replace::file_name(&version).and_then(|name| release.file(&name).cloned());
    let state = if file.is_some() { Update::Found(version) } else { Update::ByHand(version) };
    *FILE.lock().unwrap_or_else(PoisonError::into_inner) = file;
    state
}

/// Loads and verifies the new version. Nothing of the old one is changed yet.
fn load(version: &str) -> Result<replace::Ready, Update> {
    let failed = |state: Update, why: &dyn std::fmt::Display| {
        error_log::log(&format!("update to {version}: {why}"));
        state
    };
    let by_hand = || Update::ByHand(version.to_owned());
    let file = FILE.lock().unwrap_or_else(PoisonError::into_inner).clone().ok_or_else(by_hand)?;
    let place = replace::place_for(&file.name).map_err(|e| failed(by_hand(), &e))?;
    let from = address(&format!("{RELEASES}/download/v{version}/{}", file.name), &file.name);
    let verified = fetch(&from, Some(&place)).map_err(|e| failed(Update::Offline, &e)).and_then(|_| {
        let is_small = fs::metadata(&place).is_ok_and(|f| f.len() <= MAX_BYTES);
        let data = if is_small { fs::read(&place).map_err(|e| failed(by_hand(), &e))? } else { Vec::new() };
        if update::sha256(&data) != file.sha256 {
            let why = if is_small { "it has another SHA-256 than GitHub says" } else { "it is larger than a release can be" };
            return Err(failed(Update::Damaged, &why));
        }
        replace::make_ready(&place, version).map_err(|e| failed(Update::Damaged, &e))
    });
    if verified.is_err() {
        let _ = fs::remove_file(&place);
        replace::clean_up();
    }
    verified
}

/// On the main thread: nothing may begin between the look whether SnapLite is in use and its end.
fn install() {
    let Some((version, ready)) = READY.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
    if is_in_use() {
        replace::clean_up();
        return set(Update::Busy(version));
    }
    match replace::install(ready) {
        Ok(Installed::Started) => app::exit(),
        Ok(Installed::Handed) => set(Update::Handed(version)),
        Err(e) => {
            error_log::log(&format!("update to {version}: {e}"));
            replace::clean_up();
            set(Update::ByHand(version));
        }
    }
}

/// Where something is loaded from. To try an update before there is one, a build for debugging can be given another place with
/// `SNAPLITE_UPDATES`; what people install knows only GitHub.
fn address(usual: &str, name: &str) -> String {
    match other_place() {
        Some(place) => format!("{place}/{name}"),
        None => usual.to_owned(),
    }
}

fn other_place() -> Option<String> {
    if cfg!(debug_assertions) { std::env::var("SNAPLITE_UPDATES").ok() } else { None }
}

/// Into a file, or else as what is returned.
fn fetch(address: &str, to: Option<&Path>) -> io::Result<Vec<u8>> {
    let mut curl = Command::new(replace::curl());
    // First of all: nothing from the settings that the user has for curl. Then: only encrypted, also when it is sent elsewhere.
    curl.args(["-q", "--fail", "--silent", "--show-error", "--location"]);
    if other_place().is_none() {
        curl.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    curl.args(["--connect-timeout", "15", "--max-time", if to.is_some() { "600" } else { "30" }]);
    curl.args(["--max-filesize", &MAX_BYTES.to_string(), "--user-agent", "SnapLite"]);
    if let Some(file) = to {
        curl.arg("--output").arg(file);
    }
    curl.arg(address);
    let done = match run(&mut curl) {
        // Some Linux systems come with the other one.
        Err(e) if e.kind() == io::ErrorKind::NotFound && cfg!(target_os = "linux") => {
            let mut wget = Command::new("wget");
            // Not quiet: then it would not tell why it failed either.
            wget.args(["--no-config", "--no-verbose"]);
            if other_place().is_none() {
                wget.arg("--https-only");
            }
            wget.args(["--tries=1", "--timeout=30", "--user-agent=SnapLite", "--output-document"]);
            wget.arg(to.unwrap_or(Path::new("-"))).arg(address);
            run(&mut wget)?
        }
        done => done?,
    };
    Ok(done.stdout)
}

/// Runs a program of the system without a window, until it ends. What it complains about is the error.
pub fn run(program: &mut Command) -> io::Result<Output> {
    let name = program.get_program().to_string_lossy().into_owned();
    let done = replace::without_window(program).stdin(Stdio::null()).output()?;
    if done.status.success() {
        return Ok(done);
    }
    Err(io::Error::other(format!("{name}: {}, {}", done.status, String::from_utf8_lossy(&done.stderr).trim())))
}

/// Puts the new program in the place of the one that runs, which is kept as `old`, and starts it. When anything fails, all is as before.
pub fn swap(current: &Path, new: &Path, old: &Path, start: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    fs::rename(current, old)?;
    let done = fs::rename(new, current).and_then(|()| start().inspect_err(|_| _ = fs::rename(current, new)));
    done.inspect_err(|_| {
        if let Err(e) = fs::rename(old, current) {
            error_log::log(&format!("update: {} is left as {}: {e}", current.display(), old.display()));
        }
    })
}

/// What a new program is started with.
pub fn arguments() -> [String; 2] {
    [AFTER.to_owned(), std::process::id().to_string()]
}

/// To be called before anything looks for another copy: if an update has started this one, the old one is about to end.
pub fn finish() {
    let mut arguments = std::env::args().skip(1);
    if arguments.next().as_deref() != Some(AFTER) {
        return;
    }
    if let Some(process) = arguments.next().and_then(|p| p.parse().ok()) {
        replace::wait_for_end(process);
    }
    replace::clean_up();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_replaced_or_everything_stays() {
        let folder = std::env::temp_dir().join(format!("snaplite-test-{}-update", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let [current, new, old] = ["current", "new", "old"].map(|name| folder.join(name));
        let read = |file: &Path| fs::read_to_string(file).unwrap_or_default();

        fs::write(&current, "1").unwrap();
        assert!(swap(&current, &new, &old, || Ok(())).is_err(), "there is no new one");
        assert_eq!(read(&current), "1");

        fs::write(&new, "2").unwrap();
        assert!(swap(&current, &new, &old, || Err(io::Error::other("it does not start"))).is_err());
        assert_eq!([read(&current), read(&new), read(&old)], ["1", "2", ""]);

        swap(&current, &new, &old, || Ok(())).unwrap();
        assert_eq!([read(&current), read(&new), read(&old)], ["2", "", "1"]);
        fs::remove_dir_all(folder).unwrap();
    }
}
