//! SnapLite on Windows, without any framework: windows and text by Win32 and GDI.

mod clipboard;
mod crash;
mod dialogs;
mod dib;
mod keys;
#[cfg(test)]
mod looks;
mod main_window;
mod overlay;
mod regions;
mod screen;
mod state;
mod text;

use std::path::PathBuf;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::stamp::Moment;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VIRTUAL_KEY};
use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, HICON, IDC_ARROW, LoadCursorW, MB_ICONWARNING, MESSAGEBOX_STYLE, MessageBoxW, RegisterClassExW, WINDOW_EX_STYLE,
    WNDCLASSEXW, WS_POPUP,
};
use windows::core::{GUID, HSTRING, PCWSTR};

pub fn run() {
    main_window::run();
}

type WindowProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Classes that exist already are left as they are.
fn register_class(name: PCWSTR, proc: WindowProc, icon: HICON) {
    // SAFETY: the name is a constant and the procedure lives as long as the program.
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszClassName: name,
            hIcon: icon,
            hIconSm: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassExW(&class);
    }
}

/// A window without a frame.
fn create_window(class: PCWSTR, title: &str, style: WINDOW_EX_STYLE, area: Rect) -> windows::core::Result<HWND> {
    let module = unsafe { GetModuleHandleW(None)? };
    // SAFETY: all texts live until the call returns.
    unsafe {
        CreateWindowExW(
            style,
            class,
            &HSTRING::from(title),
            WS_POPUP,
            area.l,
            area.t,
            area.width(),
            area.height(),
            None,
            None,
            Some(module.into()),
            None,
        )
    }
}

fn message(owner: Option<HWND>, text: &str, style: MESSAGEBOX_STYLE) {
    unsafe { MessageBoxW(owner, &HSTRING::from(text), windows::core::w!("SnapLite"), style) };
}

fn warn(owner: HWND, text: &str) {
    message(Some(owner), text, MB_ICONWARNING);
}

fn to_win(r: Rect) -> RECT {
    RECT { left: r.l, top: r.t, right: r.r, bottom: r.b }
}

fn from_win(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

fn point_from(p: POINT) -> Point {
    Point::new(p.x, p.y)
}

/// The place of the mouse in a message.
fn point_in(lp: LPARAM) -> Point {
    Point::new(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32)
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

fn local_time() -> Moment {
    let t = unsafe { GetLocalTime() };
    Moment {
        year: t.wYear,
        month: t.wMonth as u8,
        day: t.wDay as u8,
        hour: t.wHour as u8,
        minute: t.wMinute as u8,
        second: t.wSecond as u8,
    }
}

/// One of the folders that Windows has for every user, such as that for pictures.
fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the text is freed after it was copied.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let copy = HSTRING::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Some(copy.to_os_string().into())
    }
}

/// Hands back memory that is not in use, before the app sits idle, possibly for hours.
fn trim_memory() {
    let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}
