//! The icon and its menu, the start window, the settings, and what the app needs while it waits.

use std::fs;

use snaplite_core::app::hotkey::{Hotkey, Modifiers};
use snaplite_core::app::settings::{ImageFormat, Settings};
use snaplite_core::app::settings_layout::{Desktop, Layout, id};
use snaplite_core::app::theme::ThemeChoice;
use snaplite_core::geometry::Rect;
use snaplite_core::input::Key;
use snaplite_core::stamp::StampPlace;
use snaplite_core::strings::Language;

use crate::picture;
use crate::platform;
use crate::stage::{COMMAND, Done, NONE, Stage, clicks_unknown, expect, pause, pointer_unknown, seconds, wait_for};

/// The entries of the menu while nothing is recorded, without the lines between them.
pub mod entry {
    pub const AREA: usize = 0;
    pub const LATER: usize = 1;
    pub const SCREEN: usize = 2;
    pub const SCREEN_WITHOUT_TASKBAR: usize = 3;
    pub const RECORD: usize = 4;
    pub const FOLDER: usize = 5;
    pub const VIDEO_FOLDER: usize = 6;
    pub const SETTINGS: usize = 7;
    pub const ABOUT: usize = 8;
    pub const EXIT: usize = 9;
    /// Only while something is recorded; everything after it is one further down then.
    pub const PAUSE: usize = 5;
}

const AREA: Rect = Rect::from_size(203, 241, 401, 323);

pub fn tray_menu(s: &mut Stage) -> Done {
    s.show_scene()?;
    s.start()?;
    s.choose_from_tray(entry::AREA)?;
    s.wait_for_open_overlay(3.0)?;
    s.select(AREA)?;
    s.copy_and_compare(AREA, &[])?;

    s.choose_from_tray(entry::LATER)?;
    pause(seconds(3.0));
    expect(!s.is_overlay_open(), "the capture after five seconds came at once")?;
    s.wait_for_open_overlay(4.0)?;
    // Neither the menu nor the countdown is in the picture.
    s.select(AREA)?;
    s.copy_and_compare(AREA, &[])?;

    let mut heights = Vec::new();
    for (count, entry) in [entry::SCREEN, entry::SCREEN_WITHOUT_TASKBAR].into_iter().enumerate() {
        s.choose_from_tray(entry)?;
        let file = s.saved_after(count)?;
        heights.push(s.open_picture(&file)?.height());
    }
    // All displays are in it: a taskbar on only one of them leaves the height alone if another one is as high without it.
    let all = platform::displays();
    let height = |part: fn(&platform::Display) -> Rect| all.iter().fold(Rect::default(), |r, d| r.union(part(d))).height();
    expect(heights[1] < heights[0] || height(|d| d.work) == height(|d| d.bounds), "the taskbar is in both pictures")?;

    s.choose_from_tray(entry::RECORD)?;
    s.wait_for_open_overlay(3.0)?;
    s.leave_overlay()?;

    open_window(s, entry::ABOUT)?;
    s.key(Key::Escape, NONE)?;
    s.wait_for_no_window("Esc does not close it")?;

    s.choose_from_tray(entry::EXIT)?;
    wait_for("Exit does not end SnapLite", seconds(5.0), || (!s.is_running()).then_some(()))
}

pub fn folders(s: &mut Stage) -> Done {
    s.start()?;
    for (entry, folder) in [(entry::FOLDER, s.settings.save_folder.clone()), (entry::VIDEO_FOLDER, s.settings.video_folder.clone())] {
        s.choose_from_tray(entry)?;
        close_folder(&folder)?;
    }
    Ok(())
}

/// Waits until the file manager shows a folder of the test, and closes that window and no other.
pub fn close_folder(folder: &std::path::Path) -> Done {
    let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
    wait_for("the folder does not open", seconds(8.0), || platform::front_title().contains(&name).then_some(()))?;
    pause(seconds(0.5));
    if platform::front_title().contains(&name) {
        platform::close_front_window();
    }
    pause(seconds(0.5));
    Ok(())
}

