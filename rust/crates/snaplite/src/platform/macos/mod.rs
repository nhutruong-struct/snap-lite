//! SnapLite on macOS: windows by AppKit, pictures by ScreenCaptureKit, letters by CoreText. It has to run as an app with a signature,
//! see tools/macos/run.sh: macOS gives its permissions to those.

pub mod app;
mod appearance;
mod autostart;
mod clipboard;
mod crash;
mod desktop_shortcut;
mod dialog;
mod event_loop;
mod files;
mod frames;
mod hotkeys;
mod keys;
mod menu;
mod notifications;
pub mod overlay;
mod pane;
mod permission;
mod picture;
mod pin;
mod recording;
mod regions;
pub mod replace;
mod screen;
pub mod scroll_capture;
mod settings_window;
mod single_instance;
mod sound;
mod text;
mod toast;
mod tray;
mod view;

use std::io;
use std::path::PathBuf;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use snaplite_core::stamp::Moment;
use snaplite_core::text as letters;

pub use files::{open_page, show as show_file};
#[cfg(test)]
pub use text::install_for_tests;

use crate::recording_control::RECORDER;
use crate::{state, update};

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn run() {
    crash::watch();
    let first = std::env::args().nth(1).unwrap_or_default();
    if first == "--version" {
        return println!("SnapLite {VERSION}");
    }
    letters::install(Box::new(text::CoreText));
    match first.as_str() {
        // The recorder runs as a second process of the same program, started by the one with the icon.
        RECORDER => recording::recorder::run(),
        crash::REPORT => crash::report(),
        _ => {
            update::finish();
            if single_instance::enter() {
                state::read_again(); // another copy may have closed meanwhile and written them
                app::run();
            }
        }
    }
}

/// Without a place in the Dock and a menu bar of its own, also when it is not started as an app.
fn be_in_the_background() {
    NSApplication::sharedApplication(main_thread()).setActivationPolicy(NSApplicationActivationPolicy::Accessory);
}

/// Gives the keyboard to the windows of SnapLite. The newer `activate` only asks, and macOS refuses it to an app that lives in the menu
/// bar, even right after a click on its menu: the window came to the front, but what was typed went to the app behind it.
#[expect(deprecated, reason = "what replaces it does not work here")]
pub fn be_the_active_app() {
    NSApplication::sharedApplication(main_thread()).activateIgnoringOtherApps(true);
}

/// Hands back memory that is not in use, before the app sits idle, possibly for hours.
fn trim_memory() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    // SAFETY: this only concerns memory that nobody uses.
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
}

/// Everything of AppKit belongs to the main thread, and so does everything that asks for this.
fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("windows belong to the main thread")
}

/// Time that never jumps, in 100 ns units. ScreenCaptureKit has the same for its pictures; unlike `CLOCK_MONOTONIC` it stands still
/// while the Mac sleeps.
fn now() -> i64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: this clock is always there.
    unsafe { libc::clock_gettime(libc::CLOCK_UPTIME_RAW, &mut t) };
    t.tv_sec * 10_000_000 + t.tv_nsec / 100
}

/// What is running here, to be started once more.
pub fn own_program() -> io::Result<PathBuf> {
    std::env::current_exe()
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

/// These have the same names in every language; only Finder shows others.
fn in_home(folder: &str) -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| "/".into()).join(folder)
}

pub fn settings_folder() -> PathBuf {
    in_home("Library/Application Support")
}

pub fn pictures_folder() -> PathBuf {
    in_home("Pictures")
}

pub fn videos_folder() -> PathBuf {
    in_home("Movies")
}
