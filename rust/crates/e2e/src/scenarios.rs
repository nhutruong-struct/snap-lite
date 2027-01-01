//! What is tried. A scenario begins with no SnapLite running and an empty folder for its settings and files; `stage` closes everything
//! after it. What is missing here on purpose is listed in `coverage`.

mod pictures;
mod pins;
mod videos;
pub mod windows;

use crate::feature::Feature;
use crate::stage::{Done, Stage};

pub struct Scenario {
    pub name: &'static str,
    pub what: &'static str,
    pub needs: &'static [Feature],
    pub play: fn(&mut Stage) -> Done,
}

const fn case(name: &'static str, what: &'static str, play: fn(&mut Stage) -> Done) -> Scenario {
    Scenario { name, what, needs: &[], play }
}

impl Scenario {
    const fn needs(self, needs: &'static [Feature]) -> Self {
        Self { needs, ..self }
    }
}

/// What records the sound of the room or of the computer: during a call, that is what others say.
pub const LISTENING: [&str; 2] = ["system_sound", "microphone"];

const VIDEO: &[Feature] = &[Feature::Mp4];

pub const ALL: &[Scenario] = &[
    // pictures
    case("copy", "an area, copied with Enter, with the shortcut and with the button", pictures::copy),
    case("save", "an area, saved with the shortcut and with the button", pictures::save),
    case("save_dialog", "being asked where to save, and cancelling that", pictures::save_dialog),
    case("save_jpg", "JPG in two qualities", pictures::save_jpg),
    case("leave", "Esc, the right button of the mouse and the button to close", pictures::leave),
    case("draw_keys", "every tool by its key", pictures::draw_with_keys),
    case("draw_buttons", "every tool by its button", pictures::draw_with_buttons),
    case("change_tool", "one tool after another by keys, also with a program for typing Vietnamese", pictures::change_tool),
    case("undo", "undo and redo by keys and by buttons", pictures::undo),
    case("marks", "a drawing chosen, moved and deleted by mouse and keys", pictures::marks),
    case("palette", "another colour and width, kept for the next time", pictures::palette),
    case("text", "typing, several lines, correcting and pasting", pictures::text),
    case("change_area", "moving and resizing the area by mouse and keys", pictures::change_area),
    case("whole_areas", "the whole display, without its taskbar, the last area, by keys and buttons", pictures::whole_areas),
    case("window", "a window with a click and with its key", pictures::window).needs(&[Feature::PickWindows]),
    case("corners", "what is outside the round corners of a window is transparent", pictures::corners)
        .needs(&[Feature::PickWindows, Feature::RoundWindows]),
    case("part", "a part of an app, and the wheel to its window", pictures::part).needs(&[Feature::PickWindows, Feature::PickParts]),
    case("color", "the colour under the mouse as text", pictures::color),
    case("crosshair", "two dashed lines through the mouse", pictures::crosshair),
    case("last_area", "the area of the last picture, after a new start too", pictures::last_area),
    case("magnifier", "enlarged pixels at the mouse, and without them", pictures::magnifier),
    case("stamp", "date and time in all places of a picture", pictures::stamp),
    case("watermark", "a text all over a picture, copied and saved", pictures::watermark),
    case("scroll", "a long picture of a page that scrolls: copied, saved, by its shortcut, cancelled", pictures::scroll)
        .needs(&[Feature::LongPictures]),
    case("pointer", "the pointer in a picture, and not in it", pictures::pointer).needs(&[Feature::PointerInPictures]),
    case("screen", "a whole display by its shortcut, saved and copied", pictures::screen),
    case("no_taskbar", "the same without the taskbar", pictures::no_taskbar),
    case("choose_display", "Esc and Enter while a display is being chosen", pictures::choose_display).needs(&[Feature::SecondDisplay]),
    case("second_display", "an area on another display", pictures::second_display).needs(&[Feature::SecondDisplay]),
    // pins
    case("pin", "a picture that stays in front where it was, by key and by button", pins::pin),
    case("pin_mouse", "dragging, zooming, making it see-through, closing with a double click", pins::mouse),
    case("pin_keys", "copy, save, size and Esc", pins::keys),
    case("pin_menu", "every entry of its menu", pins::menu),
    // the app around it
    case("tray_menu", "every entry of the menu that captures, and Exit", windows::tray_menu).needs(&[Feature::TrayIcon]),
    case("folders", "both folders from the menu", windows::folders).needs(&[Feature::TrayIcon]),
    case("start_window", "shown at the start and by a second start, its switches and buttons", windows::start_window),
    case("settings_choices", "every switch and choice of the settings", windows::settings_choices).needs(&[Feature::TrayIcon]),
    case("settings_fields", "folders, quality and all shortcuts typed into the settings", windows::settings_fields)
        .needs(&[Feature::TrayIcon, Feature::OwnShortcuts]),
    case("settings_cancel", "leaving the settings without saving", windows::settings_cancel).needs(&[Feature::TrayIcon]),
    case("update_check", "asking for a newer version", windows::update_check).needs(&[Feature::Network]),
    case("desktop_shortcut", "a shortcut on the desktop, and none again", windows::desktop_shortcut)
        .needs(&[Feature::TrayIcon, Feature::DesktopShortcut]),
    case("theme", "light and dark", windows::theme).needs(&[Feature::TrayIcon]),
    case("shortcuts", "four other shortcuts", windows::shortcuts).needs(&[Feature::OwnShortcuts]),
    case("resources", "memory and processor time after many captures", windows::resources),
    // videos
    case("record", "30 frames a second, started with Enter and stopped with the shortcut", videos::record).needs(VIDEO),
    case("record_60", "60 frames a second, started and stopped with buttons", videos::record_60).needs(VIDEO),
    case("record_gif", "a GIF", videos::record_gif),
    case("corners_in_video", "the corners of a window are black in a video", videos::corners_in_video).needs(&[
        Feature::Mp4,
        Feature::PickWindows,
        Feature::RoundWindows,
    ]),
    case("corners_in_gif", "the corners of a window are transparent in a GIF", videos::corners_in_gif)
        .needs(&[Feature::PickWindows, Feature::RoundWindows]),
    case("record_screen", "a whole display", videos::record_screen).needs(VIDEO),
    case("record_choices", "every button of the bar before a recording, kept for the next time", videos::choices),
    case("pause", "pausing and going on, by shortcut and by button", videos::pausing).needs(VIDEO),
    case("discard", "keeping and throwing away a video", videos::discard).needs(VIDEO),
    case("countdown", "a countdown, and stopping during it", videos::countdown).needs(VIDEO),
    case("video_pointer", "the pointer in a video", videos::pointer).needs(VIDEO),
    case("clicks", "a ring and a sound for each click", videos::clicks).needs(&[Feature::Mp4, Feature::Clicks]),
    case("video_stamp", "date and time in a video", videos::stamp).needs(VIDEO),
    case("video_watermark", "a text all over a video", videos::watermark).needs(VIDEO),
    case("system_sound", "what the computer plays", videos::system_sound).needs(VIDEO),
    case("microphone", "a sound track from the microphone", videos::microphone).needs(&[Feature::Mp4, Feature::Microphone]),
    case("pin_in_video", "a pin is in the video", videos::pin_in_video).needs(VIDEO),
    case("bar_over_video", "the bar dragged over what is recorded is not in the video", videos::bar_over_video)
        .needs(&[Feature::Mp4, Feature::BarLeftOut]),
    case("tray_recording", "pausing and stopping with the icon", videos::tray).needs(&[Feature::Mp4, Feature::TrayIcon]),
    case("show_video", "the folder of a finished video opens", videos::show_in_folder).needs(VIDEO),
    case("recorder_killed", "a video still plays when the recorder is killed", videos::killed).needs(VIDEO),
    case("other_recorder", "while another program records, and when one begins to", videos::other_recorder)
        .needs(&[Feature::Mp4, Feature::OtherRecorder]),
    case("exit_recording", "a video still plays when SnapLite is closed", videos::exit).needs(VIDEO),
];