pub fn start_window(s: &mut Stage) -> Done {
    s.settings.show_start_window = true;
    s.launch()?;
    let window = s.wait_for_window("the start window does not show")?;
    let layout = Layout::start(&s.settings, false, &Desktop::usual(String::new()), "SnapLite");
    // Both are saved at once.
    s.click_control(window, &layout, id::LANGUAGE + 2)?;
    s.click_control(window, &layout, id::SHOW_START)?;
    pause(seconds(0.4));
    let saved = s.saved_settings();
    expect(saved.language == Language::Japanese, "the language is not saved")?;
    expect(!saved.show_start_window, "the switch for this window is not saved")?;

    s.click_control(window, &layout, id::CUSTOMIZE)?;
    wait_for("its button does not open the settings", seconds(4.0), || {
        s.windows().iter().any(|w| w.width() != window.width()).then_some(())
    })?;
    wait_for_keys()?;
    s.key(Key::Escape, NONE)?;
    s.wait_for_no_window("Esc does not close the settings")?;

    // A second start does not start a second one, but shows this window.
    let process = s.process();
    s.start_again();
    let window = s.wait_for_window("a second start shows nothing")?;
    expect(platform::is_running(process), "the second start ended the first one")?;
    // And from there to the first capture.
    s.click_control(window, &layout, id::OK)?;
    s.wait_for_open_overlay(4.0)?;
    s.leave_overlay()
}

/// A window of SnapLite has to get the keys, or what is typed goes to what the user has open.
fn wait_for_keys() -> Done {
    let has_keys = || platform::front_title().contains("SnapLite").then_some(());
    wait_for("the settings open, but another app keeps the keys", seconds(3.0), has_keys)
}

/// Opens the settings, or their page about SnapLite.
fn open_window(s: &mut Stage, entry: usize) -> Result<Rect, String> {
    s.choose_from_tray(entry)?;
    let window = s.wait_for_window("the settings do not open")?;
    wait_for_keys()?;
    Ok(window)
}

fn open_settings(s: &mut Stage) -> Result<Rect, String> {
    open_window(s, entry::SETTINGS)
}

type Change = (i32, fn(&mut Settings));

/// Everything that is chosen by a click, page by page, and what it does to the settings. Starting with the system is not here,
/// because that would change the computer of whoever runs this.
const CHOICES: [&[Change]; 4] = [
    &[
        (id::JPG, |s| s.format = ImageFormat::Jpg),
        (id::ASK, |s| s.ask_where_to_save ^= true),
        (id::NOTIFY, |s| s.notify_after_save ^= true),
        (id::CURSOR, |s| s.capture_cursor ^= true),
        (id::TASKBAR, |s| s.include_taskbar ^= true),
        (id::MAGNIFIER, |s| s.magnifier ^= true),
        (id::IMAGE_STAMP + 4, |s| s.image_stamp = StampPlace::ALL[4]),
    ],
    &[
        (id::FPS_60, |s| s.recording.fps = 60),
        (id::COUNTDOWN + 2, |s| s.recording.countdown = 5),
        (id::VIDEO_STAMP + 3, |s| s.recording.stamp = StampPlace::ALL[3]),
        (id::SHOW_VIDEO, |s| s.show_video_in_folder ^= true),
        (id::SYSTEM_SOUND, |s| s.recording.system_sound ^= true),
        (id::MICROPHONE, |s| s.recording.microphone ^= true),
        (id::POINTER, |s| s.recording.pointer ^= true),
        (id::CLICK_MARK, |s| s.recording.click_mark ^= true),
        (id::CLICK_SOUND, |s| s.recording.click_sound ^= true),
        // The last one: a GIF has no use for some of the others.
        (id::GIF, |s| s.recording.gif = true),
    ],
    &[],
    &[(id::LANGUAGE, |s| s.language = Language::Vietnamese), (id::THEME + 2, |s| s.theme = ThemeChoice::Dark)],
];
/// The other half of those with two or more buttons.
const BACK: [&[Change]; 4] = [
    &[(id::PNG, |s| s.format = ImageFormat::Png), (id::IMAGE_STAMP, |s| s.image_stamp = StampPlace::None)],
    &[
        (id::MP4, |s| s.recording.gif = false),
        (id::FPS_30, |s| s.recording.fps = 30),
        (id::COUNTDOWN, |s| s.recording.countdown = 0),
        (id::VIDEO_STAMP, |s| s.recording.stamp = StampPlace::None),
    ],
    &[],
    &[(id::LANGUAGE + 1, |s| s.language = Language::English), (id::THEME + 1, |s| s.theme = ThemeChoice::Light)],
];

fn is_offered(choice: &&Change) -> bool {
    !(clicks_unknown() && matches!(choice.0, id::CLICK_MARK | id::CLICK_SOUND) || pointer_unknown() && choice.0 == id::CURSOR)
}

