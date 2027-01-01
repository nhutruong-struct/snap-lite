//! What is on the screen: its monitors, a picture of it, and the windows of apps.

use std::ffi::c_void;

use snaplite_core::corners::{self, Corners};
use snaplite_core::geometry::Rect;
use snaplite_core::overlay::{self, AppWindow, Monitor};
use snaplite_core::pixels::Bitmap;
use snaplite_core::strings;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DWMWCP_ROUND, DWMWCP_ROUNDSMALL, DWMWINDOWATTRIBUTE, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, DeleteObject, EnumDisplayMonitors, GetDC, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, ReleaseDC, SRCCOPY,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetCursorInfo, GetIconInfo,
    GetSystemMetrics, GetWindowLongPtrW, ICONINFO, IsIconic, IsWindowVisible, IsZoomed, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WS_CAPTION, WS_EX_TRANSPARENT, WS_THICKFRAME,
};
use windows::core::BOOL;

use super::dib::Dib;
use super::{appearance, from_win};

/// All monitors together, in screen coordinates.
pub fn all() -> Rect {
    let metric = |index| unsafe { GetSystemMetrics(index) };
    Rect::from_size(metric(SM_XVIRTUALSCREEN), metric(SM_YVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN))
}

/// The monitor that shows most of a part of the screen, or the nearest one, in screen coordinates.
pub fn monitor_at(area: Rect) -> Monitor {
    overlay::monitor_at(&monitors(Rect::default()), area)
}

/// What Windows calls the monitors by.
pub fn monitor_handles() -> Vec<HMONITOR> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        // SAFETY: the list below, which waits for the last call.
        unsafe { (*(found.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut handles as isize)) };
    handles
}

/// Every monitor, in the coordinates of a picture of the given part of the screen.
pub fn monitors(screen: Rect) -> Vec<Monitor> {
    let mut found: Vec<Monitor> = monitor_handles().into_iter().filter_map(|m| about(m, screen)).collect();
    if found.is_empty() {
        let bounds = screen.offset(-screen.l, -screen.t);
        found.push(Monitor { bounds, work: bounds, scale: 1.0 });
    }
    found
}

pub fn about(monitor: HMONITOR, screen: Rect) -> Option<Monitor> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut same) = (96, 96);
    // SAFETY: all of them are filled before the calls return.
    unsafe {
        GetMonitorInfoW(monitor, &mut info).ok().ok()?;
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same).is_err() {
            dpi = 96;
        }
    }
    let seen = |r| from_win(r).offset(-screen.l, -screen.t);
    Some(Monitor { bounds: seen(info.rcMonitor), work: seen(info.rcWork), scale: dpi as f32 / 96.0 })
}

pub fn capture(screen: Rect, include_pointer: bool) -> Result<Bitmap, String> {
    let picture = Dib::new(screen.width(), screen.height()).ok_or_else(|| strings::bitmap_failed(screen.width(), screen.height()))?;
    // SAFETY: the context of the screen is given back, and the picture is only used once GDI is done.
    unsafe {
        let dc = GetDC(None);
        let copied = BitBlt(picture.dc(), 0, 0, screen.width(), screen.height(), Some(dc), screen.l, screen.t, SRCCOPY);
        ReleaseDC(None, dc);
        // Happens on the lock screen and on UAC prompts, which Windows does not let apps read.
        copied.map_err(|_| strings::screen_unreadable().to_owned())?;
    }
    if include_pointer {
        draw_pointer(&picture, screen);
    }
    picture.finish();
    Ok(picture.bitmap)
}

fn draw_pointer(picture: &Dib, screen: Rect) {
    let mut pointer = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    let mut icon = ICONINFO::default();
    // SAFETY: the two pictures that come with the icon are freed.
    unsafe {
        if GetCursorInfo(&mut pointer).is_err()
            || pointer.flags != CURSOR_SHOWING
            || GetIconInfo(pointer.hCursor.into(), &mut icon).is_err()
        {
            return;
        }
        let (x, y) = (pointer.ptScreenPos.x - icon.xHotspot as i32 - screen.l, pointer.ptScreenPos.y - icon.yHotspot as i32 - screen.t);
        let _ = DrawIconEx(picture.dc(), x, y, pointer.hCursor.into(), 0, 0, 0, None, DI_NORMAL);
        for part in [icon.hbmMask, icon.hbmColor].into_iter().filter(|p| !p.is_invalid()) {
            let _ = DeleteObject(part.into());
        }
    }
}

