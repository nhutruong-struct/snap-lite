//! What each system does in its own way. All of them have the same few things for the rest of the app.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

#[cfg(test)]
pub use system::install_for_tests;
pub use system::{
    app, local_time, open_page, overlay, own_program, pictures_folder, replace, run, scroll_capture, settings_folder, show_file,
    videos_folder,
};
