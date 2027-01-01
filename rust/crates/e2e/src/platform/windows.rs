//! Windows: `SendInput` for the mouse and the keys, `BitBlt` for photographs, and the windows that `EnumWindows` lists.
//!
//! Places are pixels: the process is aware of the DPI of each monitor before anything else, see [`ready`]. A window that runs as
//! administrator gets nothing from `SendInput` of a process that does not, so no such window may be in front.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, exit};
use std::sync::{Mutex, Once, OnceLock};
use std::time::{Duration, Instant};
use std::{env, fs, ptr, thread};

use snaplite_core::app::hotkey::Modifiers;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Key;
use snaplite_core::pixels::Bitmap;
use windows::Win32::Foundation::{CloseHandle, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_TIMEOUT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_NONE, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DWMWINDOWATTRIBUTE, DwmFlush, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, EndPaint, EnumDisplayMonitors, GdiFlush, GetDC, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, PAINTSTRUCT, ReleaseDC,
    SRCCOPY, SelectObject,
};
use windows::Win32::Media::Audio::waveInGetNumDevs;
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_QWORD, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
    RegOpenKeyExW,
};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, GetUserObjectInformationW, OpenInputDesktop, UOI_NAME,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, PROCESS_VM_READ,
    TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, LASTINPUTINFO, MAPVK_VK_TO_VSC, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_HOME, VK_INSERT, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PAUSE, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SCROLL, VK_SHIFT,
    VK_SNAPSHOT, VK_SPACE, VK_UP, VkKeyScanExW,
};
use windows::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, QUNS_ACCEPTS_NOTIFICATIONS, SHQueryUserNotificationState, Shell_NotifyIconGetRect};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW, ENDSESSION_LOGOFF, EnumWindows, FindWindowExW,
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, HWND_MESSAGE, IsWindow, IsWindowVisible, MONITORINFOF_PRIMARY, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
    RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SMTO_ABORTIFHUNG, SW_SHOW,
    SW_SHOWNOACTIVATE, SendMessageTimeoutW, SetCursorPos, SetForegroundWindow, ShowWindow, TranslateMessage, WM_CLOSE, WM_ENDSESSION,
    WM_ERASEBKGND, WM_PAINT, WM_QUERYENDSESSION, WNDCLASSW, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

use super::{Button, Display, Usage};
use crate::feature::Feature;
use crate::picture;

/// The name that the copy of the app has.
const PROGRAM: &str = "SnapLite.exe";
/// The class of the window that owns the icon, which nobody sees.
const MAIN_CLASS: PCWSTR = w!("SnapLite.Main");

/// Before the first window and the first place: otherwise all places are wrong where a display is not at 100 %.
fn ready() {
    static ONCE: Once = Once::new();
    // SAFETY: it only says how this process counts.
    ONCE.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}

fn wide(text: &[u16]) -> String {
    String::from_utf16_lossy(text.split(|&c| c == 0).next().unwrap_or_default())
}

// ---- processes

struct Process(HANDLE);

