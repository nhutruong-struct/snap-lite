//! What runs while SnapLite waits in the menu bar: the icon and its menu, the global shortcuts, and the pictures that are being saved.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationDelegate};
use objc2_foundation::{NSNotification, NSObjectProtocol};
use snaplite_core::app::hotkey::Hotkey;
use snaplite_core::app::settings::ImageFormat;
use snaplite_core::geometry::Rect;
use snaplite_core::icons::Glyph;
use snaplite_core::overlay::monitor_at;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::stamp::Stamp;
use snaplite_core::{strings, taskbars};

use super::clipboard::Content;
use super::event_loop::{self, Timer};
use super::hotkeys::{self, Shortcut};
use super::menu::Entry;
use super::notifications::{self, Opens};
use super::overlay::{self, Purpose};
use super::recording::countdown;
use super::screen::{self, Displays};
use super::{
    appearance, autostart, be_in_the_background, desktop_shortcut, dialog, files, local_time, main_thread, now, permission, regions,
    scroll_capture, settings_window, single_instance, tray, trim_memory,
};
use crate::export::{self, Picture};
use crate::settings_layout::{Desktop, Page};
use crate::state::{self, settings};
use crate::{error_log, recording_control as control, trace, update};

/// Long enough for a menu or a window to fade out, or it would be in the picture.
const FADE_TIME: u32 = 250;
/// Seconds to open a menu or arrange windows before the screen is captured.
const LATER_SECONDS: i32 = 5;

// The entries of the menu.
const AREA: isize = 1;
const LATER: isize = 2;
const SCREEN_WITH_TASKBAR: isize = 3;
const SCREEN_WITHOUT: isize = 4;
const RECORDING: isize = 5;
const PAUSING: isize = 6;
const FOLDER: isize = 7;
const VIDEO_FOLDER: isize = 8;
const PARTS: isize = 9;
const SETTINGS: isize = 10;
const ABOUT: isize = 11;
const EXIT: isize = 12;

struct Saving {
    path: PathBuf,
    /// Whether the picture is on the clipboard too, or `None` if it was not meant to be.
    copied: Option<bool>,
    thread: JoinHandle<std::io::Result<()>>,
}

thread_local! {
    static SAVING: RefCell<Vec<Saving>> = const { RefCell::new(Vec::new()) };
    /// The shortcuts that cannot be had, or an empty text.
    static TAKEN: RefCell<String> = const { RefCell::new(String::new()) };
    static LATER_TIMER: Timer = const { Timer::new() };
    static IS_CAPTURING: Cell<bool> = const { Cell::new(false) };
}

define_class!(
    /// Hears what macOS tells an app.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnapLiteDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_launch(&self, _: &NSNotification) {
            start(autostart::is_login());
        }

        /// The app was opened again.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn should_reopen(&self, _: &NSApplication, _: bool) -> bool {
            show_start_window();
            false
        }

        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn displays_changed(&self, _: &NSNotification) {
            overlay::on_displays_changed();
            get_ready();
        }

        /// The last that is heard of macOS: the program does not come back from its loop.
        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _: &NSNotification) {
            overlay::close();
            control::shutdown();
            hotkeys::drop_all();
            save_settings();
            finish_saving(); // exiting right after a capture must not lose the picture
            notifications::clear();
        }
    }

    impl Delegate {
        /// A copy in another folder was opened.
        #[unsafe(method(showAgain:))]
        fn show_again(&self, _: &NSNotification) {
            show_start_window();
        }

        /// A newer copy takes over.
        #[unsafe(method(exitForOther:))]
        fn exit_for_other(&self, _: &NSNotification) {
            exit();
        }
    }
);

/// Has the main thread do something as soon as it is done with what goes on now. May be called from every thread.
pub fn soon(work: fn()) {
    event_loop::post(work);
}

pub fn run() {
    let thread = main_thread();
    be_in_the_background();
    // SAFETY: that is how an object is made. It lives until the program ends, because this function does not return before.
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(thread), init] };
    let app = NSApplication::sharedApplication(thread);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    single_instance::listen(&delegate);
    app.run();
}

