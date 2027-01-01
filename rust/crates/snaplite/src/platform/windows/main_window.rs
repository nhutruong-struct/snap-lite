//! The hidden window that owns the tray icon, the global shortcuts and the pictures that are being saved.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};

use snaplite_core::app::hotkey::Hotkey;
use snaplite_core::app::instance::CLOSING;
use snaplite_core::app::settings::ImageFormat;
use snaplite_core::geometry::Rect;
use snaplite_core::icons::Glyph;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::stamp::Stamp;
use snaplite_core::{shutter, strings};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_SNAPSHOT};
use windows::Win32::UI::Shell::NIN_BALLOONUSERCLICK;
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, DispatchMessageW, EnumThreadWindows, GetClassNameW, GetMessageW, IsWindowVisible, KillTimer,
    MB_ICONERROR, MB_ICONWARNING, MB_TOPMOST, MSG, PostMessageW, PostQuitMessage, RegisterWindowMessageW, SPI_GETSELECTIONFADE,
    SPI_GETUIEFFECTS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetForegroundWindow, SetTimer, SetWindowTextW, SystemParametersInfoW,
    TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_ENDSESSION, WM_HOTKEY, WM_KEYUP, WM_LBUTTONUP, WM_RBUTTONUP,
    WM_TIMER,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::clipboard::Content;
use super::overlay::Purpose;
use super::recording::countdown;
use super::settings_window::{self, Page};
use super::tray::{self, TRAY};
use super::{
    app_icon, appearance, crash, create_window, desktop_shortcut, explorer, keys, local_time, message, mouse, now, overlay, print_screen,
    register_class, registry, screen, scroll_capture, single_instance, trim_memory,
};
use crate::export::{self, Picture};
use crate::state::{self, settings};
use crate::{recording_control as control, trace};

pub const CLASS: PCWSTR = w!("SnapLite.Main");
/// From an exe that was opened while this one runs. Versions before 1.5.0 send it too.
pub const SHOW_START: u32 = WM_APP + 1;
const SAVED: u32 = WM_APP + 3;
const WORK: u32 = WM_APP + 10;

// Global shortcuts.
const REGION: i32 = 1;
const SCREEN: i32 = 2;
const RECORD: i32 = 3;
const PAUSE: i32 = 4;

// Timers.
const REGION_TIMER: usize = 1;
const SCREEN_TIMER: usize = 2;
const NO_TASKBAR_TIMER: usize = 3;
const RECORD_TIMER: usize = 5;
const LATER_TIMER: usize = 6;
const TRAY_TIMER: usize = 7;

/// Long enough for the chosen entry of a menu to fade out, or it would be in the picture. Windows does that only while its effect
/// for it is on.
const FADE_TIME: u32 = 250;
/// Until a window that is gone is no longer on the screen: two refreshes at 60 Hz.
const FRAME_MS: u32 = 34;
/// Seconds to open a menu or arrange windows before the screen is captured.
const LATER_SECONDS: i32 = 5;

/// The window for other threads, and what they want done.
static SHOWN: AtomicIsize = AtomicIsize::new(0);
static QUEUE: Mutex<VecDeque<fn()>> = Mutex::new(VecDeque::new());
/// A warning for a dialog, shown once the main thread is done with what goes on now.
static WARNING: Mutex<Option<String>> = Mutex::new(None);

struct Saving {
    path: PathBuf,
    /// Whether the picture is on the clipboard too, or `None` if it was not meant to be.
    copied: Option<bool>,
    thread: JoinHandle<std::io::Result<()>>,
}

/// What a click on the last notification does.
#[derive(Default)]
enum Opens {
    #[default]
    Nothing,
    File(PathBuf),
    Shortcuts,
}

