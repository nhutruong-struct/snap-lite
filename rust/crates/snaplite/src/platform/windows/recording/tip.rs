//! The tooltip of the bar shown while recording. It looks like the one of the bar before, clicks go through it, and it is left out of
//! the video.

use std::cell::{Cell, RefCell};

use snaplite_core::bar;
use snaplite_core::geometry::Rect;
use snaplite_core::overlay::painter;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, HICON, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
    SetWindowPos, WM_ERASEBKGND, WM_PAINT, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};
use windows::core::{PCWSTR, w};

use super::super::dib::Dib;
use super::super::{crash, create_window, register_class};
use super::keep_out_of_captures;

const CLASS: PCWSTR = w!("SnapLite.Tip");

#[derive(Clone, PartialEq)]
struct Tip {
    text: String,
    place: Rect,
    scale: f32,
}

thread_local! {
    static HANDLE: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static TIP: RefCell<Option<Tip>> = const { RefCell::new(None) };
}

/// `place` is in screen pixels, from [`painter::tip_rect`].
pub fn show(text: &str, place: Rect, scale: f32) {
    let tip = Tip { text: text.to_owned(), place, scale };
    let mut hwnd = HANDLE.get();
    if hwnd.is_invalid() {
        register_class(CLASS, window_proc, HICON::default());
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED;
        let Ok(new) = create_window(CLASS, "SnapLite", style, Rect::default()) else { return };
        hwnd = new;
        HANDLE.set(hwnd);
        keep_out_of_captures(hwnd);
        let _ = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) };
    } else if TIP.with_borrow(|t| t.as_ref() == Some(&tip)) {
        return;
    }
    TIP.set(Some(tip));
    let (flags, r) = (SWP_NOACTIVATE | SWP_SHOWWINDOW, place);
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), r.l, r.t, r.width(), r.height(), flags);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub fn hide() {
    let hwnd = HANDLE.replace(HWND::default());
    if !hwnd.is_invalid() {
        let _ = unsafe { DestroyWindow(hwnd) };
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        _ if crash::is_broken() => {}
        WM_ERASEBKGND => return LRESULT(1),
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
    if let Some(tip) = TIP.with_borrow(Option::clone)
        && let Some(mut picture) = Dib::new(tip.place.width(), tip.place.height())
    {
        let all = picture.bitmap.bounds();
        let s = &mut picture.bitmap.surface();
        s.fill(all, bar::FILL);
        painter::label(s, &tip.text, all, tip.scale);
        picture.copy_to(dc, all);
    }
    let _ = unsafe { EndPaint(hwnd, &about) };
}
