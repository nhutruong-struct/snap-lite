//! Whether SnapLite starts with the desktop: by a small file in a folder that every desktop looks into.

use std::fs;
use std::io;
use std::path::PathBuf;

use super::{APP_ID, crash, settings_folder};

/// What it is started with then.
pub const AUTOSTART: &str = "--autostart";

fn file() -> PathBuf {
    settings_folder().join("autostart").join(format!("{APP_ID}.desktop"))
}

pub fn is_on() -> bool {
    fs::read_to_string(file()).is_ok_and(|text| !text.lines().any(|l| l.trim() == "Hidden=true"))
}

pub fn set(on: bool) {
    let done = if on { write() } else { remove() };
    if let Err(e) = done {
        crash::log(&format!("{}: {e}", file().display()));
    }
}

fn remove() -> io::Result<()> {
    match fs::remove_file(file()) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The program may have been moved since.
pub fn refresh() {
    if is_on() && fs::read_to_string(file()).is_ok_and(|text| text != entry_that_starts_it()) {
        set(true);
    }
}

pub fn program() -> PathBuf {
    // An AppImage runs from a folder that is gone afterwards; it says where its file is.
    let image = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file());
    image.or_else(|| std::env::current_exe().ok().map(updated)).unwrap_or_else(|| "snaplite".into())
}

/// When an update has replaced a running program, the system adds a word to the name of the old file.
fn updated(program: PathBuf) -> PathBuf {
    let new = program.to_str().and_then(|p| p.strip_suffix(" (deleted)")).map(PathBuf::from);
    new.filter(|p| p.exists()).unwrap_or(program)
}

fn write() -> io::Result<()> {
    let file = file();
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, entry_that_starts_it())
}

fn entry_that_starts_it() -> String {
    content(&program(), AUTOSTART, APP_ID) + "X-GNOME-Autostart-enabled=true\n"
}

/// What tells a desktop of a program.
pub fn content(program: &std::path::Path, arguments: &str, icon: &str) -> String {
    // Characters with a meaning there, first for the line and then for the file.
    let quoted = program.to_string_lossy().chars().fold(String::new(), |mut all, c| {
        match c {
            '"' | '`' | '$' => all.push_str("\\\\"),
            '\\' => all.push_str("\\\\\\"),
            '%' => all.push('%'),
            _ => {}
        }
        all.push(c);
        all
    });
    format!("[Desktop Entry]\nType=Application\nName=SnapLite\nExec=\"{quoted}\" {arguments}\nIcon={icon}\nTerminal=false\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn after_an_update_the_new_program_is_meant() {
        let new = std::env::current_exe().unwrap();
        assert_eq!(updated(format!("{} (deleted)", new.display()).into()), new);
        assert_eq!(updated(new.clone()), new);
        assert_eq!(updated("/gone/snaplite (deleted)".into()), Path::new("/gone/snaplite (deleted)"));
    }

    #[test]
    fn the_path_of_the_program_may_have_any_characters() {
        assert!(
            content(Path::new("/opt/Snap Lite/snaplite"), AUTOSTART, APP_ID).contains("\nExec=\"/opt/Snap Lite/snaplite\" --autostart\n")
        );
        assert!(content(Path::new("/a$b%c"), "", APP_ID).contains("\nExec=\"/a\\\\$b%%c\" "));
    }
}