thread_local! {
    static HANDLE: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static SAVING: RefCell<Vec<Saving>> = const { RefCell::new(Vec::new()) };
    static NOTIFICATION: RefCell<Opens> = const { RefCell::new(Opens::Nothing) };
    /// The shortcuts that another app has taken, or an empty text.
    static TAKEN: RefCell<String> = const { RefCell::new(String::new()) };
    static TAKEN_UNREPORTED: Cell<bool> = const { Cell::new(false) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

pub fn handle() -> HWND {
    HANDLE.get()
}

/// Has the main thread do something as soon as it is done with what goes on now. May be called from every thread.
pub fn soon(work: fn()) {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner).push_back(work);
    let _ = unsafe { PostMessageW(Some(HWND(SHOWN.load(Ordering::Relaxed) as *mut _)), WORK, WPARAM(0), LPARAM(0)) };
}

/// Something else is known about a newer version.
pub fn show_update() {
    settings_window::refresh();
}

pub fn exit() {
    let _ = unsafe { DestroyWindow(handle()) };
}

/// `silent` when it was started by Windows, not by the user: only problems are reported.
pub fn run(silent: bool) {
    let _ = unsafe { OleInitialize(None) }; // for the dialogs of Windows
    let is_first_run = state::is_first_run();
    appearance::choose(settings(|s| s.theme));
    if is_first_run && let Err(e) = state::save() {
        return message_and_log(&strings::start_failed(&e.to_string()));
    }
    registry::refresh_start_with_windows();
    desktop_shortcut::refresh();
    TASKBAR_CREATED.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    register_class(CLASS, window_proc, app_icon(32));
    match create_window(CLASS, &single_instance::title(), WINDOW_EX_STYLE(0), Rect::default()) {
        Ok(hwnd) => {
            HANDLE.set(hwnd);
            SHOWN.store(hwnd.0 as isize, Ordering::Relaxed);
        }
        Err(e) => return message_and_log(&strings::start_failed(&e.message())),
    }
    add_tray_icon();
    let show_start = !silent && settings(|s| s.show_start_window);
    let registered = register_hotkeys(!show_start);
    if show_start {
        let _ = unsafe { PostMessageW(Some(handle()), SHOW_START, WPARAM(0), LPARAM(0)) };
    } else if !silent && registered {
        let shortcut = settings(|s| s.region_hotkey.to_string());
        notify(strings::ready_title(), &strings::ready_text(&shortcut), false, Opens::Nothing);
    }

    trim_memory();
    let mut msg = MSG::default();
    // SAFETY: the usual message loop.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if !settings_window::handle_dialog_message(&msg) {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
    finish_saving(); // exiting right after a capture must not lose the picture
}

fn message_and_log(text: &str) {
    crash::log(text);
    message(None, text, MB_ICONERROR);
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if !crash::is_broken() && hwnd == handle() && on_message(hwnd, msg, wp, lp) {
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn on_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
    match msg {
        WM_HOTKEY => {
            trace::start(&format!("shortcut {}", wp.0));
            match wp.0 as i32 {
                REGION => capture_region(),
                SCREEN => capture_screen(settings(|s| s.include_taskbar)),
                RECORD => record(),
                PAUSE => control::toggle_pause(),
                _ => return false,
            }
        }
        WM_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), wp.0) };
            if wp.0 != TRAY_TIMER {
                trace::go_on("waited");
            }
            match wp.0 {
                REGION_TIMER | LATER_TIMER => capture_region(),
                SCREEN_TIMER => capture_screen(true),
                NO_TASKBAR_TIMER => capture_screen(false),
                RECORD_TIMER => control::toggle(),
                TRAY_TIMER => {
                    add_tray_icon();
                    if TAKEN_UNREPORTED.get() {
                        report_taken();
                    }
                }
                _ => return false,
            }
        }
        SHOW_START => show_start(),
        SAVED => report_saved(),
        WORK => {
            let work = QUEUE.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
            if let Some(work) = work {
                work();
            }
        }
        TRAY => on_tray(lp.0 as u32 & 0xFFFF),
        WM_ENDSESSION if wp.0 != 0 => {
            save_settings();
            finish_saving(); // Windows ends the process as soon as this returns
        }
        WM_CLOSE => _ = unsafe { DestroyWindow(hwnd) },
        WM_DESTROY => {
            // First: whatever fails below, the process must not stay behind without a window.
            unsafe {
                PostQuitMessage(0);
                let _ = SetWindowTextW(hwnd, &HSTRING::from(CLOSING));
            }
            overlay::close();
            control::shutdown();
            suspend_hotkeys();
            print_screen::stop();
            tray::remove(hwnd);
            save_settings();
        }
        // Explorer restarted and forgot every tray icon.
        _ if msg == TASKBAR_CREATED.get() && msg != 0 => add_tray_icon(),
        _ => return false,
    }
    true
}

/// Tells the user when that fails, but goes on.
pub fn save_settings() {
    if let Err(e) = state::save() {
        crash::log(&format!("settings: {e}"));
    }
}

