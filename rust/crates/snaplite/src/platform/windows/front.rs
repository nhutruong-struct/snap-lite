//! Which window is in front and has the keyboard.

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, GUI_INMENUMODE, GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE, GUITHREADINFO, GetClassNameW,
    GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetForegroundWindow,
    WM_CANCELMODE,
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

/// Closes the Start menu, the search or a panel of the taskbar, if one is open: they keep the keyboard, and no window can come to the
/// front meanwhile. Escape closes them, and they are in the picture already.
pub fn close_open_panel() {
    const PANELS: [&str; 3] = ["SearchHost.exe", "StartMenuExperienceHost.exe", "ShellExperienceHost.exe"];
    let program = process_of(unsafe { GetForegroundWindow() }).and_then(program_of);
    if program.is_some_and(|p| PANELS.iter().any(|panel| p.eq_ignore_ascii_case(panel))) {
        let key = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_ESCAPE, dwFlags: flags, ..Default::default() } },
        };
        unsafe { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
    }
}

/// Whether the window in front, if any, is one of SnapLite, such as a dialog that it opened.
pub fn is_own() -> bool {
    process_of(unsafe { GetForegroundWindow() }) == Some(unsafe { GetCurrentProcessId() })
}

fn process_of(hwnd: HWND) -> Option<u32> {
    let mut process = 0;
    // SAFETY: it only answers.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process)) };
    (!hwnd.is_invalid() && process != 0).then_some(process)
}

/// What is in front, for the trace: the kind of window and the program it belongs to.
pub fn about() -> String {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return "nothing".into();
    }
    let mut class = [0u16; 64];
    // SAFETY: Windows writes no more than there is room for.
    let length = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
    let program = process_of(hwnd).and_then(program_of).unwrap_or_default();
    format!("{} of {program}", String::from_utf16_lossy(&class[..length]))
}

fn program_of(process: u32) -> Option<String> {
    let mut name = [0u16; 260];
    let mut length = name.len() as u32;
    // SAFETY: the handle is closed again, and Windows writes no more than there is room for.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let named = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, windows::core::PWSTR(name.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        named.ok()?;
    }
    let path = String::from_utf16_lossy(&name[..length as usize]);
    Some(path.rsplit('\\').next().unwrap_or_default().to_owned())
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
