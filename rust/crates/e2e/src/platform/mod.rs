//! What each system adds. All of them have the same functions; README.md says what they have to do. Places are pixels from the top
//! left corner of the main display.

#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(any(target_os = "macos", windows)), path = "none.rs")]
mod system;

use snaplite_core::geometry::Rect;

pub use system::*;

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