/// The answer to opening the exe: a window, because a notification is easily missed and Windows hides new tray icons.
fn show_start() {
    if overlay::is_open() {
        return;
    }
    add_tray_icon(); // the window says where it is
    if !settings_window::is_open() {
        register_hotkeys(false); // the other app may be gone by now
    }
    settings_window::open_start(&TAKEN.with_borrow(String::clone));
}

pub fn open_settings(page: Page) {
    if !overlay::is_open() {
        settings_window::open(page);
    }
}

/// Another language or another shortcut: the icon says both.
pub fn on_settings_saved() {
    tray::remove(handle());
    add_tray_icon();
}

// ---- capture

fn start_timer(id: usize, ms: u32) {
    unsafe { SetTimer(Some(handle()), id, ms, None) };
}

/// The first capture of a new user, from the start window.
pub fn try_capture() {
    trace::start("start window: capture");
    settings_window::close_start(true); // without fading out
    start_timer(REGION_TIMER, FRAME_MS);
}

/// How long the menu that was just closed may still be seen.
fn menu_time() -> u32 {
    let is_on = |what| {
        let mut on = windows::core::BOOL::from(false);
        // SAFETY: there is room for the answer.
        let asked = unsafe { SystemParametersInfoW(what, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        asked.is_err() || on.as_bool()
    };
    if is_on(SPI_GETUIEFFECTS) && is_on(SPI_GETSELECTIONFADE) { FADE_TIME } else { FRAME_MS }
}

fn capture_region() {
    if scroll_capture::is_open() {
        return scroll_capture::copy(); // the same keys that began it end it
    }
    if overlay::is_open() || dialog_waits() {
        return;
    }
    open_overlay(Purpose::Capture);
}

fn open_overlay(purpose: Purpose) {
    let _ = unsafe { KillTimer(Some(handle()), LATER_TIMER) };
    countdown::close();
    if let Err(reason) = overlay::open(purpose) {
        report_error(&reason);
    }
}

/// For what disappears when a shortcut is pressed, such as an open menu. The countdown is shown in the middle of the monitor with
/// the mouse, and clicks go through it.
fn capture_later() {
    let monitor = screen::monitor_at(Rect::at(mouse()));
    let from = now();
    countdown::show(monitor.bounds, &monitor, from, from + LATER_SECONDS as i64 * SECOND);
    start_timer(LATER_TIMER, LATER_SECONDS as u32 * 1000);
}

/// A whole monitor, to a file and to the clipboard, so that it can be pasted at once. Of several, the user clicks the one.
fn capture_screen(with_taskbar: bool) {
    if overlay::is_open() {
        return;
    }
    let area = screen::all();
    let monitors = screen::monitors(area);
    if monitors.len() > 1 {
        if !dialog_waits() {
            open_overlay(Purpose::Screen { with_taskbar });
        }
        return;
    }
    trace::start("capture screen");
    let (pointer, place, mut watermark) = settings(|s| (s.capture_cursor, s.image_stamp, s.watermark()));
    let mut image = match screen::capture(area, pointer) {
        Ok(image) => image,
        Err(reason) => return report_error(&reason),
    };
    trace::mark("captured");
    play_shutter();
    let Some(monitor) = monitors.first() else { return };
    let (shown, scale) = (monitor.part(with_taskbar).intersect(image.bounds()), monitor.scale);
    let mut stamp = Stamp::new(place, local_time());
    stamp.fit(shown, scale);
    watermark.fit(shown, scale);
    let (content, picture) =
        watermark.while_on(&mut image, |image| stamp.while_on(image, |image| (Content::picture(image, shown), Picture::new(image, shown))));
    drop(image);
    keep_screen(content, picture);
}

/// What is heard at once, while the picture is still being saved.
pub fn play_shutter() {
    /// Windows plays it from here while the program goes on.
    static SOUND: OnceLock<Vec<u8>> = OnceLock::new();
    if settings(|s| s.capture_sound) {
        let sound = SOUND.get_or_init(shutter::wav);
        // SAFETY: it is a whole file, and stays where it is until the program ends. Without a device for sound nothing is heard.
        let _ = unsafe { PlaySoundW(PCWSTR(sound.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    }
}

/// Copies and saves the picture of a whole monitor.
pub fn keep_screen(content: Option<Content>, picture: Picture) {
    let (folder, format) = settings(|s| (s.save_folder.clone(), s.format));
    let copied = content.is_some_and(|c| c.hand_over(handle()));
    trace::mark("copied");
    save_in_background(picture, export::new_file_path(&folder, export::extension(format), local_time()), format, Some(copied));
}

/// `copied` says whether the picture is on the clipboard too, or `None` if it was not meant to be.
pub fn save_in_background(picture: Picture, path: PathBuf, format: ImageFormat, copied: Option<bool>) {
    let quality = settings(|s| s.jpeg_quality);
    let (target, hwnd) = (path.clone(), handle().0 as isize);
    let work = move || {
        let result = export::save(&picture, &target, format, quality);
        drop(picture);
        let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), SAVED, WPARAM(0), LPARAM(0)) };
        result
    };
    match thread::Builder::new().name("Save".into()).stack_size(512 * 1024).spawn(work) {
        Ok(thread) => SAVING.with_borrow_mut(|s| s.push(Saving { path, copied, thread })),
        Err(e) => save_failed(&path, &e.to_string()),
    }
}

fn save_failed(path: &std::path::Path, reason: &str) {
    crash::log(&format!("{}: {reason}", path.display()));
    notify(strings::save_failed_title(), &format!("{}\n{reason}", path.display()), true, Opens::Nothing);
}

fn finish_saving() {
    for saving in SAVING.take() {
        let _ = saving.thread.join();
    }
}

fn report_saved() {
    trace::mark("saved");
    trace::flush();
    // The message is the last thing such a thread sends, so it is over in a moment.
    let mut done: Vec<Saving> = SAVING.with_borrow_mut(|all| {
        let (done, rest) = std::mem::take(all).into_iter().partition(|s| s.thread.is_finished());
        *all = rest;
        done
    });
    if done.is_empty() {
        // It has sent the message but is not quite over: then this one waits for it.
        done = SAVING.with_borrow_mut(|all| (!all.is_empty()).then(|| all.remove(0))).into_iter().collect();
    }
    for saving in done {
        let shown = saving.path.to_string_lossy().into_owned();
        match (saving.thread.join(), saving.copied) {
            (Ok(Err(e)), _) => save_failed(&saving.path, &e.to_string()),
            (_, Some(false)) => _ = notify(strings::saved_title(), strings::clipboard_busy(), true, Opens::File(saving.path)),
            (_, copied) if settings(|s| s.notify_after_save) => {
                let title = if copied.is_some() { strings::saved_and_copied_title() } else { strings::saved_title() };
                notify(title, &strings::saved_text(&shown), false, Opens::File(saving.path));
            }
            _ => {}
        }
    }
    trim_memory();
}

// ---- shortcuts

/// `report` says whether to tell the user about shortcuts that another app has taken. Returns whether all of them work.
fn register_hotkeys(report: bool) -> bool {
    suspend_hotkeys();
    let wanted = settings(|s| [(REGION, s.region_hotkey), (SCREEN, s.screen_hotkey), (RECORD, s.record_hotkey)]);
    if !wanted.iter().any(|k| k.1.is_plain_print_screen()) {
        print_screen::stop();
    }
    TAKEN_UNREPORTED.set(false);
    let taken: Vec<String> = wanted.into_iter().filter(|&(id, key)| !register(id, key)).map(|(_, key)| key.to_string()).collect();
    let all_work = taken.is_empty();
    TAKEN.set(taken.join(", "));
    update_pause_hotkey();
    if !all_work && report && !settings_window::is_open() {
        report_taken(); // else the settings report it once they close
    }
    all_work
}

fn report_taken() {
    let title = TAKEN.with_borrow(|taken| strings::shortcut_taken_title(taken));
    // While Windows starts there may be no icon yet for the notification to come from.
    TAKEN_UNREPORTED.set(!notify(&title, strings::shortcut_taken_text(), true, Opens::Shortcuts));
}

/// Returns false when Windows refuses the key, which another app has taken. A key that is not set is fine.
fn register(id: i32, hotkey: Hotkey) -> bool {
    let Some(key) = hotkey.key else { return true };
    if hotkey.is_plain_print_screen() {
        return print_screen::start(handle(), WM_HOTKEY, id as usize);
    }
    let modifiers = HOT_KEY_MODIFIERS(keys::modifiers_to_windows(hotkey.modifiers)) | MOD_NOREPEAT;
    unsafe { RegisterHotKey(Some(handle()), id, modifiers, keys::to_windows(key)) }.is_ok()
}

fn unregister(id: i32) {
    let _ = unsafe { UnregisterHotKey(Some(handle()), id) };
}

/// The pause shortcut belongs to other apps while nothing is recorded. If one of them keeps it, the bar and the tray menu still
/// pause; a message about it would only end up in the video.
fn update_pause_hotkey() {
    unregister(PAUSE);
    if control::can_pause() {
        register(PAUSE, settings(|s| s.pause_hotkey));
    }
}

/// Lets any shortcut, including the current ones, be typed into a box of the settings window.
pub fn record_hotkeys_in(the_box: HWND) {
    suspend_hotkeys();
    print_screen::start(the_box, WM_KEYUP, VK_SNAPSHOT.0 as usize);
}

pub fn resume_hotkeys() {
    register_hotkeys(true);
}

fn suspend_hotkeys() {
    [REGION, SCREEN, RECORD, PAUSE].into_iter().for_each(unregister);
}

// ---- tray

/// While Windows starts, the taskbar can be too busy to take the icon: then it is tried again.
fn add_tray_icon() {
    if !show_tray_icon() {
        start_timer(TRAY_TIMER, 2000);
    }
}

fn show_tray_icon() -> bool {
    let shortcut = settings(|s| s.region_hotkey.to_string());
    let tip = match () {
        _ if control::is_paused() => strings::tray_tip_paused().to_owned(),
        _ if control::is_recording() => strings::tray_tip_recording().to_owned(),
        _ => strings::tray_tip(&shortcut),
    };
    tray::show(handle(), &tip, control::is_recording())
}

/// Returns whether the taskbar took it.
fn notify(title: &str, text: &str, is_warning: bool, opens: Opens) -> bool {
    NOTIFICATION.set(opens);
    tray::notify(handle(), title, text, is_warning)
}

/// On top of everything, but without the keyboard: it may come in the middle of a game.
fn show_warning() {
    let Some(text) = WARNING.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
    message(None, &text, MB_ICONWARNING | MB_TOPMOST);
}

/// Whether a dialog of SnapLite waits for an answer, which comes to the front then. An overlay would cover it meanwhile.
fn dialog_waits() -> bool {
    const DIALOG_CLASS: &[u16] = &[b'#' as u16, b'3' as u16, b'2' as u16, b'7' as u16, b'7' as u16, b'0' as u16];
    unsafe extern "system" fn find(hwnd: HWND, found: LPARAM) -> windows::core::BOOL {
        let mut class = [0u16; 8];
        // SAFETY: Windows writes no more than there is room for.
        let length = unsafe { GetClassNameW(hwnd, &mut class) };
        // SAFETY: it only asks.
        let is_dialog = unsafe { IsWindowVisible(hwnd).as_bool() } && class[..length.max(0) as usize] == *DIALOG_CLASS;
        if is_dialog {
            // SAFETY: `found` is the place below, which lives during the call.
            unsafe { *(found.0 as *mut HWND) = hwnd };
        }
        (!is_dialog).into()
    }
    let mut found = HWND::default();
    // SAFETY: the windows of this thread are listed while `found` lives.
    let _ = unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(find), LPARAM(&raw mut found as isize)) };
    if found.is_invalid() {
        return false;
    }
    let _ = unsafe { SetForegroundWindow(found) };
    true
}

