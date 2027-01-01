//! What runs while SnapLite waits beside the clock: the icon and its menu, the global shortcuts, and the pictures that are being
//! saved.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

use snaplite_core::app::hotkey::Hotkey;
use snaplite_core::app::settings::ImageFormat;
use snaplite_core::geometry::Rect;
use snaplite_core::icons::Glyph;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::stamp::Stamp;
use snaplite_core::strings;

use super::clipboard::{self, Content};
use super::event_loop::Timer;
use super::hotkeys::{self, Shortcut};
use super::menu::Entry;
use super::notifications::{self, Opens};
use super::overlay::Purpose;
use super::recording::countdown;
use super::{
    appearance, autostart, crash, desktop_shortcut, dialog, event_loop, files, gnome_keys, local_time, mouse, now, overlay, portal, screen,
    settings_window,
};
use super::{scroll_capture, single_instance, sound, tray, trim_memory, x};
use crate::export::{self, Picture};
use crate::settings_layout::{Desktop, Keys, Page};
use crate::state::{self, settings};
use crate::{recording_control as control, trace, update};

/// Long enough for a menu or a window to fade out, or it would be in the picture.
const FADE_TIME: u32 = 250;
/// Seconds to open a menu or arrange windows before the screen is captured.
const LATER_SECONDS: i32 = 5;

// The entries of the menu.
const AREA: i32 = 1;
const LATER: i32 = 2;
const SCREEN_WITH_TASKBAR: i32 = 3;
const SCREEN_WITHOUT: i32 = 4;
const RECORDING: i32 = 5;
const PAUSING: i32 = 6;
const FOLDER: i32 = 7;
const VIDEO_FOLDER: i32 = 8;
const SETTINGS: i32 = 9;
const ABOUT: i32 = 10;
const EXIT: i32 = 11;

struct Saving {
    path: PathBuf,
    /// Whether the picture is on the clipboard too, or `None` if it was not meant to be.
    copied: Option<bool>,
    thread: JoinHandle<std::io::Result<()>>,
}

thread_local! {
    static SAVING: RefCell<Vec<Saving>> = const { RefCell::new(Vec::new()) };
    /// The shortcuts that another app has taken, or an empty text.
    static TAKEN: RefCell<String> = const { RefCell::new(String::new()) };
    static LATER_TIMER: Timer = const { Timer::new() };
    /// What the desktop was told about shortcuts, where it is the one that has them.
    static OFFERED: RefCell<Vec<Hotkey>> = const { RefCell::new(Vec::new()) };
    static IS_CAPTURING: Cell<bool> = const { Cell::new(false) };
}

/// Has the main thread do something as soon as it is done with what goes on now. May be called from every thread.
pub fn soon(work: fn()) {
    event_loop::post(work);
}

/// `silent` when it was started by the desktop, not by the user: only problems are reported. `command` is what to do first.
pub fn run(silent: bool, command: Option<&str>) {
    let is_first_run = state::is_first_run();
    appearance::choose(settings(|s| s.theme));
    if is_first_run && let Err(e) = state::save() {
        let text = strings::start_failed(&e.to_string());
        crash::log(&text);
        return dialog::message(0, &text);
    }
    autostart::refresh();
    desktop_shortcut::refresh();
    portal::introduce();
    single_instance::answer();
    appearance::follow();
    notifications::listen();
    show_tray_icon();
    hotkeys::listen(on_shortcut);
    let show_start = !silent && command.is_none() && settings(|s| s.show_start_window);
    let all_work = register_hotkeys(!show_start);
    // Without icon and shortcuts nothing at all would be seen of it.
    let is_hidden = !silent && !all_work && !tray::has_place();
    if let Some(command) = command {
        obey(command);
    } else if show_start || is_hidden {
        show_start_window();
    } else if !silent && all_work {
        let shortcut = settings(|s| s.region_hotkey.to_string());
        notifications::show(strings::ready_title(), &strings::ready_text(&shortcut), false, Opens::Nothing);
    }

    trim_memory();
    event_loop::end_when_asked();
    event_loop::run();
    overlay::close();
    control::shutdown();
    hotkeys::drop_all();
    save_settings();
    finish_saving(); // exiting right after a capture must not lose the picture
    clipboard::leave();
}