/// `silent` when it was started by the login, not by the user: only problems are reported.
fn start(silent: bool) {
    appearance::choose(settings(|s| s.theme));
    if state::is_first_run()
        && let Err(e) = state::save()
    {
        let text = strings::start_failed(&e.to_string());
        error_log::log(&text);
        dialog::message(&text);
        return exit();
    }
    desktop_shortcut::refresh();
    notifications::listen();
    show_tray_icon();
    hotkeys::listen(on_shortcut);
    // Without the permission nothing can be captured, so then the window is of use whatever the settings say.
    let show_start = !silent && (settings(|s| s.show_start_window) || !permission::sees_screen());
    let all_work = register_hotkeys(!show_start);
    if show_start {
        show_start_window();
    } else if !silent && all_work {
        let shortcut = settings(|s| s.region_hotkey.shown());
        notifications::show(strings::ready_title(), &strings::ready_text(&shortcut), false, Opens::Nothing);
    }
    get_ready();
    trim_memory();
}

/// Without a permission macOS would ask for it right at the start.
fn get_ready() {
    if permission::sees_screen() {
        screen::prepare();
    }
}

pub fn exit() {
    NSApplication::sharedApplication(main_thread()).terminate(None);
}

/// Goes on even if that fails.
pub fn save_settings() {
    if let Err(e) = state::save() {
        error_log::log(&format!("settings: {e}"));
    }
}

/// The answer to opening the program: a window, because a notification is easily missed.
fn show_start_window() {
    if overlay::is_open() {
        return;
    }
    if !settings_window::is_open() {
        register_hotkeys(false); // they may be free by now
    }
    settings_window::open_start(desktop());
}

/// What macOS does for the app now.
pub fn desktop() -> Desktop {
    Desktop {
        missing: permission::missing(),
        shortcut: desktop_shortcut::state(),
        update: update::state(),
        ..Desktop::usual(TAKEN.with_borrow(String::clone))
    }
}

/// Something else is known about a newer version.
pub fn show_update() {
    settings_window::refresh(desktop());
}

pub fn open_settings(page: Page) {
    if !overlay::is_open() {
        settings_window::open(page, desktop());
    }
}

/// Another language or another shortcut: the icon says both.
pub fn on_settings_saved() {
    show_tray_icon();
}

// ---- capture

/// The first capture of a new user, from the start window.
pub fn try_capture() {
    settings_window::close_start();
    after_fading(capture_region);
}

fn after_fading(work: fn()) {
    LATER_TIMER.with(|t| t.start(FADE_TIME, work));
}

/// Returns false, and has macOS ask the user, when it does not show SnapLite the screen.
fn may_capture() -> bool {
    let may = permission::sees_screen();
    if !may {
        permission::ask_for_screen();
    }
    may
}

fn capture_region() {
    if scroll_capture::is_open() {
        return scroll_capture::copy(); // the same keys that began it end it
    }
    if overlay::is_open() || dialog::is_waiting() {
        return;
    }
    LATER_TIMER.with(Timer::stop);
    countdown::close();
    if may_capture()
        && let Err(reason) = overlay::open(Purpose::Capture)
    {
        report_error(&reason);
    }
}

/// For what disappears when a shortcut is pressed, such as an open menu. The countdown is shown in the middle of the display with
/// the mouse, and clicks go through it.
fn capture_later() {
    if !may_capture() {
        return;
    }
    let displays = Displays::now();
    let area = displays.with_most_of(Rect::at(screen::mouse(&displays))).map_or(Rect::default(), |d| d.pixels);
    let from = now();
    countdown::show(area, &displays, from, from + LATER_SECONDS as i64 * SECOND);
    LATER_TIMER.with(|t| t.start(LATER_SECONDS as u32 * 1000, capture_region));
}

/// To a file and to the clipboard, so that it can be pasted at once.
fn capture_screen(with_taskbar: bool) {
    if overlay::is_open() || !may_capture() || IS_CAPTURING.replace(true) {
        return;
    }
    trace::start("capture screen");
    let displays = Displays::now();
    let (pointer, place, mut watermark) = settings(|s| (s.capture_cursor, s.image_stamp, s.watermark()));
    let (folder, format) = settings(|s| (s.save_folder.clone(), s.format));
    let image = screen::capture(&displays, pointer);
    IS_CAPTURING.set(false);
    let mut image = match image {
        Ok(image) => image,
        Err(reason) => return report_error(&reason),
    };
    let monitors = displays.monitors_in(displays.bounds());
    let shown = if with_taskbar { image.bounds() } else { taskbars::remove(&mut image, &monitors) };
    trace::mark("captured");
    let scale = monitor_at(&monitors, shown).scale;
    let mut stamp = Stamp::new(place, local_time());
    stamp.fit(shown, scale);
    watermark.fit(shown, scale);
    let (content, picture) = watermark.while_on(&mut image, |image| {
        stamp.while_on(image, |image| (Content::picture(image, shown, scale), Picture::new(image, shown).with_scale(scale)))
    });
    drop(image);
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
    error_log::log(&format!("{}: {reason}", path.display()));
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
    let mut done: Vec<Saving> = SAVING.with_borrow_mut(|all| all.extract_if(.., |s| s.thread.is_finished()).collect());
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
    match shortcut {
        Shortcut::Region => capture_region(),
        Shortcut::Screen => capture_screen(settings(|s| s.include_taskbar)),
        Shortcut::Record => record(),
        Shortcut::Pause => control::toggle_pause(),
    }
}