/// Some apps surround their windows with thin helper windows that draw a shadow or a glow.
const MIN_SIZE: i32 = 24;

/// The visible windows of apps, from front to back, in the coordinates of a picture of the given part of the screen.
pub fn windows(screen: Rect) -> Vec<AppWindow> {
    unsafe extern "system" fn add(hwnd: HWND, found: LPARAM) -> BOOL {
        // SAFETY: the list below, which waits for the last call.
        let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
        if is_shown(hwnd) && !is_desktop(hwnd) {
            found.push(hwnd);
        }
        true.into()
    }
    let mut handles: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut handles as isize)) };
    let visible_part = |hwnd: HWND| {
        // Unlike GetWindowRect, this leaves out the invisible border used for resizing.
        let bounds = from_win(attribute::<RECT>(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS)?).intersect(screen).offset(-screen.l, -screen.t);
        (bounds.width() >= MIN_SIZE && bounds.height() >= MIN_SIZE).then_some(AppWindow { handle: hwnd.0 as isize, bounds })
    };
    handles.into_iter().filter_map(visible_part).collect()
}

/// Which corners a window has in a picture of the given part of the screen.
pub fn corners_of(window: AppWindow, screen: Rect, image: &Bitmap) -> Corners {
    let hwnd = HWND(window.handle as *mut c_void);
    let Some(frame) = attribute::<RECT>(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS).map(from_win) else { return Corners::default() };
    let frame = frame.offset(-screen.l, -screen.t);
    // It may have moved since the picture was made.
    if frame.intersect(image.bounds()) != window.bounds || !appearance::has_round_windows() || unsafe { IsZoomed(hwnd) }.as_bool() {
        return Corners::default();
    }
    let radius = radius_of(hwnd) * monitor_at(window.bounds.offset(screen.l, screen.t)).scale;
    // Windows does not say that a window beside the edge of the screen has square corners, nor that all have in a virtual machine.
    if radius == 0.0 || corners::look_square(image, frame, radius) { Corners::default() } else { Corners::round(frame, radius) }
}

/// Of a window that is neither maximized nor beside an edge of the screen, at 96 DPI.
fn radius_of(hwnd: HWND) -> f32 {
    const ROUND: f32 = 8.0;
    const SMALL: f32 = 4.0;
    match attribute::<DWM_WINDOW_CORNER_PREFERENCE>(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE) {
        Some(DWMWCP_DONOTROUND) => 0.0,
        Some(DWMWCP_ROUND) => ROUND,
        Some(DWMWCP_ROUNDSMALL) => SMALL,
        // Then Windows rounds those that have a frame of its own, and menus.
        _ => {
            let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
            let is_framed = style & WS_THICKFRAME.0 != 0 || style & WS_CAPTION.0 == WS_CAPTION.0;
            if is_framed || class_of(hwnd) == "#32768" { ROUND } else { 0.0 }
        }
    }
}

fn attribute<T: Default>(hwnd: HWND, which: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    // SAFETY: `T` is what this attribute is.
    unsafe { DwmGetWindowAttribute(hwnd, which, (&raw mut value).cast::<c_void>(), size_of::<T>() as u32) }.ok()?;
    Some(value)
}

fn is_shown(hwnd: HWND) -> bool {
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() };
    // The mouse passes through these, so they are decoration on top of what the user points at.
    let transparent = || unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT.0 != 0;
    // Suspended store apps and windows on other virtual desktops count as visible but are cloaked.
    let cloaked = || attribute::<u32>(hwnd, DWMWA_CLOAKED).is_some_and(|c| c != 0);
    visible && !transparent() && !cloaked()
}

/// The name of its class, or how it begins.
fn class_of(hwnd: HWND) -> String {
    let mut name = [0; 16];
    let length = unsafe { GetClassNameW(hwnd, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

fn is_desktop(hwnd: HWND) -> bool {
    let name = class_of(hwnd);
    name == "Progman" || name == "WorkerW"
}
