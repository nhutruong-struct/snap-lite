//! Shows the countdown over the area to capture. Clicks go through it, so the user can still arrange what is below, and it is left
//! out of the video like the bar. It closes by itself.

use std::cell::{Cell, RefCell};

use snaplite_core::geometry::Rect;
use snaplite_core::overlay::Monitor;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::countdown;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, HICON, LWA_ALPHA, SW_SHOWNOACTIVATE, SetLayeredWindowAttributes, SetTimer, ShowWindow, WM_ERASEBKGND,
    WM_PAINT, WM_TIMER, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};
use windows::core::{PCWSTR, w};

use super::super::dib::Dib;
use super::super::{crash, create_window, now, register_class};
use super::keep_out_of_captures;

const CLASS: PCWSTR = w!("SnapLite.Countdown");
const TICK: usize = 1;
/// Gone this long before the first frame, for Windows versions that cannot leave a window out of a capture.
const EARLY: i64 = SECOND / 10;

struct Face {
    from: i64,
    to: i64,
    scale: f32,
    picture: Dib,
}

thread_local! {
    static HANDLE: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static FACE: RefCell<Option<Face>> = const { RefCell::new(None) };
}

/// Counts from one moment of [`now`] to another. `area` and the monitor are in screen coordinates.
pub fn show(area: Rect, monitor: &Monitor, from: i64, to: i64) {
    close();
    if to - from <= EARLY {
        return;
    }
    let (scale, size) = (monitor.scale, countdown::size_of(monitor.scale));
    register_class(CLASS, window_proc, HICON::default());
    let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
    // Without the window, the bar still says that recording is coming.
    let Some(picture) = Dib::new(size, size) else { return };
    let Ok(hwnd) = create_window(CLASS, "SnapLite", style, countdown::place(area, monitor.bounds, scale)) else { return };
    FACE.set(Some(Face { from, to, scale, picture }));
    HANDLE.set(hwnd);
    keep_out_of_captures(hwnd);
    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 232, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), TICK, 33, None);
    }
}

pub fn close() {
    let hwnd = HANDLE.replace(HWND::default());
    if !hwnd.is_invalid() {
        let _ = unsafe { DestroyWindow(hwnd) };
        FACE.set(None);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        _ if crash::is_broken() => {}
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER => {
            if FACE.with_borrow(|f| f.as_ref().is_none_or(|f| f.to - now() <= EARLY)) {
                close();
            } else {
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            return LRESULT(0);
        }
        WM_PAINT => {
            paint(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn paint(hwnd: HWND) {
    let mut about = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut about) };
    FACE.with_borrow_mut(|face| {
        if let Some(face) = face {
            let left = (face.to - now()).max(1);
            face.picture.finish();
            let part = left as f32 / (face.to - face.from) as f32;
            countdown::paint(&mut face.picture.bitmap.surface(), countdown::number_for(left), part, face.scale);
            face.picture.copy_to(dc, face.picture.bitmap.bounds());
        }
    });
    let _ = unsafe { EndPaint(hwnd, &about) };
}