/// While a dialog waits, the shortcut does not begin a recording; it still ends one.
fn record() {
    if control::is_recording() || !dialog_waits() {
        control::toggle();
    }
}

fn report_error(reason: &str) {
    crash::log(reason);
    notify(strings::error_title(), reason, true, Opens::Nothing);
}

/// A click on the notification shows the file, if there is one.
pub fn report_recording(title: &str, text: &str, is_warning: bool, file: Option<PathBuf>) {
    notify(title, text, is_warning, file.map_or(Opens::Nothing, Opens::File));
}

/// A recording ended before the user ended it. While Windows holds notifications back, as during a presentation or a game on the whole
/// screen, the user would think that it still goes on: a dialog says it then. Other warnings stay notifications, as they come when the
/// user just did something.
pub fn report_stopped(title: &str, text: &str, file: Option<PathBuf>) {
    if tray::shows_notifications() {
        return report_recording(title, text, true, file);
    }
    trace::start("a dialog for a stopped recording");
    trace::flush();
    *WARNING.lock().unwrap_or_else(PoisonError::into_inner) = Some(format!("{title}\n\n{text}"));
    soon(show_warning);
}

/// A recording started, paused or ended.
pub fn on_recording_changed() {
    show_tray_icon();
    if !settings_window::is_open() {
        update_pause_hotkey(); // a box there may be waiting for this very key
    }
}