fn click_all(s: &mut Stage, window: Rect, pages: &[&[Change]; 4]) -> Done {
    let layout = s.settings_layout();
    for (page, choices) in (0..).zip(pages) {
        s.click_control(window, &layout, id::NAV + page)?;
        for (control, _) in choices.iter().filter(is_offered) {
            s.click_control(window, &layout, *control)?;
        }
    }
    Ok(())
}

pub fn settings_choices(s: &mut Stage) -> Done {
    s.start()?;
    for pages in [&CHOICES, &BACK] {
        let window = open_settings(s)?;
        click_all(s, window, pages)?;
        let layout = s.settings_layout();
        s.click_control(window, &layout, id::OK)?;
        s.wait_for_no_window("saving does not close the settings")?;
        let mut wanted = s.settings.clone();
        pages.iter().flat_map(|p| p.iter()).filter(is_offered).for_each(|(_, change)| change(&mut wanted));
        let saved = s.saved_settings();
        let (is, should) = (saved.to_text(), wanted.to_text());
        let other = is.lines().zip(should.lines()).find(|(a, b)| a != b);
        expect(other.is_none(), format!("the file has another line than expected: {other:?}"))?;
        s.settings = saved;
    }
    Ok(())
}

pub fn settings_cancel(s: &mut Stage) -> Done {
    s.start()?;
    for by_button in [false, true] {
        let window = open_settings(s)?;
        click_all(s, window, &CHOICES)?;
        if by_button {
            let layout = s.settings_layout();
            s.click_control(window, &layout, id::CANCEL)?;
        } else {
            s.key(Key::Escape, NONE)?;
        }
        s.wait_for_no_window("the settings stay open")?;
        expect(s.saved_settings() == s.settings, "something was saved")?;
    }
    Ok(())
}

pub fn settings_fields(s: &mut Stage) -> Done {
    const HELD: Modifiers = Modifiers { ctrl: true, shift: false, alt: true, win: false };
    s.start()?;
    let window = open_settings(s)?;
    let layout = s.settings_layout();
    let mut wanted = s.settings.clone();
    wanted.jpeg_quality = 55;
    wanted.save_folder = s.folder.join("Ảnh mới");
    wanted.video_folder = s.folder.join("other videos");
    let texts = [
        (id::NAV, id::FOLDER, wanted.save_folder.to_string_lossy().into_owned()),
        (id::NAV, id::QUALITY, "55".to_owned()),
        (id::NAV + 1, id::VIDEO_FOLDER, wanted.video_folder.to_string_lossy().into_owned()),
    ];
    for (page, field, text) in texts {
        s.click_control(window, &layout, page)?;
        s.click_control(window, &layout, field)?;
        s.key(Key::Char('A'), COMMAND)?;
        s.write(&text)?;
    }
    (wanted.watermark, wanted.watermark_text) = (true, "© Ảnh của tôi 100%".into());
    s.click_control(window, &layout, id::NAV + 3)?;
    s.click_control(window, &layout, id::WATERMARK)?;
    s.click_control(window, &layout, id::WATERMARK_TEXT)?;
    s.write(&wanted.watermark_text)?;
    s.click_control(window, &layout, id::NAV + 2)?;
    for (field, letter) in [(id::REGION, 'K'), (id::SCREEN, 'J'), (id::RECORD, 'R'), (id::PAUSE, 'P')] {
        s.click_control(window, &layout, field)?;
        s.key(Key::Char(letter), HELD)?;
        let key = Hotkey::new(HELD, Key::Char(letter));
        match field {
            id::REGION => wanted.region_hotkey = key,
            id::SCREEN => wanted.screen_hotkey = key,
            id::RECORD => wanted.record_hotkey = key,
            _ => wanted.pause_hotkey = key,
        }
    }
    s.click_control(window, &layout, id::OK)?;
    s.wait_for_no_window("saving does not close the settings")?;
    let (is, should) = (s.saved_settings().to_text(), wanted.to_text());
    let other = is.lines().zip(should.lines()).find(|(a, b)| a != b);
    expect(other.is_none(), format!("the file has another line than expected: {other:?}"))?;

    // They work at once: the old one no more, the new ones and the folder.
    s.shortcut(s.settings.region_hotkey);
    pause(seconds(1.0));
    expect(!s.is_overlay_open(), "the old shortcut still works")?;
    s.settings = wanted;
    s.open_overlay()?;
    s.leave_overlay()?;
    s.shortcut(s.settings.screen_hotkey);
    s.saved_after(0).map(|_| ())
}

