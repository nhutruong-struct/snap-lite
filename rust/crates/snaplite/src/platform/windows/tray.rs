//! The icon beside the clock and the notifications that come from it.

use std::cell::Cell;
use std::ptr::null_mut;

use snaplite_core::recording::recorder_bar::draw_recording_dot;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_NOSOUND, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFY_ICON_DATA_FLAGS, NOTIFYICONDATAW, QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON, WM_APP};
use windows::core::w;

use super::{app_icon, dib, registry};

/// What the icon sends to its window; the event is in the lower half of the second parameter.
pub const TRAY: u32 = WM_APP + 2;

thread_local! {
    static ICON: Cell<HICON> = const { Cell::new(HICON(null_mut())) };
    static RECORDING_ICON: Cell<HICON> = const { Cell::new(HICON(null_mut())) };
}

fn icon(is_recording: bool) -> HICON {
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    let (kept, make): (_, fn(i32) -> HICON) = if is_recording { (&RECORDING_ICON, recording_icon) } else { (&ICON, app_icon) };
    if kept.get().is_invalid() {
        kept.set(make(size));
    }
    kept.get()
}

/// A red dot, the usual sign of a recording.
fn recording_icon(size: i32) -> HICON {
    let mut pixels = vec![0; (size * size) as usize];
    draw_recording_dot(&mut pixels, size);
    let Some(color) = dib::bitmap_of(size, size, &pixels) else { return app_icon(size) };
    // SAFETY: Windows copies both pictures.
    unsafe {
        let mask = CreateBitmap(size, size, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() });
        let _ = DeleteObject(mask.into());
        let _ = DeleteObject(color.into());
        icon.unwrap_or_else(|_| app_icon(size))
    }
}

/// Puts a text where Windows has room for so many letters, and shows where it had to be cut.
fn put(to: &mut [u16], text: &str) {
    let mut letters: Vec<u16> = text.encode_utf16().collect();
    if letters.len() >= to.len() {
        letters.truncate(to.len() - 2);
        letters.push('…' as u16);
    }
    to[..letters.len()].copy_from_slice(&letters);
    to[letters.len()] = 0;
}

fn data(hwnd: HWND, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: flags,
        uCallbackMessage: TRAY,
        ..Default::default()
    }
}

/// Shows the icon, or changes the one that is there. Returns false when the taskbar does not take it: while Windows starts, it can
/// be too busy.
pub fn show(hwnd: HWND, tip: &str, is_recording: bool) -> bool {
    let mut data = data(hwnd, NIF_MESSAGE | NIF_ICON | NIF_TIP);
    data.hIcon = icon(is_recording);
    put(&mut data.szTip, &format!("SnapLite – {tip}"));
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() || Shell_NotifyIconW(NIM_ADD, &data).as_bool() }
}

pub fn remove(hwnd: HWND) {
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data(hwnd, NOTIFY_ICON_DATA_FLAGS(0))) };
}

/// Whether Windows shows a notification now: not while an app fills the screen, a presentation runs or the screen is locked, nor
/// when the user has turned notifications off. Windows tells no app whether the user does not want to be disturbed.
pub fn shows_notifications() -> bool {
    // SAFETY: it only answers.
    let accepts = unsafe { SHQueryUserNotificationState() }.ok().is_none_or(|state| state == QUNS_ACCEPTS_NOTIFICATIONS);
    let turned_on = registry::number(w!(r"Software\Microsoft\Windows\CurrentVersion\PushNotifications"), w!("ToastEnabled"));
    accepts && turned_on != Some(0)
}

/// Returns whether the taskbar took it.
pub fn notify(hwnd: HWND, title: &str, text: &str, is_warning: bool) -> bool {
    let mut data = data(hwnd, NIF_INFO);
    put(&mut data.szInfoTitle, title);
    put(&mut data.szInfo, text);
    data.dwInfoFlags = if is_warning { NIIF_WARNING } else { NIIF_INFO } | NIIF_NOSOUND;
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_where_there_is_room_and_says_so() {
        let mut room = [7u16; 8];
        put(&mut room, "short");
        assert_eq!(String::from_utf16_lossy(&room[..5]), "short");
        assert_eq!(room[5], 0);
        put(&mut room, "much longer than that");
        assert_eq!(String::from_utf16_lossy(&room), "much l…\0");
    }
}
