//! Puts a newer SnapLite in the place of this one. It comes as a disk image, and only an app that is signed by the same developer and
//! was checked by Apple gets there, whatever the place it was loaded from says.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::update::{Installed, arguments, run, swap};

/// What the signature has to say.
const SIGNED: &str =
    r#"anchor apple generic and identifier "io.github.nhutruong-struct.SnapLite" and certificate leaf[subject.OU] = "M3VN6CVQ3G""#;
/// A "Developer ID", which is for apps outside of the App Store, and the check by Apple. What is built to try it here has neither.
const RELEASED: &str = " and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and notarized";
const APP: &str = "SnapLite.app";
/// Longer than SnapLite takes to end.
const END_MS: u64 = 20_000;
const STEP_MS: u64 = 50;

/// The new app, where it can be moved from.
pub struct Ready(PathBuf);

/// The app that is running, if it can be replaced.
fn own_app() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let app = program.ancestors().nth(3)?;
    // An app that was opened right where it was downloaded runs from a copy that cannot be changed, and whose place nobody knows.
    let is_copy = app.components().any(|c| c.as_os_str() == "AppTranslocation");
    (app.extension().is_some_and(|e| e == "app") && !is_copy).then(|| app.to_owned())
}

/// Beside the app, because things can be moved only within a volume. The dot hides it in Finder.
fn workplace() -> Option<PathBuf> {
    Some(own_app()?.with_file_name(".SnapLite-update"))
}

fn new_workplace() -> io::Result<PathBuf> {
    let folder = workplace().ok_or(io::ErrorKind::Unsupported)?;
    clean_up(); // from an update that was cut short
    fs::create_dir(&folder)?;
    Ok(folder)
}

pub fn file_name(version: &str) -> Option<String> {
    let can_write = new_workplace().is_ok();
    clean_up();
    (can_write && cfg!(target_arch = "aarch64")).then(|| format!("SnapLite-{version}-macos-arm64.dmg"))
}

pub fn place_for(name: &str) -> io::Result<PathBuf> {
    Ok(new_workplace()?.join(name))
}

pub fn curl() -> PathBuf {
    "/usr/bin/curl".into()
}

pub fn without_window(program: &mut Command) -> &mut Command {
    program
}

pub fn make_ready(image: &Path, version: &str) -> io::Result<Ready> {
    let folder = image.parent().ok_or(io::ErrorKind::NotFound)?;
    let (disk, app) = (folder.join("disk"), folder.join(APP));
    fs::create_dir(&disk)?;
    run(Command::new("/usr/bin/hdiutil")
        .args(["attach", "-quiet", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"])
        .arg(&disk)
        .arg(image))?;
    let copied = run(Command::new("/usr/bin/ditto").arg(disk.join(APP)).arg(&app));
    let detached = run(Command::new("/usr/bin/hdiutil").args(["detach", "-quiet", "-force"]).arg(&disk));
    copied.and(detached)?;
    // The copy is what is looked at, because it is what will run.
    let wanted = format!("-R={SIGNED}{}", if cfg!(debug_assertions) { "" } else { RELEASED });
    run(Command::new("/usr/bin/codesign").args(["--verify", "--strict", "--deep", &wanted]).arg(&app))?;
    // An older one is signed as well.
    let about = app.join("Contents/Info.plist");
    let said = run(Command::new("/usr/bin/plutil").args(["-extract", "CFBundleShortVersionString", "raw"]).arg(about))?;
    let said = String::from_utf8_lossy(&said.stdout).trim().to_owned();
    if said == version { Ok(Ready(app)) } else { Err(io::Error::other(format!("it is version {said}"))) }
}

pub fn install(new: Ready) -> io::Result<Installed> {
    let app = own_app().ok_or(io::ErrorKind::Unsupported)?;
    let old = new.0.with_file_name("old.app");
    swap(&app, &new.0, &old, || run(Command::new("/usr/bin/open").arg("-n").arg(&app).arg("--args").args(arguments())).map(|_| ()))?;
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

/// Removes the old app, and what else an update has left.
pub fn clean_up() {
    let Some(folder) = workplace().filter(|f| f.exists()) else { return };
    let disk = folder.join("disk");
    if fs::read_dir(&disk).is_ok_and(|mut inside| inside.next().is_some()) {
        let _ = run(Command::new("/usr/bin/hdiutil").args(["detach", "-quiet", "-force"]).arg(&disk));
    }
    let _ = fs::remove_dir_all(folder);
}
