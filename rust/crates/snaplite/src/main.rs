//! SnapLite: pictures and videos of the screen. What it does is in `snaplite-core`; this crate joins that to the system it runs
//! on.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod app_icon;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod error_log;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod export;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod intro_video;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod platform;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod recording_control;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod regions;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod scrolling;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod settings_layout;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod settings_view;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod state;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod trace;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod update;

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn main() {
    platform::run();
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn main() {
    eprintln!("SnapLite does not run on this system.");
}
