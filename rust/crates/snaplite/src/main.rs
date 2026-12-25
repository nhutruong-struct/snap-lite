//! SnapLite: pictures and videos of the screen. What it does is in `snaplite-core`; this crate joins that to the system it runs
//! on.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "linux"))]
mod error_log;
#[cfg(any(windows, target_os = "linux"))]
mod export;
#[cfg(any(windows, target_os = "linux"))]
mod platform;
#[cfg(any(windows, target_os = "linux"))]
mod recording_control;
#[cfg(any(windows, target_os = "linux"))]
mod regions;
#[cfg(any(windows, target_os = "linux"))]
mod settings_layout;
#[cfg(target_os = "linux")]
mod settings_view;
#[cfg(any(windows, target_os = "linux"))]
mod state;
#[cfg(any(windows, target_os = "linux"))]
mod trace;

#[cfg(any(windows, target_os = "linux"))]
fn main() {
    platform::run();
}

// Until macOS is there too.
#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    eprintln!("SnapLite does not run on this system yet.");
}