impl Process {
    fn open(process: u32, access: windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS) -> Option<Self> {
        // SAFETY: the handle is closed when this is dropped.
        unsafe { OpenProcess(access, false, process) }.ok().map(Self)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: it was opened above.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Every process with its number, its parent and the name of its program.
fn processes() -> Vec<(u32, u32, String)> {
    let mut all = Vec::new();
    // SAFETY: the snapshot is closed, and every entry says how large it is.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            all.push((entry.th32ProcessID, entry.th32ParentProcessID, wide(&entry.szExeFile)));
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    all
}

fn is_snaplite(name: &str) -> bool {
    name.eq_ignore_ascii_case(PROGRAM)
}

// ---- before a run

fn input_desktop() -> Option<String> {
    // SAFETY: the desktop is closed again, and its name fits.
    unsafe {
        let desktop = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS).ok()?;
        let mut name = [0u16; 64];
        let read = GetUserObjectInformationW(HANDLE(desktop.0), UOI_NAME, Some(name.as_mut_ptr().cast()), size_of_val(&name) as u32, None);
        let _ = CloseDesktop(desktop);
        read.ok().map(|()| wide(&name))
    }
}

pub fn problems() -> Vec<String> {
    ready();
    let mut all = Vec::new();
    // The lock screen and the prompts of UAC are on another desktop, which no program of the user can read or send keys to.
    if input_desktop().is_none_or(|name| !name.eq_ignore_ascii_case("Default")) {
        all.push("the screen is locked, or Windows asks something on a desktop of its own".into());
    }
    // By its window too: the file may have any name, and that of a release has the version in it.
    if processes().iter().any(|(_, _, name)| is_snaplite(name)) || find_window(MAIN_CLASS, None).is_some() {
        all.push("SnapLite runs already; exit it from the menu of its icon first".into());
    }
    all
}

fn subkeys(key: HKEY) -> Vec<String> {
    let mut names = Vec::new();
    for index in 0.. {
        let (mut name, mut length) = ([0u16; 512], 512u32);
        // SAFETY: Windows writes no more than `length`.
        let found = unsafe { RegEnumKeyExW(key, index, Some(PWSTR(name.as_mut_ptr())), &mut length, None, None, None, None) };
        if found.is_err() {
            break;
        }
        names.push(String::from_utf16_lossy(&name[..length as usize]));
    }
    names
}

fn open_key(parent: HKEY, name: &str) -> Option<HKEY> {
    let mut key = HKEY::default();
    // SAFETY: the key is closed by the caller.
    unsafe { RegOpenKeyExW(parent, &HSTRING::from(name), None, KEY_READ, &mut key) }.ok().ok()?;
    Some(key)
}

fn time_of(key: HKEY, name: PCWSTR) -> Option<u64> {
    let (mut value, mut bytes) = (0u64, 8u32);
    // SAFETY: there is room for the eight bytes that are asked for.
    let read = unsafe { RegGetValueW(key, None, name, RRF_RT_REG_QWORD, None, Some((&raw mut value).cast()), Some(&mut bytes)) };
    read.is_ok().then_some(value)
}

/// Windows writes down for each app when it began and when it stopped to use the microphone; it has not stopped yet while it uses it.
pub fn is_microphone_used() -> bool {
    const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    fn in_use(key: HKEY, depth: u32) -> bool {
        let is_used = time_of(key, w!("LastUsedTimeStart")).is_some_and(|t| t != 0) && time_of(key, w!("LastUsedTimeStop")) == Some(0);
        is_used
            || depth > 0
                && subkeys(key).iter().any(|name| {
                    let Some(app) = open_key(key, name) else { return false };
                    let used = in_use(app, depth - 1);
                    // SAFETY: it was opened above.
                    let _ = unsafe { RegCloseKey(app) };
                    used
                })
    }
    let Some(store) = open_key(HKEY_CURRENT_USER, STORE) else { return false };
    // Packaged apps are below the store, others below NonPackaged.
    let used = in_use(store, 2);
    // SAFETY: it was opened above.
    let _ = unsafe { RegCloseKey(store) };
    used
}

pub fn quiet_seconds() -> f64 {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: it only fills the time in.
    unsafe {
        if !GetLastInputInfo(&mut last).as_bool() {
            return 0.0;
        }
        GetTickCount().wrapping_sub(last.dwTime) as f64 / 1000.0
    }
}

pub fn missing(feature: Feature) -> Option<&'static str> {
    let displays = displays();
    match feature {
        Feature::SecondDisplay if displays.len() < 2 => Some("this computer has only one display now"),
        Feature::SecondDisplay if displays.iter().any(|d| d.scale != displays[0].scale) => {
            Some("the displays differ in pixels per point, which the driver cannot count in")
        }
        Feature::Mp4 => {
            let system = env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
            (!system.join(r"System32\mfplat.dll").exists()).then_some("this edition of Windows has no Media Foundation (an N edition)")
        }
        // SAFETY: it only counts.
        Feature::Microphone if unsafe { waveInGetNumDevs() } == 0 => Some("this computer has no microphone"),
        Feature::Network => {
            let mut curl = Command::new("curl.exe");
            let reached = curl.args(["-q", "--silent", "--head", "--max-time", "10", "--output", "NUL", "https://api.github.com"]).status();
            (!reached.is_ok_and(|s| s.success())).then_some("GitHub cannot be reached from here")
        }
        Feature::RoundWindows => {
            register(w!("SnapLiteE2E.Round"), scene_proc);
            let window = create_window(w!("SnapLiteE2E.Round"), w!("round"), (0, WS_POPUP.0), Rect::from_size(0, 0, 9, 9), None);
            (!window.is_some_and(round_corners)).then_some("windows have round corners since Windows 11")
        }
        Feature::OtherRecorder => Some("no program that every Windows has records the screen by a command"),
        Feature::WarningWindow if shows_notifications() => Some("Windows shows notifications now, and SnapLite warns in one"),
        _ => None,
    }
}

/// As SnapLite asks it. Windows tells no program whether the user does not want to be disturbed.
fn shows_notifications() -> bool {
    // SAFETY: it only answers.
    let accepts = unsafe { SHQueryUserNotificationState() }.ok().is_none_or(|state| state == QUNS_ACCEPTS_NOTIFICATIONS);
    let (mut on, mut size) = (1u32, 4u32);
    // SAFETY: there is room for the four bytes.
    let _ = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\PushNotifications"),
            w!("ToastEnabled"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut on).cast()),
            Some(&mut size),
        )
    };
    accepts && on != 0
}

/// As `build.ps1` builds it, without the tests.
pub fn build() -> Result<PathBuf, String> {
    let rust = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let rust = fs::canonicalize(&rust).map_err(|e| e.to_string())?;
    // Cargo finds the settings in .cargo from the folder that it is started in.
    let output = Command::new("cargo")
        .args(["build", "--release", "--locked", "-p", "snaplite"])
        .current_dir(&rust)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("cargo build failed:\n{}", String::from_utf8_lossy(&output.stderr)));
    }
    let target = env::var_os("CARGO_TARGET_DIR").map_or_else(|| rust.join("target"), PathBuf::from);
    Ok(target.join(r"release\snaplite.exe"))
}

// ---- the app

/// One folder for the program in all scenarios: Windows keeps what the user chose for a tray icon by the path of its program, and a new
/// path is a new icon, which Windows hides behind the arrow and remembers for ever. Its settings beside it are those of each scenario.
fn program_folder(folder: &Path) -> PathBuf {
    folder.parent().unwrap_or(folder).join("SnapLite")
}

/// SnapLite prefers a file beside the program to the one of the user.
pub fn settings_file(folder: &Path) -> PathBuf {
    program_folder(folder).join("settings.ini")
}

/// The desktop of the user is not touched: `SNAPLITE_DESKTOP` names another one.
pub fn desktop_shortcut(folder: &Path) -> PathBuf {
    folder.join(r"Desktop\SnapLite.lnk")
}

/// What the last start was: the program, the folder of the scenario and the file for SNAPLITE_TRACE.
static STARTED: Mutex<Option<(PathBuf, PathBuf, PathBuf)>> = Mutex::new(None);

fn launch(program: &Path, folder: &Path, trace: &Path) -> Result<Child, String> {
    let mut command = Command::new(program);
    command.env("SNAPLITE_TRACE", trace).env("SNAPLITE_DESKTOP", folder.join("Desktop"));
    command.current_dir(program.parent().unwrap_or(folder)).spawn().map_err(|e| format!("{}: {e}", program.display()))
}