/// What another copy of the program was started for; without a command that is to see something.
pub fn obey(command: &str) {
    match command {
        "--capture" => capture_region(),
        "--screen" => capture_screen(settings(|s| s.include_taskbar)),
        "--record" => control::toggle(),
        "--pause" => control::toggle_pause(),
        "--settings" => open_settings(Page::Pictures),
        "--exit" => event_loop::quit(),
        // Where nothing of SnapLite can be seen, this is the way to the bar: it comes back in a pause.
        _ if control::can_pause() => {
            if !control::is_paused() {
                control::toggle_pause();
            }
        }
        _ => show_start_window(),
    }
}

/// Tells the user when that fails, but goes on.
pub fn save_settings() {
    if let Err(e) = state::save() {
        crash::log(&format!("settings: {e}"));
    }
}

/// The answer to opening the program: a window, because a notification is easily missed and not every desktop shows icons.
fn show_start_window() {
    if overlay::is_open() {
        return;
    }
    if !settings_window::is_open() {
        register_hotkeys(false); // the other app may be gone by now
    }
    settings_window::open_start(desktop());
}

/// What this desktop does for the app.
fn desktop() -> Desktop {
    let usual = Desktop::usual(TAKEN.with_borrow(String::clone));
    let keys = match () {
        _ if hotkeys::are_possible() => usual.keys,
        _ if gnome_keys::has_list() => Keys::Listed(gnome_keys::are_listed()),
        _ => Keys::Refused(format!("{} --capture", autostart::program().file_name().unwrap_or_default().to_string_lossy())),
    };
    Desktop {
        keys,
        shows_icons: tray::has_place(),
        clicks_unknown: screen::is_wayland(),
        pointer_unknown: !screen::shows_pointer(),
        missing: Vec::new(),
        shortcut: desktop_shortcut::state(),
        update: update::state(),
    }
}

/// Something else is known about a newer version.
pub fn show_update() {
    settings_window::refresh(desktop());
}

pub fn exit() {
    event_loop::quit();
}

/// The user wants the shortcuts in the list of the desktop, or not there any more.
pub fn list_hotkeys(on: bool) {
    if on {
        gnome_keys::list(wanted_hotkeys());
    } else {
        gnome_keys::remove();
    }
    if !settings_window::is_open() {
        settings_window::open_start(desktop());
    }
}

pub fn open_settings(page: Page) {
    if !overlay::is_open() {
        settings_window::open(page, desktop());
    }
}

/// Another language or another shortcut: the icon and its menu say both.
pub fn on_settings_saved() {
    show_tray_icon();
    tray::update_menu();
}

// ---- capture

/// The first capture of a new user, from the start window.
pub fn try_capture() {
    settings_window::close_start();
    // The click was in a window that is gone by then: for its time, GNOME on Wayland would leave the keyboard where it went meanwhile.
    x::clicked_elsewhere();
    after_fading(capture_region);
}

fn after_fading(work: fn()) {
    trace::start("after a click: waiting for the menu or the window to fade out");
    LATER_TIMER.with(|t| {
        t.start(FADE_TIME, move || {
            trace::go_on("waited");
            work();
        })
    });
}

fn capture_region() {
    if scroll_capture::is_open() {
        return scroll_capture::copy(); // the same keys that began it end it
    }
    if overlay::is_open() {
        return overlay::stop_asking(); // a shortcut that seems to do nothing makes the user press it again and again
    }
    open_overlay(Purpose::Capture);
}

fn open_overlay(purpose: Purpose) {
    LATER_TIMER.with(Timer::stop);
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
    LATER_TIMER.with(|t| t.start(LATER_SECONDS as u32 * 1000, capture_region));
}

/// A whole monitor, to a file and to the clipboard, so that it can be pasted at once. Of several, the user clicks the one.
fn capture_screen(with_taskbar: bool) {
    if overlay::is_open() || IS_CAPTURING.get() {
        return;
    }
    if screen::bounds().len() > 1 {
        return open_overlay(Purpose::Screen { with_taskbar });
    }
    trace::start("capture screen");
    IS_CAPTURING.set(true);
    let area = screen::all();
    let (pointer, place, mut watermark) = settings(|s| (s.capture_cursor, s.image_stamp, s.watermark()));
    let image = screen::capture(area, pointer);
    IS_CAPTURING.set(false);
    let mut image = match image {
        Ok(image) => image,
        Err(reason) => return report_error(&reason),
    };
    trace::mark("captured");
    if !screen::is_heard() {
        sound::play_shutter();
    }
    let Some(monitor) = screen::monitors_in(area, &image).first().copied() else { return };
    let (shown, scale) = (monitor.part(with_taskbar).intersect(image.bounds()), monitor.scale);
    let mut stamp = Stamp::new(place, local_time());
    stamp.fit(shown, scale);
    watermark.fit(shown, scale);
    let (content, picture) =
        watermark.while_on(&mut image, |image| stamp.while_on(image, |image| (Content::picture(image, shown), Picture::new(image, shown))));
    drop(image);
    keep_screen(content, picture);
}

