//! For a system that nobody has written yet: it compiles, and says so. To add one, copy this file to a file named after the system,
//! name it in `mod.rs`, and fill in one function after the other; README.md has the order and what bites. `macos.rs`, `windows.rs`
//! and `linux.rs` are complete examples.

use std::path::{Path, PathBuf};
use std::process::{Child, exit};

use snaplite_core::app::hotkey::Modifiers;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Key;
use snaplite_core::pixels::Bitmap;

use super::{Button, Display, Usage};
use crate::feature::Feature;

const NOTHING_HERE: &str = "nobody has written platform/ for this system yet, see rust/crates/e2e/README.md";

// ---- before a run

/// What is in the way: a locked screen, a missing permission, another SnapLite that runs. Nothing is tried if there is something.
pub fn problems() -> Vec<String> {
    vec![NOTHING_HERE.into()]
}

/// Whether some app listens to the microphone, as in a call.
pub fn is_microphone_used() -> bool {
    false
}

/// For how long nobody has touched the mouse or the keyboard.
pub fn quiet_seconds() -> f64 {
    0.0
}

/// Why this system or computer does not have a feature; `None` if it has it. Never because something is broken.
pub fn missing(_: Feature) -> Option<&'static str> {
    None
}

/// Builds the app as users get it, and returns what [`start`] wants.
pub fn build() -> Result<PathBuf, String> {
    Err(NOTHING_HERE.into())
}

// ---- the app

/// Where the app that is started with this folder looks for its settings. Never those of the user.
pub fn settings_file(folder: &Path) -> PathBuf {
    folder.join("settings.ini")
}

/// Where a shortcut to the app is on the desktop when it was started with this folder.
pub fn desktop_shortcut(folder: &Path) -> PathBuf {
    folder.join("Desktop/SnapLite")
}

/// Starts the app so that everything it keeps is in `folder`, and returns its process. `trace` is for SNAPLITE_TRACE.
pub fn start(_app: &Path, _folder: &Path, _trace: &Path) -> Result<u32, String> {
    Err(NOTHING_HERE.into())
}

/// Opens the app once more, as a user does who does not see that it runs. With the folder of the first start.
pub fn start_again(_app: &Path) {}

pub fn is_running(_process: u32) -> bool {
    false
}

/// As the system closes an app, for example when the user logs out.
pub fn ask_to_close(_process: u32) {}

/// Only ever for processes of the app that [`start`] started.
pub fn kill(_process: u32) {}

/// The process that records for the app.
pub fn recorder_of(_process: u32) -> Option<u32> {
    None
}

pub fn usage(_process: u32) -> Option<Usage> {
    None
}

// ---- the screen

/// The main one first. Its top left corner is 0,0, and all places are counted in its pixels.
pub fn displays() -> Vec<Display> {
    Vec::new()
}

/// What can be seen of the windows of a process, from front to back; without the icon in the taskbar and tooltips.
pub fn windows(_process: u32) -> Vec<Rect> {
    Vec::new()
}

/// The title of the window that has the keys.
pub fn front_title() -> String {
    String::new()
}

/// Closes the window whose title [`front_title`] gave.
pub fn close_front_window() {}

/// A picture of the screen as a PNG file in sRGB, made without SnapLite.
pub fn photograph(_area: Rect, _file: &Path) -> Result<(), String> {
    Err(NOTHING_HERE.into())
}

// ---- mouse and keyboard, on the way that those of a user take

pub fn mouse() -> Point {
    Point::default()
}

/// Moves the mouse there at once; dragging, if a button is down.
pub fn move_mouse(_to: Point) {}

/// Presses or releases a button where the mouse is. `clicks` is 2 for the second one of a double click.
pub fn press_mouse(_button: Button, _down: bool, _clicks: i64) {}

/// More than zero is up.
pub fn turn_wheel(_steps: i32, _held: Modifiers) {}

/// Presses and releases a key with others held down. Shortcuts of the whole system have to work with it.
pub fn press_key(_key: Key, _held: Modifiers) {}

/// Types any letters, also those that the keyboard does not have.
pub fn type_text(_text: &str) {}

/// The middle of the icon in the taskbar or the menu bar.
pub fn tray_icon(_process: u32) -> Option<Point> {
    None
}

// ---- the clipboard

/// What the user had on it, in all its forms.
pub struct Clipboard;

impl Clipboard {
    pub fn keep() -> Self {
        Self
    }

    pub fn restore(self) {}
}

/// Puts a text on it, in place of all that was there.
pub fn fill_clipboard(_text: &str) {}

pub fn text_on_clipboard() -> Option<String> {
    None
}

/// The picture on it as a PNG file.
/// The same as other programs get it that ask for a picture that may be transparent.
pub fn png_on_clipboard() -> Option<Vec<u8>> {
    None
}

pub fn picture_on_clipboard() -> Option<Vec<u8>> {
    None
}

// ---- sound and the scene

/// Plays a WAV file.
pub fn play(_file: &Path) -> Result<Child, String> {
    Err(NOTHING_HERE.into())
}

/// Records the whole screen until it is killed, with another program than SnapLite. For `Feature::OtherRecorder`.
pub fn record_beside(_file: &Path) -> Result<Child, String> {
    Err(NOTHING_HERE.into())
}

/// Shows a window without a frame in front of all others, whose pixels are those of the screen, and which does not take the keys.
/// `paint` always gets the same picture, 60 times a second, and the number of the frame. `part` is the place in it of a control that
/// cannot be seen, but that programs for people who cannot see the screen are told about. Never returns.
pub fn show_scene(_area: Rect, _part: Rect, _is_round: bool, _paint: fn(&mut Bitmap, u32)) {
    exit(2)
}
