//! SnapLite on Linux, without any toolkit: its windows by X11, which desktops on Wayland understand too, and everything else of the
//! desktop by D-Bus. Libraries for text and video belong to the desktop and are loaded when they are needed.

pub mod app;
mod appearance;
mod autostart;
mod bus;
mod clipboard;
mod crash;
mod dialog;
mod event_loop;
mod files;
mod gnome_keys;
mod hotkeys;
mod input_method;
mod kde_keys;
mod keys;
mod kwin;
mod library;
mod menu;
mod notifications;
pub mod overlay;
mod pane;
mod picture;
mod pin;
mod portal;
mod recording;
mod regions;
mod screen;
mod settings_window;
mod single_instance;
mod text;
mod tray;
mod x;

use std::io;
use std::path::PathBuf;

use snaplite_core::geometry::Point;
use snaplite_core::stamp::Moment;
use snaplite_core::text as letters;

pub use files::show as show_file;
#[cfg(test)]
pub use text::install_for_tests;
use x::x;

use crate::recording_control::RECORDER;
use crate::state;

/// The name of the app among all others, as desktops and the bus want it.
const APP_ID: &str = "io.github.nhutruong_struct.SnapLite";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What can be asked for on the command line; also of a copy that runs already. Desktops without global shortcuts for apps let the
/// user set one for a command.
const COMMANDS: [(&str, &str); 6] = [
    ("--capture", "capture an area or a window"),
    ("--screen", "capture the full screen"),
    ("--record", "record the screen, or stop recording"),
    ("--pause", "pause the recording, or go on"),
    ("--settings", "open the settings"),
    ("--exit", "exit"),
];

pub fn run() {
    crash::watch();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let first = arguments.first().map_or("", String::as_str);
    match first {
        "--version" => return println!("SnapLite {VERSION}"),
        "--help" | "-h" => {
            println!("SnapLite {VERSION}\n\nWithout anything: open SnapLite\n--autostart  open it without a window");
            return COMMANDS.iter().for_each(|(name, what)| println!("{name:<11}  {what}"));
        }
        _ => {}
    }
    let Some(engine) = text::PangoText::new() else {
        eprintln!("SnapLite needs Pango and Cairo (libpango-1.0, libpangocairo-1.0, libcairo2).");
        std::process::exit(1);
    };
    letters::install(Box::new(engine));
    if let Err(why) = x::connect() {
        crash::log(&format!("X11: {why}"));
        eprintln!("SnapLite cannot open the screen: {why}\nOn Wayland it needs XWayland.");
        std::process::exit(1);
    }
    if let Err(why) = bus::connect() {
        crash::log(&why); // no icon, no notifications and no dialogs, but shortcuts and the overlay work
    }
    match first {
        // The recorder runs as a second process of the same program, started by the one with the icon.
        RECORDER => end(recording::recorder::run()),
        crash::REPORT => return crash::report(),
        _ => {}
    }
    let silent = first == autostart::AUTOSTART;
    let command = COMMANDS.iter().map(|c| c.0).find(|&c| c == first);
    if single_instance::enter(silent, command) {
        state::read_again(); // another copy may have closed meanwhile and written them
        app::run(silent, command);
    }
    end(0)
}

/// Everything is saved by now. What is still open is left to the system: taken apart one by one, some of it would miss the rest.
fn end(code: i32) -> ! {
    x().flush();
    // SAFETY: nothing is done after it.
    unsafe { libc::_exit(code) }
}

/// The picture of the app in a size of its own, or the next larger one: 0xAARRGGBB.
fn app_icon(size: i32) -> (i32, Vec<u32>) {
    let file: &[u8] = include_bytes!("../../../assets/app.ico");
    let number = |at: usize, bytes: usize| file[at..at + bytes].iter().rev().fold(0usize, |n, &b| n << 8 | b as usize);
    let sizes = (0..number(4, 2)).map(|i| 6 + 16 * i).map(|at| (if file[at] == 0 { 256 } else { file[at] as i32 }, at));
    let at = sizes.filter(|s| s.0 >= size).min().map_or(6, |s| s.1);
    let (length, start) = (number(at + 8, 4), number(at + 12, 4));
    portal::decode_icon(&file[start..start + length]).unwrap_or_default()
}

