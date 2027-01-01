//! Light or dark, for the windows and menus of the app: as Windows is, or as the user prefers.

use std::cell::Cell;
use std::ffi::c_void;
use std::mem::transmute;

use snaplite_core::app::theme::{Palette, ThemeChoice};
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::SystemInformation::{GetVersionExW, OSVERSIONINFOW};
use windows::core::{BOOL, PCSTR, w};

use super::registry;

thread_local!(static CHOICE: Cell<ThemeChoice> = const { Cell::new(ThemeChoice::System) });

/// What is shown now, which is not always what is in the settings: the settings window shows a choice before it is saved.
pub fn choice() -> ThemeChoice {
    CHOICE.get()
}

pub fn choose(choice: ThemeChoice) {
    CHOICE.set(choice);
}

fn windows_is_dark() -> bool {
    registry::number(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme")) == Some(0)
}

pub fn is_dark() -> bool {
    choice().is_dark(windows_is_dark())
}

pub fn colors() -> &'static Palette {
    choice().palette(windows_is_dark())
}

/// Which Windows this is, or 0 if it does not say.
fn build() -> u32 {
    let mut version = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    if unsafe { GetVersionExW(&mut version) }.is_ok() { version.dwBuildNumber } else { 0 }
}

/// Older versions of Windows have no dark menus.
fn has_dark_menus() -> bool {
    build() >= 18362
}

/// Since Windows 11.
pub fn has_round_windows() -> bool {
    build() >= 22000
}

pub fn menu_text() -> u32 {
    if is_dark() && has_dark_menus() { Palette::DARK.text } else { Palette::LIGHT.text }
}

/// A colour as GDI wants it, from 0xAARRGGBB.
pub fn color_ref(argb: u32) -> COLORREF {
    COLORREF((argb & 0xFF) << 16 | argb & 0xFF00 | argb >> 16 & 0xFF)
}

pub fn set_attribute<T>(hwnd: HWND, which: DWMWINDOWATTRIBUTE, value: T) {
    // SAFETY: the value lives until the call returns. Versions of Windows that do not know the attribute refuse it.
    let _ = unsafe { DwmSetWindowAttribute(hwnd, which, (&raw const value).cast::<c_void>(), size_of::<T>() as u32) };
}

/// `color` is that of the title bar on Windows 11; older versions keep their own.
pub fn apply_to_title_bar(hwnd: HWND, color: u32) {
    set_attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, BOOL::from(is_dark()));
    set_attribute(hwnd, DWMWA_CAPTION_COLOR, color_ref(color));
}

/// Menus and file dialogs. Windows has no documented way to ask for dark menus; these two functions, which it exports by number
/// only, are what its own programs use. Where they are missing, menus stay light.
pub fn apply_to_menus() {
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    if !has_dark_menus() {
        return; // the numbers meant something else before
    }
    // SAFETY: from this version of Windows on, the functions with these numbers are the ones described here.
    unsafe {
        let Ok(library) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        let function = |number: usize| GetProcAddress(library, PCSTR(number as *const u8));
        let (Some(set_preferred_app_mode), Some(flush_menu_themes)) = (function(135), function(136)) else { return };
        transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(i32) -> i32>(set_preferred_app_mode)(if is_dark() {
            FORCE_DARK
        } else {
            FORCE_LIGHT
        });
        transmute::<unsafe extern "system" fn() -> isize, extern "system" fn()>(flush_menu_themes)();
    }
}
