//! Which window is in front and has the keyboard.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, GUI_INMENUMODE, GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE, GUITHREADINFO, GetGUIThreadInfo,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetForegroundWindow, WM_CANCELMODE,
};

/// Windows lets only the process behind the latest input choose the window in front, and a press caught by the PrtSc hook does not
/// count. An empty mouse event does.
fn send_nothing() {
    let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe { SendInput(&[nothing], size_of::<INPUT>() as i32) };
}

pub fn bring(hwnd: HWND) {
    send_nothing();
    let _ = unsafe { SetForegroundWindow(hwnd) };
}

/// Lets a window of another process, such as Explorer, come to the front on behalf of this one.
pub fn let_others_come() {
    send_nothing();
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// Closes a menu that is open in the app in front: while it is, Windows lets no other window come to the front, and keys go to
/// the menu.
pub fn close_open_menu() {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: a program that hangs is given up on after a tenth of a second.
    unsafe {
        let in_menu = GUI_INMENUMODE.0 | GUI_SYSTEMMENUMODE.0 | GUI_POPUPMENUMODE.0;
        if GetGUIThreadInfo(0, &mut info).is_ok() && info.flags.0 & in_menu != 0 && !info.hwndMenuOwner.is_invalid() {
            SendMessageTimeoutW(info.hwndMenuOwner, WM_CANCELMODE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 100, None);
        }
    }
}
