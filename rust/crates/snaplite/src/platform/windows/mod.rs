//! SnapLite on Windows, without any framework: windows and text by Win32 and GDI.

mod appearance;
mod clipboard;
mod crash;
mod desktop_shortcut;
mod dialogs;
mod dib;
mod explorer;
mod front;
mod keys;
#[cfg(test)]
mod looks;
pub mod main_window;
mod menu;
pub mod overlay;
mod pin;
mod print_screen;
mod recording;
mod regions;
mod registry;
pub mod replace;
mod screen;
pub mod scroll_capture;
mod settings_window;
mod single_instance;
mod text;
mod tray;

use std::path::PathBuf;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::stamp::Moment;
use snaplite_core::text as letters;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SYSTEMTIME, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VIRTUAL_KEY};
use windows::Win32::UI::Shell::{FOLDERID_Pictures, FOLDERID_RoamingAppData, FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetCursorPos, GetWindowTextLengthW, GetWindowTextW, HICON, IDC_ARROW, IMAGE_ICON, LR_DEFAULTCOLOR, LoadCursorW,
    LoadImageW, MB_ICONWARNING, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW, RegisterClassExW, WINDOW_EX_STYLE, WNDCLASS_STYLES,
    WNDCLASSEXW, WS_POPUP,
};
use windows::core::{GUID, HSTRING, PCWSTR};

pub use explorer::{open_page, show_file};
pub use main_window as app;
pub use std::env::current_exe as own_program;
#[cfg(test)]
pub use text::install_for_tests;

use crate::recording_control::RECORDER;
use crate::{state, update};

pub fn run() {
    crash::watch();
    letters::install(Box::new(text::GdiText::new()));
    // The recorder runs as a second process of the same exe, started by the tray app.
    if std::env::args().nth(1).as_deref() == Some(RECORDER) {
        std::process::exit(recording::recorder::run());
    }
    let silent = std::env::args().any(|a| a == registry::AUTOSTART);
    update::finish();
    if single_instance::enter(silent) {
        state::read_again(); // another copy may have closed meanwhile and written them
        main_window::run(silent);
    }
}

fn module() -> HINSTANCE {
    unsafe { GetModuleHandleW(None) }.unwrap_or_default().into()
}

/// The icon of the app, which belongs to the caller.
fn app_icon(size: i32) -> HICON {
    /// The name that Windows has for the icon of an app.
    const ICON: PCWSTR = PCWSTR(32512 as *const u16);
    let icon = unsafe { LoadImageW(Some(module()), ICON, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) };
    icon.map_or(HICON::default(), |i| HICON(i.0))
}

type WindowProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Classes that exist already are left as they are.
fn register_class(name: PCWSTR, proc: WindowProc, icon: HICON) {
    register_class_with(name, proc, icon, WNDCLASS_STYLES(0));
}

fn register_class_with(name: PCWSTR, proc: WindowProc, icon: HICON, style: WNDCLASS_STYLES) {
    // SAFETY: the name is a constant and the procedure lives as long as the program.
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style,
            lpfnWndProc: Some(proc),
            hInstance: module(),
            lpszClassName: name,
            hIcon: icon,
            hIconSm: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassExW(&class);
    }
}

/// A window without a frame. Why it failed is written down here, because most callers can only do without it.
fn create_window(class: PCWSTR, title: &str, style: WINDOW_EX_STYLE, area: Rect) -> windows::core::Result<HWND> {
    // SAFETY: all texts live until the call returns.
    let made = unsafe {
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
            Some(module()),
            None,
        )
    };
    made.inspect_err(|e| crash::log(&format!("a window: {e}")))
}

fn message(owner: Option<HWND>, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(owner, &HSTRING::from(text), windows::core::w!("SnapLite"), style) }
}

fn window_text(hwnd: HWND) -> String {
    let mut text = vec![0; unsafe { GetWindowTextLengthW(hwnd) }.max(0) as usize + 1];
    let length = unsafe { GetWindowTextW(hwnd, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

/// Where the mouse is on the screen.
fn mouse() -> Point {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    point_from(p)
}

/// Time that never jumps, in 100 ns units. All processes and the pictures of the screen have the same.
fn now() -> i64 {
    let (mut count, mut per_second) = (0, 0);
    // SAFETY: neither fails on the versions of Windows that this runs on.
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut per_second);
    }
    (count as i128 * 10_000_000 / per_second.max(1) as i128) as i64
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

pub fn local_time() -> Moment {
    moment_of(unsafe { GetLocalTime() })
}

fn moment_of(t: SYSTEMTIME) -> Moment {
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
pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the text is freed after it was copied.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let copy = HSTRING::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Some(copy.to_os_string().into())
    }
}

pub fn settings_folder() -> PathBuf {
    known_folder(&FOLDERID_RoamingAppData).unwrap_or_default()
}

pub fn pictures_folder() -> PathBuf {
    known_folder(&FOLDERID_Pictures).unwrap_or_default()
}

pub fn videos_folder() -> PathBuf {
    known_folder(&FOLDERID_Videos).unwrap_or_default()
}

/// Hands back memory that is not in use, before the app sits idle, possibly for hours.
fn trim_memory() {
    let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}
