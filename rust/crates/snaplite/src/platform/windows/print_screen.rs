//! Catches the PrtSc key pressed without modifiers. Windows 11 gives that key to Snipping Tool even when an app has registered it as
//! a hotkey, so it has to be taken earlier, with a low-level keyboard hook. Every other key is passed on untouched, and the hook
//! exists only while plain PrtSc is wanted.
//!
//! It runs on a thread of its own: a hook delays all typing while its thread is busy, and the main thread is busy when capturing.

use std::cell::{Cell, RefCell};
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL, WaitForSingleObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_RWIN, VK_SHIFT, VK_SNAPSHOT};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, KBDLLHOOKSTRUCT_FLAGS, LLKHF_ALTDOWN, MSG, PostMessageW, PostThreadMessageW,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
};

use super::module;

/// Where a press is posted.
static TARGET: AtomicIsize = AtomicIsize::new(0);
static MESSAGE: AtomicU32 = AtomicU32::new(0);
static PARAMETER: AtomicUsize = AtomicUsize::new(0);

struct Hook {
    thread: JoinHandle<()>,
    id: u32,
}

thread_local! {
    /// Of the main thread.
    static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
    /// Of the thread with the hook: whether the key is held down since a press that was taken.
    static TAKEN: Cell<bool> = const { Cell::new(false) };
}

/// Posts the message to the window on every press of plain PrtSc. Returns false if Windows refuses the hook.
pub fn start(hwnd: HWND, message: u32, parameter: usize) -> bool {
    MESSAGE.store(message, Ordering::Relaxed);
    PARAMETER.store(parameter, Ordering::Relaxed);
    TARGET.store(hwnd.0 as isize, Ordering::Release);
    if HOOK.with_borrow(Option::is_some) {
        return true;
    }
    let (started, ready) = mpsc::channel();
    let Ok(thread) = thread::Builder::new().name("PrtSc".into()).stack_size(64 * 1024).spawn(move || run(&started)) else { return false };
    let Ok(Some(id)) = ready.recv() else { return false };
    HOOK.set(Some(Hook { thread, id }));
    true
}

fn run(started: &mpsc::Sender<Option<u32>>) {
    // SAFETY: the hook is removed by the thread that set it, which handles its messages until then.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(module()), 0) else {
            let _ = started.send(None);
            return;
        };
        let _ = started.send(Some(GetCurrentThreadId()));
        while GetMessageW(&mut MSG::default(), None, 0, 0).0 > 0 {}
        let _ = UnhookWindowsHookEx(hook);
    }
}

pub fn stop() {
    let Some(hook) = HOOK.take() else { return };
    // SAFETY: the thread is there until its handle is closed.
    unsafe {
        let _ = PostThreadMessageW(hook.id, WM_QUIT, WPARAM(0), LPARAM(0));
        WaitForSingleObject(HANDLE(hook.thread.as_raw_handle()), 1000);
    }
    TARGET.store(0, Ordering::Release);
}

unsafe extern "system" fn on_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: that is what Windows hands over with this code.
        let key = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
        if key.vkCode == VK_SNAPSHOT.0 as u32 {
            let press = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let target = TARGET.load(Ordering::Acquire);
            if press && !TAKEN.get() && !has_modifier(key.flags) && target != 0 {
                TAKEN.set(true);
                let (message, parameter) = (MESSAGE.load(Ordering::Relaxed), WPARAM(PARAMETER.load(Ordering::Relaxed)));
                let _ = unsafe { PostMessageW(Some(HWND(target as *mut _)), message, parameter, LPARAM(0)) };
                return LRESULT(1);
            }
            // Swallow the repeats and the release that belong to a press that was taken.
            if TAKEN.get() {
                TAKEN.set(press);
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

fn has_modifier(flags: KBDLLHOOKSTRUCT_FLAGS) -> bool {
    let held = |key| unsafe { GetAsyncKeyState(key) } < 0;
    flags.contains(LLKHF_ALTDOWN) || [VK_SHIFT, VK_CONTROL, VK_LWIN, VK_RWIN].into_iter().any(|key| held(key.0 as i32))
}
