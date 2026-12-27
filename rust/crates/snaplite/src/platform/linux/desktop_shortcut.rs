//! A shortcut to SnapLite on the desktop: a small file that the desktop shows with an icon, and that starts the program.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{fs, io};

use super::{APP_ID, autostart, crash, home, settings_folder, user_folder};
use crate::app_icon;

/// The desktops that show what is in the folder of the desktop. GNOME itself does not; the one of Ubuntu does.
const SHOWING: [&str; 9] = ["KDE", "XFCE", "X-Cinnamon", "MATE", "LXQt", "LXDE", "Unity", "ubuntu", "Deepin"];

/// Whether there is one, or `None` where nobody would see it.
pub fn state() -> Option<bool> {
    let names = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    // Without a folder of its own the desktop is said to be the home of the user.
    let is_shown = shows_files(&names) && folder().is_dir() && folder().components().ne(home().components());
    is_shown.then(|| file().is_file())
}

fn shows_files(names: &str) -> bool {
    names.split(':').any(|name| SHOWING.iter().any(|s| s.eq_ignore_ascii_case(name)))
}

fn folder() -> PathBuf {
    user_folder("XDG_DESKTOP_DIR", "Desktop")
}

fn file() -> PathBuf {
    folder().join(format!("{APP_ID}.desktop"))
}

/// Nothing is installed, so no list of icons has the one of SnapLite.
fn icon() -> PathBuf {
    settings_folder().join("SnapLite").join("icon.png")
}

pub fn set(on: bool) {
    let done = if on { write(&file(), &icon()) } else { fs::remove_file(file()).and_then(|()| fs::remove_file(icon())) };
    match done {
        Err(e) if e.kind() != io::ErrorKind::NotFound => crash::log(&format!("{}: {e}", file().display())),
        _ if on => trust(&file()),
        _ => {}
    }
}

/// The program may have been moved since.
pub fn refresh() {
    if fs::read_to_string(file()).is_ok_and(|text| text != content(&icon())) {
        set(true);
    }
}

fn content(icon: &Path) -> String {
    autostart::content(&autostart::program(), "", &icon.to_string_lossy())
}

fn write(file: &Path, icon: &Path) -> io::Result<()> {
    if let Some(folder) = icon.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(icon, app_icon::file_of(256))?;
    fs::write(file, content(icon))?;
    // Else it is opened as a text.
    fs::set_permissions(file, fs::Permissions::from_mode(0o755))
}

/// Ubuntu and Cinnamon start only what the user has allowed, and that was done just now in the settings.
fn trust(file: &Path) {
    let mut gio = Command::new("gio");
    gio.args(["set", "-t", "string"]).arg(file).args(["metadata::trusted", "true"]);
    if let Ok(mut child) = gio.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        // Waited for on the side, or it would stay behind as a dead process.
        let _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(move || child.wait());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_desktops_with_icons_have_a_shortcut() {
        for (names, expected) in [("ubuntu:GNOME", true), ("GNOME", false), ("KDE", true), ("sway", false), ("", false), ("XFCE", true)] {
            assert_eq!(shows_files(names), expected, "{names}");
        }
    }

    #[test]
    fn the_file_can_be_started_and_has_its_icon() {
        let folder = std::env::temp_dir().join(format!("snaplite-shortcut-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (file, icon) = (folder.join("a.desktop"), folder.join("icons").join("icon.png"));
        write(&file, &icon).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(fs::read_to_string(&file).unwrap().contains(&format!("\nIcon={}\n", icon.display())));
        assert!(app_icon::decode(&fs::read(&icon).unwrap()).is_some());
        fs::remove_dir_all(folder).unwrap();
    }
}