pub fn start(app: &Path, folder: &Path, trace: &Path) -> Result<u32, String> {
    ready();
    let program = program_folder(folder).join(PROGRAM);
    let mut started = STARTED.lock().unwrap_or_else(|e| e.into_inner());
    if started.as_ref().is_none_or(|(_, before, _)| before != folder) {
        // What the scenario before left there is not of this one.
        let _ = fs::remove_file(program.with_file_name("error.log"));
        fs::copy(app, &program).map_err(|e| format!("SnapLite cannot be copied to {}: {e}", program.display()))?;
    }
    let child = launch(&program, folder, trace)?;
    *started = Some((program, folder.into(), trace.into()));
    Ok(child.id())
}

fn started_program() -> Option<PathBuf> {
    STARTED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(program, _, _)| program.clone())
}

pub fn start_again(_app: &Path) {
    let started = STARTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some((program, folder, trace)) = started {
        let _ = launch(&program, &folder, &trace);
    }
}

pub fn is_running(process: u32) -> bool {
    // SAFETY: it only waits for no time at all.
    Process::open(process, PROCESS_SYNCHRONIZE).is_some_and(|p| unsafe { WaitForSingleObject(p.0, 0) } == WAIT_TIMEOUT)
}

/// Every window of a process at the top, also those that cannot be seen.
fn all_windows_of(process: u32) -> Vec<HWND> {
    unsafe extern "system" fn add(hwnd: HWND, found: LPARAM) -> BOOL {
        // SAFETY: the list below, which waits for the last call.
        unsafe { (*(found.0 as *mut Vec<HWND>)).push(hwnd) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut all as isize)) };
    all.retain(|&hwnd| {
        let mut owner = 0;
        // SAFETY: it only answers.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
        owner == process
    });
    all
}

/// As Windows does when the user logs out: it asks every window at the top, says that the session ends, and ends the process once
/// they have answered. The recorder is told at the same time, as every other program.
pub fn ask_to_close(process: u32) {
    let all: Vec<u32> = [Some(process), recorder_of(process)].into_iter().flatten().collect();
    let tell = |process: u32| {
        thread::spawn(move || {
            for message in [WM_QUERYENDSESSION, WM_ENDSESSION] {
                for hwnd in all_windows_of(process) {
                    let yes = WPARAM(usize::from(message == WM_ENDSESSION));
                    let mut answer = 0;
                    // SAFETY: a message to a window that may be gone already, which is no harm.
                    unsafe {
                        SendMessageTimeoutW(
                            hwnd,
                            message,
                            yes,
                            LPARAM(ENDSESSION_LOGOFF as isize),
                            SMTO_ABORTIFHUNG,
                            5000,
                            Some(&mut answer),
                        )
                    };
                }
            }
            kill(process);
        })
    };
    for told in all.into_iter().map(tell).collect::<Vec<_>>() {
        let _ = told.join();
    }
}

pub fn kill(process: u32) {
    if let Some(p) = Process::open(process, PROCESS_TERMINATE) {
        // SAFETY: the caller started it.
        let _ = unsafe { TerminateProcess(p.0, 1) };
    }
}

/// SnapLite starts itself once more for that.
pub fn recorder_of(process: u32) -> Option<u32> {
    processes().into_iter().find(|(_, parent, name)| *parent == process && is_snaplite(name)).map(|(child, _, _)| child)
}

pub fn usage(process: u32) -> Option<Usage> {
    let p = Process::open(process, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ)?;
    let mut memory = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
    let (mut created, mut ended, mut kernel, mut user) = Default::default();
    // SAFETY: both are as large as they say.
    unsafe {
        GetProcessMemoryInfo(p.0, (&raw mut memory).cast::<PROCESS_MEMORY_COUNTERS>(), memory.cb).ok()?;
        GetProcessTimes(p.0, &mut created, &mut ended, &mut kernel, &mut user).ok()?;
    }
    let seconds = |t: windows::Win32::Foundation::FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7;
    // Private bytes, as PLAN.md counts: SnapLite gives its pages back to Windows while it waits, so what is in memory now would
    // be next to nothing.
    Some(Usage { cpu_seconds: seconds(kernel) + seconds(user), memory: memory.PrivateUsage as u64 })
}

// ---- the screen

