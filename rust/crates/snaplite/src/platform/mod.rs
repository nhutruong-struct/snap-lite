//! What each system does in its own way.

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::run;

#[cfg(not(windows))]
pub fn run() {
    eprintln!("SnapLite does not run on this system yet.");
}
