//! The hidden window that starts captures and saves pictures in the background.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::thread::{self, JoinHandle};

use snaplite_core::app::settings::ImageFormat;
use snaplite_core::geometry::Rect;
use snaplite_core::{strings, text};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HICON, MB_ICONERROR, MSG, PostMessageW, PostQuitMessage,
    TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_HOTKEY,
};
use windows::core::{PCWSTR, w};

use super::state::settings;
use super::text::GdiText;
use super::{crash, create_window, message, overlay, register_class, trim_memory};
use crate::export::{self, Picture};
use crate::trace;

/// Not yet that of the released app, so that both can run side by side.
const CLASS: PCWSTR = w!("SnapLite.Dev");
const SAVED: u32 = WM_APP + 3;
const REGION: usize = 1;

struct Saving {
    path: PathBuf,
    /// Whether the picture is on the clipboard too, or `None` if it was not meant to be.
    copied: Option<bool>,
    thread: JoinHandle<std::io::Result<()>>,
}

thread_local! {
    static HANDLE: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static SAVING: RefCell<Vec<Saving>> = const { RefCell::new(Vec::new()) };
}

pub fn run() {
    crash::watch();
    text::install(Box::new(GdiText::new()));
    settings(|_| ()); // reads them
    register_class(CLASS, window_proc, HICON::default());
    match create_window(CLASS, "SnapLite", WINDOW_EX_STYLE(0), Rect::default()) {
        Ok(hwnd) => HANDLE.set(hwnd),
        Err(e) => return message(None, &strings::start_failed(&e.message()), MB_ICONERROR),
    }
    // Until there is a tray icon to begin from: one capture right away, unless something else will ask for them.
    let stays = std::env::args().any(|a| a == "--autostart");
    if !stays {
        capture_region();
    }
    trim_memory();
    let mut msg = MSG::default();
    // SAFETY: the usual message loop.
    unsafe {
        while (stays || overlay::is_open() || is_saving()) && GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // Exiting right after a capture must not lose the picture.
    for saving in SAVING.take() {
        let _ = saving.thread.join();
    }
}

fn is_saving() -> bool {
    SAVING.with_borrow(|s| !s.is_empty())
}

fn capture_region() {
    if let Err(reason) = overlay::open() {
        message(None, &strings::capture_failed(&reason), MB_ICONERROR);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        _ if crash::is_broken() => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        WM_HOTKEY if wp.0 == REGION => capture_region(),
        SAVED => report_saved(),
        WM_CLOSE => _ = unsafe { DestroyWindow(hwnd) },
        WM_DESTROY => {
            overlay::close();
            unsafe { PostQuitMessage(0) };
        }
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// `copied` says whether the picture is on the clipboard too, or `None` if it was not meant to be.
pub fn save_in_background(picture: Picture, path: PathBuf, format: ImageFormat, copied: Option<bool>) {
    let quality = settings(|s| s.jpeg_quality);
    let (target, hwnd) = (path.clone(), HANDLE.get().0 as isize);
    let work = move || {
        let result = export::save(&picture, &target, format, quality);
        drop(picture);
        let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), SAVED, WPARAM(0), LPARAM(0)) };
        result
    };
    match thread::Builder::new().name("Save".into()).stack_size(512 * 1024).spawn(work) {
        Ok(thread) => SAVING.with_borrow_mut(|s| s.push(Saving { path, copied, thread })),
        Err(e) => message(None, &format!("{}\n{e}", strings::save_failed_title()), MB_ICONERROR),
    }
}

fn report_saved() {
    trace::mark("saved");
    trace::flush();
    // The message is the last thing such a thread sends, so it is over in a moment.
    let done: Vec<Saving> = SAVING.with_borrow_mut(|all| {
        let (done, rest) = std::mem::take(all).into_iter().partition(|s| s.thread.is_finished());
        *all = rest;
        done
    });
    for saving in done {
        let error = match saving.thread.join() {
            Ok(Ok(())) if saving.copied == Some(false) => strings::clipboard_busy().to_owned(),
            Ok(Ok(())) => continue,
            Ok(Err(e)) => e.to_string(),
            Err(_) => continue,
        };
        message(None, &format!("{}\n{}\n{error}", strings::save_failed_title(), saving.path.display()), MB_ICONERROR);
    }
    trim_memory();
}
