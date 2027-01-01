//! Whether there is a scenario for everything. Each list here is taken from the code of SnapLite: a new button, setting or ending does
//! not compile or fails a test until it says here what tries it, or why only a person can.

#![cfg(test)]

use snaplite_core::app::settings::Settings;
use snaplite_core::app::settings_layout::{Desktop, Layout, id};
use snaplite_core::overlay::buttons::ButtonId;
use snaplite_core::recording::plan::RecordingEnd;

use crate::scenarios::{ALL, LISTENING};

enum By {
    Scenario(&'static str),
    /// Why no scenario can.
    Hand(&'static str),
}
use By::{Hand, Scenario};

fn check(what: &str, by: By) {
    match by {
        Scenario(name) => assert!(ALL.iter().any(|s| s.name == name), "{what}: there is no scenario {name}"),
        Hand(why) => assert!(!why.is_empty()),
    }
}

fn of_button(id: ButtonId) -> By {
    Scenario(match id {
        ButtonId::Pen | ButtonId::Line | ButtonId::Arrow | ButtonId::Box | ButtonId::Ellipse => "draw_buttons",
        ButtonId::Marker | ButtonId::Text | ButtonId::Step | ButtonId::Pixelate => "draw_buttons",
        ButtonId::Tick | ButtonId::Cross => "draw_buttons",
        ButtonId::MorePens | ButtonId::MoreForms | ButtonId::MoreMarks => "draw_buttons",
        ButtonId::Color => "palette",
        ButtonId::Undo | ButtonId::Redo => "undo",
        ButtonId::Scroll => "scroll",
        ButtonId::Pin => "pin",
        ButtonId::Save => "save",
        ButtonId::Copy => "copy",
        ButtonId::Close => "leave",
        ButtonId::FullScreen | ButtonId::NoTaskbar | ButtonId::LastArea => "whole_areas",
        ButtonId::Record => "record_60",
        ButtonId::SystemSound | ButtonId::Microphone | ButtonId::Pointer | ButtonId::ClickMark => "record_choices",
        ButtonId::ClickSound | ButtonId::Countdown | ButtonId::FrameRate | ButtonId::Format => "record_choices",
    })
}

fn of_ending(end: RecordingEnd) -> By {
    match end {
        RecordingEnd::Saved => Scenario("record"),
        RecordingEnd::NothingRecorded => Scenario("countdown"),
        RecordingEnd::DisplayChanged => Hand("somebody has to unplug a display"),
        RecordingEnd::DiskFull => Hand("it needs a disk that is nearly full"),
        RecordingEnd::Failed | RecordingEnd::CutShort => Hand("the system has to fail"),
        RecordingEnd::NoMediaFoundation => Hand("it needs an edition of Windows without Media Foundation"),
        RecordingEnd::EncoderBusy => Scenario("other_recorder"),
    }
}

/// What the setting does, not only that it can be changed.
fn of_setting(key: &str) -> Option<By> {
    Some(Scenario(match key {
        "RegionHotkey" | "ScreenHotkey" | "RecordHotkey" | "PauseHotkey" => "shortcuts",
        "SaveFolder" => "save",
        "VideoFolder" => "record",
        "Format" | "JpegQuality" => "save_jpg",
        "AskWhereToSave" => "save_dialog",
        "CaptureCursor" => "pointer",
        "ImageStamp" => "stamp",
        "IncludeTaskbar" => "no_taskbar",
        "NotifyAfterSave" => return Some(Hand("messages of the system cannot be read by other programs")),
        "CaptureSound" => return Some(Hand("only a person hears whether there is a sound")),
        "Magnifier" => "magnifier",
        "Language" => "start_window",
        "Theme" => "theme",
        "RecordFps" => "record_60",
        "RecordCountdown" => "countdown",
        "RecordSystemAudio" => "system_sound",
        "RecordMicrophone" => "microphone",
        "RecordPointer" => "video_pointer",
        "RecordClickMark" | "RecordClickSound" => "clicks",
        "RecordGif" => "record_gif",
        "RecordStamp" => "video_stamp",
        "Tools" => "draw_buttons",
        "LastArea" | "LastVideoArea" => "last_area",
        "Watermark" | "WatermarkText" => "watermark",
        "ShowVideoInFolder" => "show_video",
        "ShowStartWindow" => "start_window",
        "Color" | "MarkerColor" | "LineWidth" => "palette",
        _ => return None,
    }))
}

fn of_control(control: i32) -> Option<By> {
    Some(match control {
        id::OK | id::NAV..=234 => Scenario("settings_choices"),
        id::CANCEL => Scenario("settings_cancel"),
        id::REGION..=id::FOLDER | id::VIDEO_FOLDER | id::QUALITY => Scenario("settings_fields"),
        id::WATERMARK | id::WATERMARK_TEXT => Scenario("settings_fields"),
        id::SHORTCUT => Scenario("desktop_shortcut"),
        id::PNG | id::JPG | id::ASK..=id::MAGNIFIER | id::CAPTURE_SOUND | id::FPS_30..=id::SHOW_VIDEO => Scenario("settings_choices"),
        id::COUNTDOWN..=203 | id::THEME..=212 | id::LANGUAGE..=222 => Scenario("settings_choices"),
        id::IMAGE_STAMP..=246 | id::VIDEO_STAMP..=256 => Scenario("settings_choices"),
        id::SHOW_START | id::CUSTOMIZE => Scenario("start_window"),
        id::BROWSE | id::BROWSE_VIDEOS => Hand("the dialog of the system for folders looks different everywhere"),
        id::AUTOSTART => Hand("it would change what starts with the computer of whoever runs this"),
        id::UPDATE => Scenario("update_check"),
        id::WEBSITE => Hand("it opens a page in the browser of the user"),
        id::SHOW_FILE => Hand("it shows the folder of the program, which is not one of the test"),
        id::CHANGE_SHORTCUT => Hand("another app has to have the shortcuts"),
        id::ALLOW_SCREEN | id::ALLOW_PARTS | id::LIST_KEYS => Hand("only somebody without the permission sees it"),
        _ => return None,
    })
}

#[test]
fn every_button_of_the_overlay_is_tried() {
    let tools = (0..=ButtonId::Format as u8).map(|n| {
        let all = [
            ButtonId::Pen,
            ButtonId::Line,
            ButtonId::Arrow,
            ButtonId::Box,
            ButtonId::Ellipse,
            ButtonId::Marker,
            ButtonId::Text,
            ButtonId::Step,
            ButtonId::Pixelate,
            ButtonId::Tick,
            ButtonId::Cross,
            ButtonId::MorePens,
            ButtonId::MoreForms,
            ButtonId::MoreMarks,
            ButtonId::Color,
            ButtonId::Undo,
            ButtonId::Redo,
            ButtonId::Scroll,
            ButtonId::Pin,
            ButtonId::Save,
            ButtonId::Copy,
            ButtonId::Close,
            ButtonId::FullScreen,
            ButtonId::NoTaskbar,
            ButtonId::LastArea,
            ButtonId::Record,
            ButtonId::SystemSound,
            ButtonId::Microphone,
            ButtonId::Pointer,
            ButtonId::ClickMark,
            ButtonId::ClickSound,
            ButtonId::Countdown,
            ButtonId::FrameRate,
            ButtonId::Format,
        ];
        *all.iter().find(|&&id| id as u8 == n).expect("a button is missing in this list")
    });
    tools.for_each(|id| check(&format!("{id:?}"), of_button(id)));
}

#[test]
fn every_ending_of_a_recording_is_tried() {
    RecordingEnd::ALL.into_iter().for_each(|end| check(&format!("{end:?}"), of_ending(end)));
}

#[test]
fn every_setting_is_tried() {
    let text = Settings::new("/a".into(), "/b".into()).to_text();
    for key in text.lines().filter_map(|l| l.split_once('=')).map(|(key, _)| key) {
        check(key, of_setting(key).unwrap_or_else(|| panic!("nothing says what tries the setting {key}")));
    }
}

#[test]
fn every_control_of_the_windows_is_tried() {
    crate::letters::install();
    let settings = Settings::new("/a".into(), "/b".into());
    let desktop = Desktop { shortcut: Some(false), ..Desktop::usual(String::new()) };
    let layouts = [Layout::settings(&settings, false, "", &desktop), Layout::start(&settings, false, &desktop, "")];
    for control in layouts.iter().flat_map(|l| &l.controls).filter(|c| c.id != 0) {
        let what = format!("{} ({})", control.id, control.text);
        check(&what, of_control(control.id).unwrap_or_else(|| panic!("nothing says what tries the control {what}")));
    }
}

#[test]
fn names_of_scenarios_are_different() {
    let mut names: Vec<_> = ALL.iter().map(|s| s.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), ALL.len());
    assert!(LISTENING.iter().all(|name| names.contains(name)));
}