fn from_win(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

pub fn displays() -> Vec<Display> {
    ready();
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> BOOL {
        // SAFETY: the list below, which waits for the last call.
        unsafe { (*(found.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut handles: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut handles as isize)) };
    let mut all: Vec<(bool, Display)> = handles
        .into_iter()
        .filter_map(|monitor| {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let (mut dpi, mut same) = (96, 96);
            // SAFETY: both are filled before the calls return.
            unsafe {
                GetMonitorInfoW(monitor, &mut info).ok().ok()?;
                if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same).is_err() {
                    dpi = 96;
                }
            }
            let display = Display { bounds: from_win(info.rcMonitor), work: from_win(info.rcWork), scale: dpi as f32 / 96.0 };
            Some((info.dwFlags & MONITORINFOF_PRIMARY != 0, display))
        })
        .collect();
    all.sort_by_key(|(main, _)| !main);
    all.into_iter().map(|(_, d)| d).collect()
}

fn attribute<T: Default>(hwnd: HWND, which: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    // SAFETY: `T` is what this attribute is.
    unsafe { DwmGetWindowAttribute(hwnd, which, (&raw mut value).cast::<c_void>(), size_of::<T>() as u32) }.ok()?;
    Some(value)
}

fn class_of(hwnd: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: Windows writes no more than there is room for.
    let length = unsafe { GetClassNameW(hwnd, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

pub fn windows(process: u32) -> Vec<Rect> {
    ready();
    let is_seen = |hwnd: &HWND| {
        // SAFETY: they only answer.
        let visible = unsafe { IsWindowVisible(*hwnd).as_bool() };
        // Windows on other virtual desktops count as visible, but are cloaked.
        // Shadows of windows and menus are windows of their own, of the same process. So are tooltips, the ones of Windows and the one
        // that the recorder draws itself. Nobody sees the one that gets the keyboard back from a notification.
        visible
            && attribute::<u32>(*hwnd, DWMWA_CLOAKED).is_none_or(|c| c == 0)
            && !["tooltips_class32", "SnapLite.Tip", "SnapLite.Step", "SysShadow"].contains(&&*class_of(*hwnd))
    };
    let place = |hwnd: HWND| {
        // Without the border for resizing, which cannot be seen.
        let r = from_win(attribute::<RECT>(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS)?);
        (r.width() > 0 && r.height() > 0).then_some(r)
    };
    all_windows_of(process).into_iter().filter(is_seen).filter_map(place).collect()
}

fn title_of(hwnd: HWND) -> String {
    let mut title = [0u16; 512];
    // SAFETY: Windows writes no more than there is room for.
    let length = unsafe { GetWindowTextW(hwnd, &mut title) };
    String::from_utf16_lossy(&title[..length.max(0) as usize])
}

pub fn front_title() -> String {
    // SAFETY: it only answers.
    title_of(unsafe { GetForegroundWindow() })
}

/// Only ever a window of the file manager that a scenario opened, see `close_folder`.
pub fn close_front_window() {
    // SAFETY: as its button for closing does.
    let _ = unsafe { PostMessageW(Some(GetForegroundWindow()), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}

fn header(width: i32, height: i32) -> BITMAPINFO {
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height, // top row first
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    BITMAPINFO { bmiHeader: header, ..Default::default() }
}

/// What the screen shows, with the windows that are drawn by themselves (layered ones) too.
pub fn photograph(area: Rect, file: &Path) -> Result<(), String> {
    ready();
    let (width, height) = (area.width(), area.height());
    if width <= 0 || height <= 0 {
        return Err(format!("nothing to photograph in {area:?}"));
    }
    let info = header(width, height);
    let mut bits: *mut c_void = ptr::null_mut();
    // SAFETY: every handle is given back, and the pixels are read once GDI is done with them.
    let picture = unsafe {
        let made = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).map_err(|e| e.message())?;
        let (screen, dc) = (GetDC(None), CreateCompatibleDC(None));
        let before = SelectObject(dc, made.into());
        let copied = BitBlt(dc, 0, 0, width, height, Some(screen), area.l, area.t, SRCCOPY | CAPTUREBLT);
        let _ = GdiFlush();
        let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), (width * height) as usize).iter().map(|p| p | 0xFF00_0000).collect();
        SelectObject(dc, before);
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        let _ = DeleteObject(made.into());
        copied.map_err(|_| "Windows lets no program read the screen now".to_owned())?;
        Bitmap::from_pixels(width, height, pixels)
    };
    fs::write(file, picture::to_png(&picture)?).map_err(|e| e.to_string())
}

// ---- mouse and keyboard

fn send(inputs: &[INPUT]) {
    // SAFETY: each is as large as it says.
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    thread::sleep(Duration::from_millis(8));
}

fn mouse_event(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    let mi = MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

pub fn mouse() -> Point {
    ready();
    let mut at = POINT::default();
    // SAFETY: it only fills the point in.
    let _ = unsafe { GetCursorPos(&mut at) };
    Point::new(at.x, at.y)
}

/// 0 to 65535 over all displays together. Windows takes `n * size / 65536` and cuts off the rest, so this is the smallest `n` that
/// leads to the pixel.
pub fn move_mouse(to: Point) {
    ready();
    // SAFETY: they only answer.
    let metric = |index| unsafe { GetSystemMetrics(index) };
    let (left, top) = (metric(SM_XVIRTUALSCREEN), metric(SM_YVIRTUALSCREEN));
    let (width, height) = (metric(SM_CXVIRTUALSCREEN).max(1) as i64, metric(SM_CYVIRTUALSCREEN).max(1) as i64);
    let scaled = |v: i32, from: i32, size: i64| (((v - from) as i64 * 65536 + size - 1) / size) as i32;
    let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    send(&[mouse_event(flags, scaled(to.x, left, width), scaled(to.y, top, height), 0)]);
    if mouse() != to {
        // SAFETY: only where it should already be.
        let _ = unsafe { SetCursorPos(to.x, to.y) };
    }
}

pub fn press_mouse(button: Button, down: bool, _clicks: i64) {
    let flags = match (button, down) {
        (Button::Left, true) => MOUSEEVENTF_LEFTDOWN,
        (Button::Left, false) => MOUSEEVENTF_LEFTUP,
        (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
    };
    // Windows itself tells a double click from two clicks.
    send(&[mouse_event(flags, 0, 0, 0)]);
}

pub fn turn_wheel(steps: i32, held: Modifiers) {
    const NOTCH: i32 = 120;
    hold(held, true);
    for _ in 0..steps.abs() {
        send(&[mouse_event(MOUSEEVENTF_WHEEL, 0, 0, NOTCH * steps.signum())]);
        thread::sleep(Duration::from_millis(30));
    }
    hold(held, false);
}

const NAMED: [(Key, VIRTUAL_KEY); 17] = [
    (Key::Escape, VK_ESCAPE),
    (Key::Enter, VK_RETURN),
    (Key::Space, VK_SPACE),
    (Key::Backspace, VK_BACK),
    (Key::Delete, VK_DELETE),
    (Key::Insert, VK_INSERT),
    (Key::Left, VK_LEFT),
    (Key::Right, VK_RIGHT),
    (Key::Up, VK_UP),
    (Key::Down, VK_DOWN),
    (Key::Home, VK_HOME),
    (Key::End, VK_END),
    (Key::PageUp, VK_PRIOR),
    (Key::PageDown, VK_NEXT),
    (Key::PrintScreen, VK_SNAPSHOT),
    (Key::Pause, VK_PAUSE),
    (Key::ScrollLock, VK_SCROLL),
];

fn code_of(key: Key) -> VIRTUAL_KEY {
    match key {
        Key::Char(c @ ('A'..='Z' | '0'..='9')) => VIRTUAL_KEY(c as u16),
        Key::F(n @ 1..=24) => VIRTUAL_KEY(0x6F + n as u16),
        other => NAMED.iter().find(|n| n.0 == other).map(|n| n.1).unwrap_or_else(|| panic!("Windows has no key for {other:?}")),
    }
}

/// Keys that a keyboard has twice, or beside the letters: without this flag they would be those of the numeric keypad.
fn is_extended(code: VIRTUAL_KEY) -> bool {
    [VK_INSERT, VK_DELETE, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_LWIN, VK_SNAPSHOT].contains(&code)
}

fn key_event(code: VIRTUAL_KEY, down: bool) -> INPUT {
    // SAFETY: it only answers.
    let scan = unsafe { MapVirtualKeyW(code.0 as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
    if is_extended(code) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let ki = KEYBDINPUT { wVk: code, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// Presses the modifiers in this order, and releases them in the other one.
fn hold(held: Modifiers, down: bool) {
    let all = [(held.ctrl, VK_CONTROL), (held.alt, VK_MENU), (held.shift, VK_SHIFT), (held.win, VK_LWIN)];
    let mut used: Vec<VIRTUAL_KEY> = all.iter().filter(|m| m.0).map(|m| m.1).collect();
    if !down {
        used.reverse();
    }
    for code in used {
        send(&[key_event(code, down)]);
    }
}

pub fn press_key(key: Key, held: Modifiers) {
    let code = code_of(key);
    hold(held, true);
    send(&[key_event(code, true)]);
    send(&[key_event(code, false)]);
    hold(held, false);
}

/// The key for a letter on the keyboard of the app in front, and whether Shift goes with it. `None` if it needs more, or is not there.
fn key_for(letter: char) -> Option<(VIRTUAL_KEY, bool)> {
    let mut units = [0u16; 2];
    let [unit] = *letter.encode_utf16(&mut units) else { return None };
    // SAFETY: they only answer.
    let (found, caps_lock) = unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        (VkKeyScanExW(unit, GetKeyboardLayout(thread)), GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0)
    };
    let (code, held) = (found as u16 & 0xFF, (found as u16 >> 8) & 0xFF);
    if found == -1 || held & !1 != 0 {
        return None;
    }
    // Caps Lock turns small letters into capitals, and Shift turns them back.
    Some((VIRTUAL_KEY(code), (held & 1 != 0) != (caps_lock && letter.is_alphabetic())))
}

/// As a person types: a letter that the keyboard has comes as its key, so that the app sees the key and the letter. Any other one
/// comes as itself, as programs for typing send it.
pub fn type_text(text: &str) {
    for letter in text.chars() {
        if let Some((code, shift)) = key_for(letter) {
            let held = Modifiers { shift, ..Modifiers::NONE };
            hold(held, true);
            send(&[key_event(code, true)]);
            send(&[key_event(code, false)]);
            hold(held, false);
            continue;
        }
        for unit in letter.encode_utf16(&mut [0; 2]) {
            for down in [true, false] {
                let flags = if down { KEYEVENTF_UNICODE } else { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP };
                let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: *unit, dwFlags: flags, time: 0, dwExtraInfo: 0 };
                send(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }]);
            }
        }
    }
}

// ---- the icon in the taskbar

fn main_window(process: u32) -> Option<HWND> {
    // SAFETY: a text of the program, with its end.
    let class = unsafe { MAIN_CLASS.to_string() }.ok()?;
    all_windows_of(process).into_iter().find(|&hwnd| class_of(hwnd) == class)
}

fn icon_place(process: u32) -> Option<Rect> {
    let hwnd = main_window(process)?;
    // SnapLite gives its icon the number 1.
    let icon = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: hwnd, uID: 1, ..Default::default() };
    // SAFETY: it only answers.
    let r = from_win(unsafe { Shell_NotifyIconGetRect(&icon) }.ok()?);
    (r.width() > 0 && r.height() > 0).then_some(r)
}

fn find_window(class: PCWSTR, parent: Option<HWND>) -> Option<HWND> {
    // SAFETY: it only answers.
    unsafe { FindWindowExW(parent, None, class, None) }.ok()
}

/// The list of icons behind the arrow in the taskbar: its window on Windows 11, and on Windows 10.
fn overflow() -> Option<HWND> {
    find_window(w!("TopLevelWindowForOverflowXamlIsland"), None).or_else(|| find_window(w!("NotifyIconOverflowWindow"), None))
}

fn is_open(hwnd: HWND) -> bool {
    // SAFETY: it only answers.
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    visible && attribute::<u32>(hwnd, DWMWA_CLOAKED).is_none_or(|c| c == 0)
}

fn place_of(hwnd: HWND) -> Option<Rect> {
    attribute::<RECT>(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS).map(from_win)
}

/// Windows 11 writes down for each program whether its icon is in the taskbar, or behind the arrow. A new one is behind it.
fn is_hidden_on_windows_11() -> Option<bool> {
    let program = started_program()?;
    let all = open_key(HKEY_CURRENT_USER, r"Control Panel\NotifyIconSettings")?;
    let mut hidden = None;
    for name in subkeys(all) {
        let Some(icon) = open_key(all, &name) else { continue };
        let mut path = [0u16; 1024];
        let mut bytes = size_of_val(&path) as u32;
        // SAFETY: Windows writes no more than `bytes`.
        let read = unsafe {
            RegGetValueW(icon, None, w!("ExecutablePath"), RRF_RT_REG_SZ, None, Some(path.as_mut_ptr().cast()), Some(&mut bytes))
        };
        if read.is_ok() && Path::new(&wide(&path)) == program {
            let (mut promoted, mut size) = (0u32, 4u32);
            // SAFETY: there is room for the four bytes.
            let read = unsafe {
                RegGetValueW(icon, None, w!("IsPromoted"), RRF_RT_REG_DWORD, None, Some((&raw mut promoted).cast()), Some(&mut size))
            };
            hidden = Some(read.is_err() || promoted == 0);
        }
        // SAFETY: it was opened above.
        let _ = unsafe { RegCloseKey(icon) };
        if hidden.is_some() {
            break;
        }
    }
    // SAFETY: it was opened above.
    let _ = unsafe { RegCloseKey(all) };
    hidden.or(Some(true))
}

/// Clicks where nothing of SnapLite is, and puts the mouse back, so that the scenario does not take it for a person.
fn click_aside(at: Point) {
    let before = mouse();
    move_mouse(at);
    press_mouse(Button::Left, true, 1);
    press_mouse(Button::Left, false, 1);
    thread::sleep(Duration::from_millis(80));
    move_mouse(before);
}

/// Whether the menu of the icon is open: a window of the class of menus, of SnapLite.
pub fn is_menu_open(process: u32) -> bool {
    // SAFETY: it only answers.
    all_windows_of(process).into_iter().any(|hwnd| unsafe { IsWindowVisible(hwnd).as_bool() } && class_of(hwnd) == "#32768")
}

/// Where the arrow of Windows 11 was when it opened the list.
static ARROW: Mutex<Option<Rect>> = Mutex::new(None);

/// Windows hides new icons behind the arrow in the taskbar; then that is opened first. There Windows tells where the icon is in the
/// list, which is not open, on Windows 10, and where the arrow is on Windows 11. But while a notification of the app shows, and a
/// little after, Windows 11 puts the icon into the taskbar beside the arrow: then it tells where the icon is, which must not be
/// clicked with the left button, as if it were the arrow.
pub fn tray_icon(process: u32) -> Option<Point> {
    ready();
    let middle = |r: Rect| Point::new((r.l + r.r) / 2, (r.t + r.b) / 2);
    let r = icon_place(process)?;
    let list = overflow();
    let list_place = list.and_then(place_of);
    if let Some(list) = list
        && is_open(list)
        && list_place.is_some_and(|l| l.contains_rect(r))
    {
        return Some(middle(r));
    }
    let arrow = if list_place.is_some_and(|l| l.contains_rect(r)) {
        // Windows 10: the arrow is a button beside the icons.
        let tray = find_window(w!("TrayNotifyWnd"), find_window(w!("Shell_TrayWnd"), None))?;
        let mut place = RECT::default();
        // SAFETY: it only fills the place in.
        unsafe { GetWindowRect(find_window(w!("Button"), Some(tray))?, &mut place) }.ok()?;
        from_win(place)
    } else if is_hidden_on_windows_11() == Some(true) && ARROW.lock().unwrap_or_else(|e| e.into_inner()).is_none_or(|a| a == r) {
        r
    } else {
        return Some(middle(r));
    };
    let r_before = r;
    click_aside(middle(arrow));
    let opened = Instant::now();
    while opened.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(100));
        let (Some(list), Some(r)) = (overflow(), icon_place(process)) else { continue };
        if is_open(list) && place_of(list).is_some_and(|l| l.contains_rect(r)) {
            if arrow == r_before {
                *ARROW.lock().unwrap_or_else(|e| e.into_inner()) = Some(arrow);
            }
            thread::sleep(Duration::from_millis(300)); // it comes with an animation
            return icon_place(process).map(middle);
        }
    }
    None
}

// ---- the clipboard

/// A window that nobody sees, on a thread of its own that answers what Windows asks of the owner of the clipboard. Otherwise SnapLite
/// would wait for this process when it empties the clipboard.
fn owner() -> HWND {
    static OWNER: OnceLock<isize> = OnceLock::new();
    let hwnd = *OWNER.get_or_init(|| {
        let (tell, told) = std::sync::mpsc::channel();
        thread::spawn(move || {
            // SAFETY: the usual loop of a window, which lives as long as this process.
            unsafe {
                let made = CreateWindowExW(
                    Default::default(),
                    w!("STATIC"),
                    w!(""),
                    Default::default(),
                    0,
                    0,
                    0,
                    0,
                    Some(HWND_MESSAGE),
                    None,
                    None,
                    None,
                );
                let _ = tell.send(made.map_or(0, |h| h.0 as isize));
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
        told.recv().unwrap_or(0)
    });
    HWND(hwnd as *mut c_void)
}

/// Another program may have it open for a moment.
fn open_clipboard() -> bool {
    let hwnd = owner();
    for _ in 0..100 {
        // SAFETY: it is closed by the caller.
        if unsafe { OpenClipboard(Some(hwnd)) }.is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    false
}

fn format(name: PCWSTR) -> u32 {
    // SAFETY: it only answers.
    unsafe { RegisterClipboardFormatW(name) }
}

/// Forms whose handle is no memory, but something of GDI or of the owner.
fn is_memory(format: u32) -> bool {
    const BITMAP: u32 = 2;
    const METAFILE: u32 = 3;
    const PALETTE: u32 = 9;
    const ENHANCED_METAFILE: u32 = 14;
    ![BITMAP, METAFILE, PALETTE, ENHANCED_METAFILE].contains(&format)
        && !(0x80..=0x8E).contains(&format)
        && !(0x300..=0x3FF).contains(&format)
}

fn read_clipboard(format: u32) -> Option<Vec<u8>> {
    // SAFETY: the memory is only read while it is locked, and the clipboard is open.
    unsafe {
        let handle = HGLOBAL(GetClipboardData(format).ok()?.0);
        let (size, at) = (GlobalSize(handle), GlobalLock(handle));
        if at.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(at.cast::<u8>(), size).to_vec();
        let _ = GlobalUnlock(handle);
        Some(bytes)
    }
}

/// The clipboard has to be open and empty.
fn write_clipboard(format: u32, bytes: &[u8]) {
    // SAFETY: the memory belongs to the clipboard once it has it, and is freed otherwise.
    unsafe {
        let Ok(handle) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return };
        let at = GlobalLock(handle);
        if !at.is_null() {
            ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(handle);
        }
        if SetClipboardData(format, Some(HANDLE(handle.0))).is_err() {
            let _ = GlobalFree(Some(handle));
        }
    }
}

/// So that what this puts there does not go into the history of the clipboard.
fn leave_out_of_history() {
    write_clipboard(format(w!("ExcludeClipboardContentFromMonitorProcessing")), &[0]);
}

/// What was on it, in all its forms.
pub struct Clipboard(Vec<(u32, Vec<u8>)>);

impl Clipboard {
    pub fn keep() -> Self {
        let mut all = Vec::new();
        if open_clipboard() {
            let mut kind = 0;
            loop {
                // SAFETY: the clipboard is open.
                kind = unsafe { EnumClipboardFormats(kind) };
                if kind == 0 {
                    break;
                }
                if is_memory(kind)
                    && let Some(bytes) = read_clipboard(kind)
                {
                    all.push((kind, bytes));
                }
            }
            // SAFETY: it was opened above.
            let _ = unsafe { CloseClipboard() };
        }
        Self(all)
    }

    pub fn restore(self) {
        if !open_clipboard() {
            return;
        }
        // SAFETY: the clipboard is open.
        let _ = unsafe { EmptyClipboard() };
        for (kind, bytes) in &self.0 {
            write_clipboard(*kind, bytes);
        }
        leave_out_of_history();
        // SAFETY: it was opened above.
        let _ = unsafe { CloseClipboard() };
    }
}

pub fn fill_clipboard(text: &str) {
    if !open_clipboard() {
        return;
    }
    let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    // SAFETY: the clipboard is open.
    let _ = unsafe { EmptyClipboard() };
    write_clipboard(CF_UNICODETEXT.0 as u32, &bytes);
    leave_out_of_history();
    // SAFETY: it was opened above.
    let _ = unsafe { CloseClipboard() };
}

fn on_clipboard(format: u32) -> Option<Vec<u8>> {
    if !open_clipboard() {
        return None;
    }
    let bytes = read_clipboard(format);
    // SAFETY: it was opened above.
    let _ = unsafe { CloseClipboard() };
    bytes
}

pub fn text_on_clipboard() -> Option<String> {
    let bytes = on_clipboard(CF_UNICODETEXT.0 as u32)?;
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    Some(wide(&units))
}

/// The same as other programs get it that ask for a picture that may be transparent.
pub fn png_on_clipboard() -> Option<Vec<u8>> {
    on_clipboard(format(w!("PNG")))
}

/// SnapLite puts a bitmap there (`CF_DIB`), from which Windows makes the other kinds of picture, and a PNG where some of it is
/// transparent.
pub fn picture_on_clipboard() -> Option<Vec<u8>> {
    const DIB: u32 = 8;
    on_clipboard(format(w!("PNG"))).or_else(|| picture::to_png(&from_dib(&on_clipboard(DIB)?)?).ok())
}

/// A bitmap of 24 or 32 bits a pixel, with its rows from the bottom up or from the top down.
fn from_dib(dib: &[u8]) -> Option<Bitmap> {
    const MASKS: u32 = 3; // BI_BITFIELDS: three masks follow a header of 40 bytes
    let number = |at: usize| Some(u32::from_le_bytes(dib.get(at..at + 4)?.try_into().ok()?));
    let (size, width, height) = (number(0)? as usize, number(4)? as i32, number(8)? as i32);
    let (bits, compression) = (u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?), number(16)?);
    let start = size + if compression == MASKS && size == 40 { 12 } else { 0 };
    let (rows, bytes) = (height.unsigned_abs() as usize, bits as usize / 8);
    let stride = (width as usize * bytes).div_ceil(4) * 4;
    if width <= 0 || !(bytes == 3 || bytes == 4) || dib.len() < start + stride * rows {
        return None;
    }
    let mut pixels = Vec::with_capacity(width as usize * rows);
    for y in 0..rows {
        let row = if height > 0 { rows - 1 - y } else { y };
        let line = &dib[start + row * stride..][..width as usize * bytes];
        pixels.extend(line.chunks_exact(bytes).map(|p| 0xFF00_0000 | (p[2] as u32) << 16 | (p[1] as u32) << 8 | p[0] as u32));
    }
    Some(Bitmap::from_pixels(width, rows as i32, pixels))
}

// ---- sound

pub fn play(file: &Path) -> Result<Child, String> {
    // .NET takes no path that begins with \\?\.
    let file = file.display().to_string();
    let file = file.strip_prefix(r"\\?\").unwrap_or(&file).replace('\'', "''");
    let script = format!("(New-Object Media.SoundPlayer '{file}').PlaySync()");
    Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &script]).spawn().map_err(|e| e.to_string())
}

/// Nothing that every Windows has can do it, so [`missing`] leaves [`Feature::OtherRecorder`] out.
pub fn record_beside(_file: &Path) -> Result<Child, String> {
    Err("there is no other program that records".into())
}

// ---- the scene

/// The context of the picture that the window shows, in memory of GDI. Only the thread of the window uses it.
static SCENE: Mutex<isize> = Mutex::new(0);

fn scene_dc() -> HDC {
    HDC(*SCENE.lock().unwrap_or_else(|e| e.into_inner()) as *mut c_void)
}

unsafe extern "system" fn scene_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: the usual painting, from the picture in memory.
            unsafe {
                let dc = BeginPaint(hwnd, &mut paint);
                let r = paint.rcPaint;
                let _ = BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(scene_dc()), r.left, r.top, SRCCOPY);
                let _ = EndPaint(hwnd, &paint);
            }
            LRESULT(0)
        }
        // SAFETY: everything else as usual.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Paints nothing, so the window around it shows through.
unsafe extern "system" fn part_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: it only says that nothing has to be painted.
            unsafe {
                BeginPaint(hwnd, &mut paint);
                let _ = EndPaint(hwnd, &paint);
            }
            LRESULT(0)
        }
        // SAFETY: everything else as usual.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn create_window(class: PCWSTR, title: PCWSTR, style: (u32, u32), place: Rect, parent: Option<HWND>) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{WINDOW_EX_STYLE, WINDOW_STYLE};
    // SAFETY: the texts live until the call returns.
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        CreateWindowExW(
            WINDOW_EX_STYLE(style.0),
            class,
            title,
            WINDOW_STYLE(style.1),
            place.l,
            place.t,
            place.width(),
            place.height(),
            parent,
            None,
            Some(instance.into()),
            None,
        )
        .ok()
    }
}