/// Copies and saves the picture of a whole monitor.
pub fn keep_screen(content: Option<Content>, picture: Picture) {
    let (folder, format) = settings(|s| (s.save_folder.clone(), s.format));
    let copied = content.is_some_and(Content::hand_over);
    trace::mark("copied");
    save_in_background(picture, export::new_file_path(&folder, export::extension(format), local_time()), format, Some(copied));
}

/// `copied` says whether the picture is on the clipboard too, or `None` if it was not meant to be.
pub fn save_in_background(picture: Picture, path: PathBuf, format: ImageFormat, copied: Option<bool>) {
    let quality = settings(|s| s.jpeg_quality);
    let target = path.clone();
    let work = move || {
        let result = export::save(&picture, &target, format, quality);
        drop(picture);
        soon(report_saved);
        result
    };
    match thread::Builder::new().name("Save".into()).stack_size(512 * 1024).spawn(work) {
        Ok(thread) => SAVING.with_borrow_mut(|s| s.push(Saving { path, copied, thread })),
        Err(e) => save_failed(&path, &e.to_string()),
    }
}

fn save_failed(path: &Path, reason: &str) {
    crash::log(&format!("{}: {reason}", path.display()));
    notifications::show(strings::save_failed_title(), &format!("{}\n{reason}", path.display()), true, Opens::Nothing);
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
            (_, Some(false)) => notifications::show(strings::saved_title(), strings::clipboard_busy(), true, Opens::File(saving.path)),
            (_, copied) if settings(|s| s.notify_after_save) => {
                let title = if copied.is_some() { strings::saved_and_copied_title() } else { strings::saved_title() };
                notifications::show(title, &strings::saved_text(&shown), false, Opens::File(saving.path));
            }
            _ => {}
        }
    }
    trim_memory();
}

// ---- shortcuts

fn on_shortcut(shortcut: Shortcut) {
    trace::start(&format!("shortcut: {shortcut:?}"));
    match shortcut {
        Shortcut::Region => capture_region(),
        Shortcut::Screen => capture_screen(settings(|s| s.include_taskbar)),
        Shortcut::Record => control::toggle(),
        Shortcut::Pause => control::toggle_pause(),
    }
}

fn wanted_hotkeys() -> [(Shortcut, Hotkey); 4] {
    settings(|s| {
        [
            (Shortcut::Region, s.region_hotkey),
            (Shortcut::Screen, s.screen_hotkey),
            (Shortcut::Record, s.record_hotkey),
            (Shortcut::Pause, s.pause_hotkey),
        ]
    })
}

/// `report` says whether to tell the user about shortcuts that another app has taken. Returns whether all of them work.
fn register_hotkeys(report: bool) -> bool {
    hotkeys::drop_all();
    let wanted = wanted_hotkeys();
    if !hotkeys::can_be_taken() {
        let is_listed = !hotkeys::are_possible() && gnome_keys::are_listed();
        let keys = wanted.map(|w| w.1).to_vec();
        // Only what is new: the desktop may ask the user about it.
        if OFFERED.with_borrow(|before| *before != keys) {
            let before = OFFERED.replace(keys);
            if is_listed {
                gnome_keys::list(wanted);
            } else {
                hotkeys::offer(&wanted, !before.is_empty());
            }
        }
        return is_listed || hotkeys::are_possible();
    }
    let now = wanted.into_iter().filter(|w| w.0 != Shortcut::Pause);
    let taken: Vec<String> = now.filter(|&(what, key)| !hotkeys::take(what, key)).map(|(_, key)| key.to_string()).collect();
    let all_work = taken.is_empty();
    TAKEN.set(taken.join(", "));
    update_pause_hotkey();
    if !all_work && report && !settings_window::is_open() {
        let title = TAKEN.with_borrow(|taken| strings::shortcut_taken_title(taken)); // else the settings report it once they close
        notifications::show(&title, strings::shortcut_taken_text(), true, Opens::Shortcuts);
    }
    all_work
}

/// The pause shortcut belongs to other apps while nothing is recorded. If one of them keeps it, the bar and the menu still pause; a
/// message about it would only end up in the video.
fn update_pause_hotkey() {
    if hotkeys::can_be_taken() {
        hotkeys::drop(Shortcut::Pause);
        if control::can_pause() {
            hotkeys::take(Shortcut::Pause, settings(|s| s.pause_hotkey));
        }
    }
}