pub fn desktop_shortcut(s: &mut Stage) -> Done {
    let file = platform::desktop_shortcut(&s.folder);
    fs::create_dir_all(file.parent().ok_or("it is in no folder")?).map_err(|e| e.to_string())?;
    s.start()?;
    for on in [true, false] {
        let window = open_settings(s)?;
        let layout = s.settings_layout();
        s.click_control(window, &layout, id::NAV + 3)?;
        s.click_control(window, &layout, id::SHORTCUT)?;
        s.click_control(window, &layout, id::OK)?;
        s.wait_for_no_window("saving does not close the settings")?;
        let is_there = || fs::symlink_metadata(&file).is_ok();
        wait_for(&format!("the shortcut is there: {}", !on), seconds(3.0), || (is_there() == on).then_some(()))?;
        expect(!on || file.exists(), "it leads nowhere")?;
    }
    Ok(())
}

/// What there is to get depends on the day, so this only asks. Replacing the app is tried by hand: see the README.
pub fn update_check(s: &mut Stage) -> Done {
    s.start()?;
    let window = open_settings(s)?;
    let layout = s.settings_layout();
    s.click_control(window, &layout, id::NAV + 4)?;
    s.click_control(window, &layout, id::UPDATE)?;
    let answered = wait_for("GitHub is not heard of", seconds(35.0), || {
        let said = fs::read_to_string(s.folder.join("trace.txt")).unwrap_or_default();
        let last = said.lines().rev().find_map(|l| l.strip_prefix("-- update: "))?.to_owned();
        (last != "Checking").then_some(last)
    })?;
    pause(seconds(0.3));
    s.photograph(window, "answer.png")?;
    let is_known = answered == "Newest" || answered.starts_with("Found") || answered.starts_with("ByHand");
    expect(is_known, format!("the answer is {answered}"))?;
    s.key(Key::Escape, NONE)?;
    s.wait_for_no_window("Esc does not close the settings")
}

pub fn theme(s: &mut Stage) -> Done {
    let mut bright = Vec::new();
    for theme in [ThemeChoice::Light, ThemeChoice::Dark] {
        s.settings.theme = theme;
        s.start()?;
        let window = open_settings(s)?;
        let photo = s.photograph(window.inflate(-12), &format!("{theme:?}.png"))?;
        bright.push(picture::brightness(&photo));
        s.key(Key::Escape, NONE)?;
        s.wait_for_no_window("Esc does not close the settings")?;
    }
    expect(bright[0] > 190 && bright[1] < 80, format!("light and dark have a brightness of {bright:?} of 255"))
}

pub fn shortcuts(s: &mut Stage) -> Done {
    const HELD: Modifiers = Modifiers { ctrl: true, shift: true, alt: true, win: false };
    let old = s.settings.region_hotkey;
    let key = |letter| Hotkey::new(HELD, Key::Char(letter));
    (s.settings.region_hotkey, s.settings.screen_hotkey) = (key('K'), key('J'));
    (s.settings.record_hotkey, s.settings.pause_hotkey) = (key('R'), key('P'));
    s.start()?;
    s.shortcut(old);
    pause(seconds(1.0));
    expect(!s.is_overlay_open(), "the usual shortcut works too")?;
    s.shortcut(s.settings.screen_hotkey);
    s.saved_after(0)?;
    s.open_overlay_to_record()?;
    s.leave_overlay()
}

pub fn resources(s: &mut Stage) -> Done {
    /// In bytes. The plan wants 20 MB while nothing was captured yet; windows leave something behind in every system.
    const MOST_MEMORY: u64 = 60 << 20;
    const LOOK: f32 = 5.0;
    s.show_scene()?;
    s.start()?;
    for _ in 0..6 {
        s.capture(AREA)?;
        s.copy_and_compare(AREA, &[])?;
    }
    s.hide_scene();
    pause(seconds(3.0)); // some of it is given back a little later
    let usage = || platform::usage(s.process()).ok_or("the system does not say what SnapLite uses");
    let before = usage()?;
    pause(seconds(LOOK));
    let after = usage()?;
    let (memory, cpu) = (after.memory >> 20, after.cpu_seconds - before.cpu_seconds);
    println!("      {memory} MB after seven captures, {:.0} ms of processor time in {LOOK} s", cpu * 1000.0);
    expect(after.memory < MOST_MEMORY, format!("it keeps {memory} MB"))?;
    expect(cpu < 0.05, format!("it needs {:.0} ms in {LOOK} s while it waits", cpu * 1000.0))
}