fn register(class: PCWSTR, procedure: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT) {
    // SAFETY: the name is static.
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default().into();
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&class);
    }
}

/// False before Windows 11, which has no such windows.
fn round_corners(hwnd: HWND) -> bool {
    let (round, no_line) = (DWMWCP_ROUND, DWMWA_COLOR_NONE);
    // Windows draws a line around such a window, over what it shows.
    // SAFETY: this is what the attribute is.
    let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&raw const no_line).cast(), size_of_val(&no_line) as u32) };
    // SAFETY: this is what the attribute is.
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), size_of_val(&round) as u32) }.is_ok()
}

/// On a faster display, the scene changes with every second refresh, or the page that scrolls would be too fast.
const MOST_A_SECOND: f64 = 110.0;

pub fn show_scene(area: Rect, part: Rect, is_round: bool, paint: fn(&mut Bitmap, u32)) {
    ready();
    let (width, height) = (area.width(), area.height());
    let info = header(width, height);
    let mut bits: *mut c_void = ptr::null_mut();
    // SAFETY: the picture and its context live as long as this process.
    let pixels = unsafe {
        let Ok(made) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else { exit(2) };
        let dc = CreateCompatibleDC(None);
        SelectObject(dc, made.into());
        *SCENE.lock().unwrap_or_else(|e| e.into_inner()) = dc.0 as isize;
        std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize)
    };
    let mut picture = Bitmap::new(width, height);
    paint(&mut picture, 0);
    pixels.copy_from_slice(&picture);

    register(w!("SnapLiteE2E.Scene"), scene_proc);
    register(w!("SnapLiteE2E.Part"), part_proc);
    // One on a whole display is a program on the whole screen to Windows, as a game is, but only while it is in front: that one takes
    // the keys. Any other one leaves them where they are.
    let is_whole = displays().iter().any(|d| d.bounds == area);
    let outside =
        if is_whole { (WS_EX_TOPMOST.0, WS_POPUP.0) } else { ((WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0, WS_POPUP.0) };
    let Some(hwnd) = create_window(w!("SnapLiteE2E.Scene"), w!("e2e scene"), outside, area, None) else { exit(2) };
    if is_round && !round_corners(hwnd) {
        exit(2);
    }
    // Something that UI Automation tells about, and that cannot be seen.
    let _ = create_window(w!("SnapLiteE2E.Part"), w!("part"), (0, (WS_CHILD | WS_VISIBLE).0), part, Some(hwnd));
    // SAFETY: it only shows the window. Windows lets a program come to the front only right after an input of its own.
    unsafe {
        if is_whole {
            let _ = ShowWindow(hwnd, SW_SHOW);
            send(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }]);
            let _ = SetForegroundWindow(hwnd);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }

    let start = Instant::now();
    let row = width as usize;
    for frame in 1u32.. {
        let mut msg = MSG::default();
        // SAFETY: the usual handling of messages.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !IsWindow(Some(hwnd)).as_bool() {
                exit(0);
            }
        }
        paint(&mut picture, frame);
        if let Some((top, bottom)) = super::changed_rows(pixels, &picture, row) {
            pixels[top * row..bottom * row].copy_from_slice(&picture[top * row..bottom * row]);
            // SAFETY: the context of the window is given back at once.
            unsafe {
                let _ = GdiFlush();
                let dc = GetDC(Some(hwnd));
                let (t, h) = (top as i32, (bottom - top) as i32);
                let _ = BitBlt(dc, 0, t, width, h, Some(scene_dc()), 0, t, SRCCOPY);
                ReleaseDC(Some(hwnd), dc);
            }
        }
        // A new picture each time that the display is refreshed. Drawn by a clock of its own, some refreshes would show the last one once
        // more, and a video would have repeated frames that SnapLite cannot help: Remote Desktop has 66 refreshes a second.
        let is_refreshed = loop {
            // SAFETY: it only waits.
            if unsafe { DwmFlush() }.is_err() {
                break false;
            }
            if start.elapsed().as_secs_f64() >= frame as f64 / MOST_A_SECOND {
                break true;
            }
        };
        if !is_refreshed {
            let next = start + Duration::from_secs_f64(frame as f64 / 60.0);
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    }
    exit(0)
}
