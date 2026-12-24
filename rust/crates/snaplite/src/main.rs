//! SnapLite: pictures and videos of the screen. What it does is in `snaplite-core`; this crate joins that to the system it runs
//! on.

#![cfg_attr(windows, windows_subsystem = "windows")]
// Until the other systems are there too.
#![cfg_attr(not(windows), allow(dead_code))]

mod export;
mod platform;
mod trace;

fn main() {
    platform::run();
}
