//! Opens folders in File Explorer, and web pages in the browser.

use std::path::Path;
use std::{fs, thread};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR};

use super::{crash, front};

fn open(what: &HSTRING, arguments: Option<&HSTRING>) {
    let arguments = arguments.map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr()));
    // SAFETY: the texts live until the call returns.
    unsafe { ShellExecuteW(None, PCWSTR::null(), what, arguments, PCWSTR::null(), SW_SHOWNORMAL) };
}

pub fn open_folder(folder: &Path) {
    if let Err(e) = fs::create_dir_all(folder) {
        crash::log(&format!("{}: {e}", folder.display()));
    }
    open(&folder.into(), None);
}

/// The app itself never uses the network; this hands a page to the browser when the user asks for it.
pub fn open_page(url: &str) {
    open(&url.into(), None);
}

/// Opens the folder of a file with the file selected, in the window that shows this folder already if there is one. On its own
/// thread, because Explorer can take a second to answer and the shortcuts must keep working.
pub fn show_file(path: &Path) {
    // Explorer does not understand forward slashes.
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    front::let_others_come();
    let _ = thread::Builder::new().name("Explorer".into()).stack_size(256 * 1024).spawn(move || {
        // SAFETY: the item is freed after Explorer has it, and the thread uses COM only here.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let item = ILCreateFromPathW(&HSTRING::from(path.as_path()));
            let shown = !item.is_null() && SHOpenFolderAndSelectItems(item, None, 0).is_ok();
            ILFree(Some(item));
            if !shown {
                open(&"explorer.exe".into(), Some(&format!("/select,\"{}\"", path.display()).into()));
            }
            CoUninitialize();
        }
    });
}
