//! Videos and GIFs of the screen. The app that waits beside the clock only starts a recorder, a second process of the same exe, and
//! talks to it: nothing of video is in its memory, and if a driver of the graphics card takes the recorder down, the app is still
//! there to say so.

mod audio;
mod clicks;
pub mod control;
pub mod countdown;
mod discard;
mod frame_painter;
mod gpu;
mod handles;
mod mp4;
pub mod recorder;
mod screen_source;
mod session;
#[cfg(test)]
mod tests;
mod tip;

use snaplite_core::geometry::Point;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WindowFromPoint};
use windows::core::{PCWSTR, w};

use super::appearance;

/// The argument that makes the exe a recorder.
pub const RECORDER: &str = "--record";
/// The window with the bar, by which other copies of the app see that something is recorded.
pub const BAR_CLASS: PCWSTR = w!("SnapLite.Recorder");

/// For windows shown on the screen but left out of every capture, including the recording itself; versions of Windows before 10 2004
/// cannot do this. Rounds their corners too, where Windows does that.
fn keep_out_of_captures(hwnd: HWND) {
    let _ = unsafe { SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) };
    appearance::set_attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
}

/// A point of the screen as seen from the top left corner of a window.
fn place_in(hwnd: HWND, p: Point) -> Point {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut r) };
    Point::new(p.x - r.left, p.y - r.top)
}

/// Whether nothing else covers a window at a point of the screen.
fn is_over(hwnd: HWND, p: Point) -> bool {
    unsafe { WindowFromPoint(POINT { x: p.x, y: p.y }) == hwnd }
}