fn on_tray(event: u32) {
    match event {
        WM_LBUTTONUP if control::is_recording() => control::toggle(),
        WM_LBUTTONUP => capture_region(),
        WM_RBUTTONUP => show_menu(),
        NIN_BALLOONUSERCLICK => match NOTIFICATION.take() {
            Opens::Shortcuts => open_settings(Page::Shortcuts),
            Opens::File(file) if file.exists() => explorer::show_file(&file),
            _ => {}
        },
        _ => {}
    }
}

fn show_menu() {
    use super::menu::PopupMenu;

    const LATER: usize = 2;
    const SCREEN_WITH_TASKBAR: usize = 3;
    const SCREEN_WITHOUT: usize = 4;
    const RECORDING: usize = 5;
    const PAUSING: usize = 6;
    const FOLDER: usize = 7;
    const VIDEO_FOLDER: usize = 8;
    const SETTINGS: usize = 9;
    const ABOUT: usize = 10;
    const EXIT: usize = 11;
    const AREA: usize = 1;

    if overlay::is_open() {
        return;
    }
    let Some(mut menu) = PopupMenu::new() else { return };
    let s = settings(|s| s.clone());
    // The shortcut is shown on the right.
    let with = |text: &str, key: Hotkey| if key.is_set() { format!("{text}\t{key}") } else { text.to_owned() };
    let unless = |hidden: bool| if hidden { Hotkey::default() } else { s.screen_hotkey };
    menu.add(AREA, &with(strings::capture_region(), s.region_hotkey), Some(Glyph::Region), false);
    menu.add(LATER, &strings::capture_later(LATER_SECONDS), Some(Glyph::Timer), false);
    menu.add(SCREEN_WITH_TASKBAR, &with(strings::capture_screen(), unless(!s.include_taskbar)), Some(Glyph::Screen), false);
    menu.add(SCREEN_WITHOUT, &with(strings::capture_screen_no_taskbar(), unless(s.include_taskbar)), Some(Glyph::ScreenNoTaskbar), false);
    menu.add_separator();
    let (text, icon) = match control::is_recording() {
        true => (strings::stop_recording(), Glyph::Stop),
        false => (strings::record_screen(), Glyph::Record),
    };
    menu.add(RECORDING, &with(text, s.record_hotkey), Some(icon), false);
    if control::can_pause() {
        let (text, icon) = match control::is_paused() {
            true => (strings::resume_recording(), Glyph::Play),
            false => (strings::pause_recording(), Glyph::Pause),
        };
        menu.add(PAUSING, &with(text, s.pause_hotkey), Some(icon), false);
    }
    menu.add_separator();
    menu.add(FOLDER, strings::open_folder(), Some(Glyph::Image), false);
    menu.add(VIDEO_FOLDER, strings::open_video_folder(), Some(Glyph::Video), false);
    menu.add(SETTINGS, strings::settings_menu(), Some(Glyph::Sliders), false);
    menu.add(ABOUT, strings::about(), Some(Glyph::Info), false);
    menu.add_separator();
    menu.add(EXIT, strings::exit(), Some(Glyph::Exit), false);
    menu.set_default(AREA);

    let chosen = menu.show(handle());
    if [AREA, SCREEN_WITH_TASKBAR, SCREEN_WITHOUT, RECORDING].contains(&chosen) {
        trace::start(&format!("menu: chose {chosen}"));
    }
    match chosen {
        AREA => start_timer(REGION_TIMER, menu_time()),
        LATER => capture_later(),
        SCREEN_WITH_TASKBAR => start_timer(SCREEN_TIMER, menu_time()),
        SCREEN_WITHOUT => start_timer(NO_TASKBAR_TIMER, menu_time()),
        RECORDING if control::is_recording() => control::toggle(),
        RECORDING => start_timer(RECORD_TIMER, menu_time()),
        PAUSING => control::toggle_pause(),
        FOLDER => explorer::open_folder(&s.save_folder),
        VIDEO_FOLDER => explorer::open_folder(&s.video_folder),
        SETTINGS => open_settings(Page::Pictures),
        ABOUT => open_settings(Page::About),
        EXIT => exit(),
        _ => {}
    }
}
