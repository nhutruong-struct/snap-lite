//! What each system adds. All of them have the functions of `none.rs`; README.md says what they have to do. The few below are the
//! same on most systems, and one that differs has its own instead. Places are pixels from the top left corner of the main display.

#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
#[cfg_attr(not(any(target_os = "macos", windows, target_os = "linux")), path = "none.rs")]
mod system;

use snaplite_core::geometry::Rect;

pub use system::*;

/// How many clicks on the icon in the tray do what the app does on a click there; the menu is for the right button.
#[cfg(not(target_os = "linux"))]
pub fn clicks_on_tray_icon() -> i64 {
    1
}

/// Does what a shortcut of SnapLite named so on its command line does, where the desktop keeps the keys and the user gives one to that
/// command in its settings. False where SnapLite takes its keys itself.
#[cfg(not(target_os = "linux"))]
pub fn shortcut_by_desktop(_name: &str) -> bool {
    false
}

/// When the user last allowed an app pictures of the screen, where the system asks for each recording. `None` where it does not ask.
#[cfg(not(target_os = "linux"))]
pub fn desktop_answered() -> Option<std::time::Instant> {
    None
}

/// The scene stays on top, so that nothing covers what is photographed; no window of a user does that unless the user wants it.
/// Where the desktop then lets no new window of another program come over it, and the app cannot bring one forward, the scene
/// stops staying on top before such a window is to come. Nothing to do elsewhere.
#[cfg(not(target_os = "linux"))]
pub fn let_others_come_forward() {}

/// Puts a text on the clipboard of the system, and waits until it is there: else a picture looked for next on the clipboard could be
/// one from before. It stands for the one of the system, which says nothing when the clipboard does not take it.
pub fn fill_clipboard(text: &str) -> Result<(), String> {
    system::fill_clipboard(text);
    let is_there = || (system::text_on_clipboard().as_deref() == Some(text)).then_some(());
    crate::stage::wait_for("the clipboard does not take a text", crate::stage::seconds(3.0), is_there)
}

/// The rows from the first to the last one in which two pictures of the same size differ, if they do: what the scene paints again.
#[cfg(any(windows, target_os = "linux"))]
fn changed_rows(before: &[u32], now: &[u32], width: usize) -> Option<(usize, usize)> {
    let differs = |y: &usize| before[y * width..(y + 1) * width] != now[y * width..(y + 1) * width];
    let rows = now.len() / width.max(1);
    let top = (0..rows).find(differs)?;
    let bottom = (0..rows).rev().find(differs)?;
    Some((top, bottom + 1))
}

/// A display.
#[derive(Clone, Copy, Debug)]
pub struct Display {
    pub bounds: Rect,
    /// Without the taskbar, the menu bar or the Dock.
    pub work: Rect,
    /// 2 for 200 %.
    pub scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

/// What a process has used so far, and has now.
#[derive(Clone, Copy, Debug)]
pub struct Usage {
    pub cpu_seconds: f64,
    /// In bytes, only its own.
    pub memory: u64,
}