fn record() {
    if control::is_recording() || overlay::is_open() || !dialog::is_waiting() && may_capture() {
        control::toggle();
    }
}

/// `report` says whether to tell the user about shortcuts that cannot be had. Returns whether all of them work.
fn register_hotkeys(report: bool) -> bool {
    hotkeys::drop_all();
    let wanted =
        settings(|s| [(Shortcut::Region, s.region_hotkey), (Shortcut::Screen, s.screen_hotkey), (Shortcut::Record, s.record_hotkey)]);
    let taken: Vec<String> = wanted.into_iter().filter(|&(what, key)| !hotkeys::take(what, key)).map(|(_, key)| key.shown()).collect();
    let all_work = taken.is_empty();
    TAKEN.set(taken.join(", "));
    update_pause_hotkey();
    if !all_work && report && !settings_window::is_open() {
        let title = TAKEN.with_borrow(|taken| strings::shortcut_taken_title(taken)); // else the settings report it once they close
        notifications::show(&title, strings::shortcut_taken_text(), true, Opens::Shortcuts);
    }
    all_work
}

/// The pause shortcut belongs to other apps while nothing is recorded. If it cannot be had, the bar and the menu still pause; a
/// message about it would only end up in the video.
fn update_pause_hotkey() {
    hotkeys::drop(Shortcut::Pause);
    if control::can_pause() {
        hotkeys::take(Shortcut::Pause, settings(|s| s.pause_hotkey));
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
    let shortcut = settings(|s| s.region_hotkey.shown());
    let tip = match () {
        _ if control::is_paused() => strings::tray_tip_paused().to_owned(),
        _ if control::is_recording() => strings::tray_tip_recording().to_owned(),
        _ => strings::tray_tip(&shortcut),
    };
    tray::show(&tip, control::is_recording());
}

fn report_error(reason: &str) {
    error_log::log(reason);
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
    if !settings_window::is_open() {
        update_pause_hotkey(); // a box there may be waiting for this very key
    }
}

/// The icon was clicked while it says that something is recorded.
pub fn on_stop_click() {
    if control::is_recording() {
        control::toggle();
    }
}

pub fn menu() -> Vec<Entry> {
    let s = settings(|s| s.clone());
    let entry = |id, text: &str, icon, key: Hotkey| Entry::new(id, text, Some(icon)).key(key);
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
    ]);
    if !regions::are_allowed(false) {
        all.push(entry(PARTS, strings::recognize_parts(), Glyph::Box, none));
    }
    all.extend([
        entry(SETTINGS, strings::settings_menu(), Glyph::Sliders, none),
        entry(ABOUT, strings::about(), Glyph::Info, none),
        Entry::line(),
        entry(EXIT, strings::exit(), Glyph::Exit, none),
    ]);
    all
}

/// An entry of the menu was clicked.
pub fn choose(id: isize) {
    if overlay::is_open() {
        return;
    }
    match id {
        AREA => after_fading(capture_region),
        LATER => capture_later(),
        SCREEN_WITH_TASKBAR => after_fading(|| capture_screen(true)),
        SCREEN_WITHOUT => after_fading(|| capture_screen(false)),
        RECORDING if control::is_recording() => control::toggle(),
        RECORDING => after_fading(record),
        PAUSING => control::toggle_pause(),
        FOLDER => files::open_folder(&settings(|s| s.save_folder.clone())),
        VIDEO_FOLDER => files::open_folder(&settings(|s| s.video_folder.clone())),
        PARTS => _ = regions::are_allowed(true),
        SETTINGS => open_settings(Page::Pictures),
        ABOUT => open_settings(Page::About),
        EXIT => exit(),
        _ => {}
    }
}