/// Time that never jumps, in 100 ns units. All processes and the pictures of the screen have the same.
fn now() -> i64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: this clock is always there.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec * 10_000_000 + t.tv_nsec / 100
}

/// What is running here, to be started once more.
pub fn own_program() -> io::Result<PathBuf> {
    let program = std::env::current_exe()?;
    // An update has put another file in its place. The system still has the one that runs.
    Ok(if program.exists() { program } else { "/proc/self/exe".into() })
}

pub fn local_time() -> Moment {
    // SAFETY: the time is written before it is read.
    let t = unsafe {
        let (seconds, mut t) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
        libc::localtime_r(&seconds, &mut t);
        t
    };
    Moment {
        year: (t.tm_year + 1900) as u16,
        month: t.tm_mon as u8 + 1,
        day: t.tm_mday as u8,
        hour: t.tm_hour as u8,
        minute: t.tm_min as u8,
        second: t.tm_sec as u8,
    }
}

fn mouse() -> Point {
    x::mouse()
}

fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into())
}

/// The folder that a variable names, or one in the home of the user.
fn folder_named(variable: &str, otherwise: &str) -> PathBuf {
    std::env::var_os(variable).map(PathBuf::from).filter(|f| f.is_absolute()).unwrap_or_else(|| home().join(otherwise))
}

pub fn settings_folder() -> PathBuf {
    folder_named("XDG_CONFIG_HOME", ".config")
}

pub fn pictures_folder() -> PathBuf {
    user_folder("XDG_PICTURES_DIR", "Pictures")
}

pub fn videos_folder() -> PathBuf {
    user_folder("XDG_VIDEOS_DIR", "Videos")
}

/// Its name is in the language of the user, so the desktop writes down what it is.
fn user_folder(name: &str, otherwise: &str) -> PathBuf {
    let file = std::fs::read_to_string(settings_folder().join("user-dirs.dirs")).unwrap_or_default();
    user_folder_in(&file, name, &home()).unwrap_or_else(|| home().join(otherwise))
}

fn user_folder_in(file: &str, name: &str, home: &std::path::Path) -> Option<PathBuf> {
    let value = file.lines().find_map(|line| line.trim().strip_prefix(name)?.trim().strip_prefix('='))?;
    let value = value.trim().trim_matches('"');
    let folder = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => value.into(),
    };
    folder.is_absolute().then_some(folder)
}

/// Hands back memory that is not in use, before the app sits idle, possibly for hours.
fn trim_memory() {
    // SAFETY: this only concerns memory that nobody uses.
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::malloc_trim(0)
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn folders_of_the_user_are_found_whatever_they_are_called() {
        let file = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_PICTURES_DIR=\"$HOME/Hình ảnh\"\nXDG_VIDEOS_DIR=\"/data/videos\"\n";
        let find = |name| user_folder_in(file, name, Path::new("/home/someone"));
        assert_eq!(find("XDG_PICTURES_DIR"), Some("/home/someone/Hình ảnh".into()));
        assert_eq!(find("XDG_VIDEOS_DIR"), Some("/data/videos".into()));
        assert_eq!(find("XDG_MUSIC_DIR"), None);
    }

    #[test]
    fn nothing_that_users_ask_for_makes_the_program_something_else() {
        assert!(COMMANDS.iter().all(|c| ![RECORDER, crash::REPORT, autostart::AUTOSTART].contains(&c.0)));
    }

    #[test]
    fn the_icon_is_there_in_every_size() {
        for (wanted, found) in [(16, 16), (22, 24), (48, 48), (65, 256)] {
            let (size, pixels) = app_icon(wanted);
            assert_eq!((size, pixels.len()), (found, (found * found) as usize));
            assert!(pixels.iter().any(|p| p >> 24 == 255) && pixels.iter().any(|p| p >> 24 == 0));
        }
    }
}