/// Lets any shortcut, including the current ones, be typed into a box of the settings window.
pub fn suspend_hotkeys() {
    hotkeys::drop_all();
}

pub fn resume_hotkeys() {
    register_hotkeys(true);
}

// ---- icon and menu

fn show_tray_icon() {
    let shortcut = settings(|s| s.region_hotkey.to_string());
    let tip = match () {
        _ if control::is_paused() => strings::tray_tip_paused().to_owned(),
        _ if control::is_recording() => strings::tray_tip_recording().to_owned(),
        _ => strings::tray_tip(&shortcut),
    };
    tray::show(&tip, control::is_recording());
}

fn report_error(reason: &str) {
    crash::log(reason);
    notifications::show(strings::error_title(), reason, true, Opens::Nothing);
}

/// A click on the notification shows the file, if there is one.
pub fn report_recording(title: &str, text: &str, is_warning: bool, file: Option<PathBuf>) {
    notifications::show(title, text, is_warning, file.map_or(Opens::Nothing, Opens::File));
}

/// A recording ended before the user ended it.
pub fn report_stopped(title: &str, text: &str, file: Option<PathBuf>) {
    report_recording(title, text, true, file);
}

/// A recording started, paused or ended.
pub fn on_recording_changed() {
    show_tray_icon();
    tray::update_menu();
    if !settings_window::is_open() {
        update_pause_hotkey(); // a box there may be waiting for this very key
    }
}

pub fn on_tray_click() {
    if control::is_recording() { control::toggle() } else { capture_region() }
}

pub fn menu() -> Vec<Entry> {
    let s = settings(|s| s.clone());
    let entry = |id, text: &str, icon, key: Hotkey| Entry::new(id, text, Some(icon)).key(key.to_string());
    let (none, is_whole) = (Hotkey::default(), s.include_taskbar);
    let screen = |on: bool| if on { s.screen_hotkey } else { none };
    let mut all = vec![
        entry(AREA, strings::capture_region(), Glyph::Region, s.region_hotkey),
        entry(LATER, &strings::capture_later(LATER_SECONDS), Glyph::Timer, none),
        entry(SCREEN_WITH_TASKBAR, strings::capture_screen(), Glyph::Screen, screen(is_whole)),
        entry(SCREEN_WITHOUT, strings::capture_screen_no_taskbar(), Glyph::ScreenNoTaskbar, screen(!is_whole)),
        Entry::line(),
        match control::is_recording() {
            true => entry(RECORDING, strings::stop_recording(), Glyph::Stop, s.record_hotkey),
            false => entry(RECORDING, strings::record_screen(), Glyph::Record, s.record_hotkey),
        },
    ];
    if control::can_pause() {
        all.push(match control::is_paused() {
            true => entry(PAUSING, strings::resume_recording(), Glyph::Play, s.pause_hotkey),
            false => entry(PAUSING, strings::pause_recording(), Glyph::Pause, s.pause_hotkey),
        });
    }
    all.extend([
        Entry::line(),
        entry(FOLDER, strings::open_folder(), Glyph::Image, none),
        entry(VIDEO_FOLDER, strings::open_video_folder(), Glyph::Video, none),
        entry(SETTINGS, strings::settings_menu(), Glyph::Sliders, none),
        entry(ABOUT, strings::about(), Glyph::Info, none),
        Entry::line(),
        entry(EXIT, strings::exit(), Glyph::Exit, none),
    ]);
    all
}

/// An entry of the menu was clicked.
pub fn choose(id: i32) {
    if overlay::is_open() {
        return;
    }
    match id {
        AREA => after_fading(capture_region),
        LATER => capture_later(),
        SCREEN_WITH_TASKBAR => after_fading(|| capture_screen(true)),
        SCREEN_WITHOUT => after_fading(|| capture_screen(false)),
        RECORDING if control::is_recording() => control::toggle(),
        RECORDING => after_fading(control::toggle),
        PAUSING => control::toggle_pause(),
        FOLDER => files::open_folder(&settings(|s| s.save_folder.clone())),
        VIDEO_FOLDER => files::open_folder(&settings(|s| s.video_folder.clone())),
        SETTINGS => open_settings(Page::Pictures),
        ABOUT => open_settings(Page::About),
        EXIT => event_loop::quit(),
        _ => {}
    }
}
