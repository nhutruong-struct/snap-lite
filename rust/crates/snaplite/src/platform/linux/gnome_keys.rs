//! Shortcuts where GNOME gives apps none, which it did not do on Wayland before version 48. It has a list of commands with keys that
//! the user fills in its settings. SnapLite enters itself there if the user wants that, in place of the keys that GNOME has for its own
//! screenshots, and gives those back afterwards.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;

use snaplite_core::app::hotkey::Hotkey;

use super::hotkeys::Shortcut;
use super::{autostart, crash, keys};
use crate::state;

const COMMANDS: [&str; 2] = ["org.gnome.settings-daemon.plugins.media-keys", "custom-keybindings"];
const COMMAND: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const FOLDER: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/snaplite-";
/// What GNOME takes pictures and videos with.
const ITS_OWN: &str = "org.gnome.shell.keybindings";
const ITS_KEYS: [&str; 4] = ["show-screenshot-ui", "screenshot", "screenshot-window", "show-screen-recording-ui"];

thread_local! {
    static IS_LISTED: Cell<Option<bool>> = const { Cell::new(None) };
}

fn gsettings(arguments: &[&str]) -> Result<String, String> {
    let output = Command::new("gsettings").args(arguments).stdin(Stdio::null()).output().map_err(|e| format!("gsettings: {e}"))?;
    if !output.status.success() {
        return Err(format!("gsettings {}: {}", arguments.join(" "), String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Whether this is a desktop with such a list.
pub fn has_list() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|all| all.split(':').any(|d| d.eq_ignore_ascii_case("GNOME")))
}

pub fn are_listed() -> bool {
    IS_LISTED.get().unwrap_or_else(|| {
        let is_listed = has_list() && gsettings(&["get", COMMANDS[0], COMMANDS[1]]).is_ok_and(|all| all.contains(FOLDER));
        IS_LISTED.set(Some(is_listed));
        is_listed
    })
}

/// Enters them, or changes what was entered. That takes a while, and nothing waits for it.
pub fn list(wanted: [(Shortcut, Hotkey); 4]) {
    IS_LISTED.set(Some(true));
    let entries = wanted.into_iter().filter_map(|(shortcut, hotkey)| Some((shortcut.name(), shortcut.about(), accelerator(hotkey)?)));
    let entries: Vec<(&str, &str, String)> = entries.collect();
    in_turn(move || enter(&entries));
}

pub fn remove() {
    IS_LISTED.set(Some(false));
    in_turn(|| {
        set_list(&[])?;
        give_back()
    });
}

fn in_turn(work: impl FnOnce() -> Result<(), String> + Send + 'static) {
    static TURN: Mutex<()> = Mutex::new(());
    let _ = thread::Builder::new().name("Shortcuts".into()).spawn(move || {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Err(why) = work() {
            crash::log(&why);
        }
    });
}

fn enter(entries: &[(&str, &str, String)]) -> Result<(), String> {
    let program = autostart::program().to_string_lossy().replace('\\', r"\\").replace('"', "\\\"").replace('$', r"\$").replace('`', r"\`");
    give_back()?;
    make_free(entries)?;
    let mut paths = Vec::new();
    for (name, about, keys) in entries {
        let path = format!("{FOLDER}{name}/");
        let place = format!("{COMMAND}:{path}");
        let command = format!("\"{program}\" --{name}");
        for (key, value) in [("name", &format!("SnapLite: {about}")), ("command", &command), ("binding", keys)] {
            gsettings(&["set", &place, key, &quoted(value)])?;
        }
        paths.push(path);
    }
    set_list(&paths) // last, because that is when GNOME reads them
}

/// Those of others stay as they are.
fn set_list(paths: &[String]) -> Result<(), String> {
    let before = texts(&gsettings(&["get", COMMANDS[0], COMMANDS[1]])?);
    let others = before.iter().filter(|p| !p.starts_with(FOLDER));
    let all: Vec<String> = others.chain(paths).map(|p| quoted(p)).collect();
    gsettings(&["set", COMMANDS[0], COMMANDS[1], &format!("[{}]", all.join(", "))])?;
    for gone in before.iter().filter(|p| p.starts_with(FOLDER) && !paths.contains(p)) {
        gsettings(&["reset-recursively", &format!("{COMMAND}:{gone}")])?;
    }
    Ok(())
}

/// What GNOME had for its own screenshots, one in a line.
fn memory() -> PathBuf {
    state::folder().join("gnome-keys")
}

fn make_free(entries: &[(&str, &str, String)]) -> Result<(), String> {
    let mut changed = String::new();
    for key in ITS_KEYS {
        // Not every version has all of them.
        let Ok(before) = gsettings(&["get", ITS_OWN, key]) else { continue };
        let all = texts(&before);
        let is_wanted = |keys: &String| entries.iter().any(|e| parts(&e.2) == parts(keys));
        let left: Vec<String> = all.iter().filter(|k| !is_wanted(k)).map(|k| quoted(k)).collect();
        if left.len() < all.len() {
            changed += &format!("{key}={before}\n");
            fs::write(memory(), &changed).map_err(|e| format!("{}: {e}", memory().display()))?;
            gsettings(&["set", ITS_OWN, key, &format!("[{}]", left.join(", "))])?;
        }
    }
    Ok(())
}

fn give_back() -> Result<(), String> {
    let Ok(remembered) = fs::read_to_string(memory()) else { return Ok(()) };
    for (key, value) in remembered.lines().filter_map(|l| l.split_once('=')) {
        gsettings(&["set", ITS_OWN, key, value])?;
    }
    fs::remove_file(memory()).map_err(|e| format!("{}: {e}", memory().display()))
}

/// As GNOME writes it.
fn accelerator(hotkey: Hotkey) -> Option<String> {
    let m = hotkey.modifiers;
    let held = [(m.ctrl, "<Control>"), (m.shift, "<Shift>"), (m.alt, "<Alt>"), (m.win, "<Super>")];
    let held: String = held.iter().filter(|h| h.0).map(|h| h.1).collect();
    Some(held + &keys::name_of(hotkey.key?))
}

/// The keys of it. The same ones can be written in several ways.
fn parts(accelerator: &str) -> BTreeSet<String> {
    let names = accelerator.to_lowercase().replace('<', "").replace('>', " ");
    names.split_whitespace().map(|name| if matches!(name, "ctrl" | "primary") { "control" } else { name }.to_owned()).collect()
}

/// The texts in a list as gsettings prints it, such as `['a', 'b']` or `@as []`.
fn texts(list: &str) -> Vec<String> {
    let (mut all, mut letters) = (Vec::new(), list.chars());
    while let Some(mark) = letters.by_ref().find(|c| matches!(c, '\'' | '"')) {
        let mut text = String::new();
        while let Some(c) = letters.next().filter(|&c| c != mark) {
            text.extend(if c == '\\' { letters.next() } else { Some(c) });
        }
        all.push(text);
    }
    all
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\\', r"\\").replace('\'', r"\'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_read_as_they_are_written() {
        assert!(texts("@as []").is_empty());
        let all = ["/a/b/", "it's", r"back\slash"];
        let written: Vec<String> = all.iter().map(|t| quoted(t)).collect();
        assert_eq!(texts(&format!("[{}]", written.join(", "))), all);
        assert_eq!(texts("[\"it's\", 'b']"), ["it's", "b"]);
    }

    #[test]
    fn the_same_keys_are_the_same_however_they_are_written() {
        assert_eq!(parts("<Shift><Ctrl>Print"), parts("<Control><Shift>print"));
        assert_eq!(parts("<Primary>r"), parts("<Control>R"));
        assert_ne!(parts("Print"), parts("<Alt>Print"));
        let hotkey = Hotkey::parse("Ctrl+PrtSc").unwrap();
        assert_eq!(accelerator(hotkey).as_deref(), Some("<Control>Print"));
        assert_eq!(accelerator(Hotkey::default()), None);
    }
}
