//! A shortcut to SnapLite on the desktop: a link to the app, which Finder shows with the icon of the app and opens like it.

use std::path::{Path, PathBuf};
use std::{fs, io};

use super::{autostart, in_home};
use crate::error_log;

fn place() -> PathBuf {
    in_home("Desktop").join("SnapLite")
}

/// Whether there is one, or `None` where there cannot be: a program that is not in an app has nothing to link to, and an app that was
/// downloaded and never moved runs from a place that macOS makes up anew each time.
pub fn state() -> Option<bool> {
    is_app(&autostart::program()).then(|| is_link(&place()))
}

fn is_app(program: &Path) -> bool {
    program.extension().is_some_and(|e| e == "app") && !program.components().any(|c| c.as_os_str() == "AppTranslocation")
}

/// Looks at the link itself: where it leads may be gone.
fn is_link(place: &Path) -> bool {
    fs::symlink_metadata(place).is_ok_and(|m| m.is_symlink())
}

pub fn set(on: bool) {
    let place = place();
    if let Err(e) = if on { link(&autostart::program(), &place) } else { unlink(&place) } {
        error_log::log(&format!("{}: {e}", place.display()));
    }
}

/// Something else with this name is not SnapLite's to replace.
fn link(program: &Path, place: &Path) -> io::Result<()> {
    unlink(place)?;
    std::os::unix::fs::symlink(program, place)
}

fn unlink(place: &Path) -> io::Result<()> {
    if is_link(place) { fs::remove_file(place) } else { Ok(()) }
}

/// The app may have been moved since. This happens at every start, so it must not touch the desktop, and make macOS ask the user about
/// that, unless there is something to do.
pub fn refresh() {
    let program = autostart::program();
    if is_app(&program) && is_link(&place()) && fs::read_link(place()).is_ok_and(|to| to != program) {
        set(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_app_in_its_own_place_can_be_linked_to() {
        assert!(is_app(Path::new("/Applications/SnapLite.app")));
        assert!(!is_app(Path::new("/work/target/debug")));
        assert!(!is_app(Path::new("/private/var/folders/x/T/AppTranslocation/1-2/d/SnapLite.app")));
    }

    #[test]
    fn a_link_comes_and_goes_and_nothing_else_is_touched() {
        let folder = std::env::temp_dir().join(format!("snaplite-link-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let place = folder.join("SnapLite");
        link(Path::new("/Applications/Old.app"), &place).unwrap();
        link(Path::new("/Applications/SnapLite.app"), &place).unwrap();
        assert!(is_link(&place) && fs::read_link(&place).unwrap() == Path::new("/Applications/SnapLite.app"));
        unlink(&place).unwrap();
        assert!(!is_link(&place));
        fs::write(&place, "of the user").unwrap();
        assert!(link(Path::new("/Applications/SnapLite.app"), &place).is_err());
        unlink(&place).unwrap();
        assert_eq!(fs::read_to_string(&place).unwrap(), "of the user");
        fs::remove_dir_all(folder).unwrap();
    }
}
