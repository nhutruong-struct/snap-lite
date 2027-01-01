//! User settings, stored as key=value lines. Where the file is, is up to the caller.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use super::hotkey::{Hotkey, Modifiers};
use super::theme::ThemeChoice;
use crate::geometry::Rect;
use crate::input::Key;
use crate::overlay::DrawingStyle;
use crate::overlay::buttons::ButtonId;
use crate::overlay::toolbar;
use crate::recording::setup::{COUNTDOWNS, RecordingSetup};
use crate::stamp::StampPlace;
use crate::strings::Language;
use crate::watermark::Watermark;

pub const FILE_NAME: &str = "settings.ini";

/// As the file has them; the order is that of [`StampPlace::ALL`], [`ThemeChoice::ALL`] and [`Language::ALL`].
const STAMPS: [&str; 7] = ["None", "TopLeft", "Top", "TopRight", "BottomLeft", "Bottom", "BottomRight"];
const THEMES: [&str; 3] = ["System", "Light", "Dark"];
const LANGUAGES: [&str; 3] = ["Vietnamese", "English", "Japanese"];

/// The tools that share a button of the toolbar.
const TOOLS: [(ButtonId, &str); 9] = [
    (ButtonId::Pen, "Pen"),
    (ButtonId::Marker, "Marker"),
    (ButtonId::Line, "Line"),
    (ButtonId::Arrow, "Arrow"),
    (ButtonId::Box, "Box"),
    (ButtonId::Ellipse, "Ellipse"),
    (ButtonId::Tick, "Tick"),
    (ButtonId::Cross, "Cross"),
    (ButtonId::Step, "Step"),
];

const LINE_END: &str = if cfg!(windows) { "\r\n" } else { "\n" };

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ImageFormat {
    #[default]
    Png,
    Jpg,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub region_hotkey: Hotkey,
    pub screen_hotkey: Hotkey,
    /// Starts a screen recording, and stops it while one is running.
    pub record_hotkey: Hotkey,
    /// Pauses a recording and goes on with it; taken from other apps only while one is running.
    pub pause_hotkey: Hotkey,
    pub save_folder: PathBuf,
    pub video_folder: PathBuf,
    pub format: ImageFormat,
    pub jpeg_quality: i32,
    pub ask_where_to_save: bool,
    pub capture_cursor: bool,
    /// Where the date and time go in a picture that is copied, saved or pinned. For videos see [`RecordingSetup::stamp`].
    pub image_stamp: StampPlace,
    /// Whether pictures and videos have the text below all over them.
    pub watermark: bool,
    pub watermark_text: String,
    /// Whether the full-screen shortcut keeps the taskbar in the picture.
    pub include_taskbar: bool,
    pub notify_after_save: bool,
    /// When a picture is copied or saved.
    pub capture_sound: bool,
    /// Whether the pixels at the mouse are shown enlarged while choosing an area.
    pub magnifier: bool,
    pub theme: ThemeChoice,
    pub language: Language,
    pub recording: RecordingSetup,
    /// Whether the file manager shows a finished video in its folder.
    pub show_video_in_folder: bool,
    /// Whether opening the app shows the start window. Opening it while SnapLite runs always does.
    pub show_start_window: bool,
    pub style: DrawingStyle,
    /// What was captured last, and what was recorded last, to choose it again. Empty if nothing was.
    pub last_area: Rect,
    pub last_video_area: Rect,
}

/// A value of a list by its name or its place in the list; several names separated by commas add up their places.
fn choice(value: &str, names: &[&str]) -> Option<usize> {
    let index = match value.parse::<i64>() {
        Ok(number) => usize::try_from(number).ok()?,
        Err(_) => value.split(',').try_fold(0, |sum, part| names.iter().position(|&n| n == part.trim()).map(|i| sum | i))?,
    };
    (index < names.len()).then_some(index)
}

fn set<T>(to: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *to = value;
    }
}

fn switch(to: &mut bool, value: &str) {
    if value.eq_ignore_ascii_case("true") {
        *to = true;
    } else if value.eq_ignore_ascii_case("false") {
        *to = false;
    }
}

fn folder(to: &mut PathBuf, value: &str) {
    if Path::new(value).is_absolute() {
        *to = value.into();
    }
}

fn color(to: &mut u32, value: &str) {
    if value.len() == 6
        && value.bytes().all(|b| b.is_ascii_hexdigit())
        && let Ok(rgb) = u32::from_str_radix(value, 16)
    {
        *to = 0xFF00_0000 | rgb;
    }
}

fn area(to: &mut Rect, value: &str) {
    let numbers: Result<Vec<i32>, _> = value.split(',').map(|n| n.trim().parse()).collect();
    if let Ok(&[l, t, r, b]) = numbers.as_deref() {
        *to = Rect::new(l, t, r, b);
    }
}

/// The text of a file: UTF-8, or UTF-16 if it says so at its start, as some editors save it.
fn decode(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        char::decode_utf16(rest.as_chunks().0.iter().map(|&b| unit(b))).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// For a region, the screen, recording and pausing. With Ctrl a picture becomes a video everywhere.
fn default_hotkeys() -> [Hotkey; 4] {
    if cfg!(target_os = "macos") {
        // Macs have no PrtSc. The system itself has 3 to 6 with these keys, but not 1 and 2.
        let held = Modifiers::SHIFT | Modifiers::WIN;
        [(held, '2'), (held, '1'), (held | Modifiers::CTRL, '2'), (held | Modifiers::CTRL, '1')]
            .map(|(held, digit)| Hotkey::new(held, Key::Char(digit)))
    } else {
        [Modifiers::NONE, Modifiers::SHIFT, Modifiers::CTRL, Modifiers::CTRL | Modifiers::SHIFT]
            .map(|held| Hotkey::new(held, Key::PrintScreen))
    }
}

impl Settings {
    /// The defaults. `pictures` and `videos` are the folders of the system for these.
    pub fn new(pictures: PathBuf, videos: PathBuf) -> Self {
        let [region_hotkey, screen_hotkey, record_hotkey, pause_hotkey] = default_hotkeys();
        Self {
            region_hotkey,
            screen_hotkey,
            record_hotkey,
            pause_hotkey,
            save_folder: pictures.join("SnapLite"),
            video_folder: videos.join("SnapLite"),
            format: ImageFormat::Png,
            jpeg_quality: 90,
            ask_where_to_save: true,
            capture_cursor: false,
            image_stamp: StampPlace::None,
            watermark: false,
            watermark_text: String::new(),
            include_taskbar: true,
            notify_after_save: true,
            capture_sound: true,
            magnifier: true,
            theme: ThemeChoice::System,
            language: Language::Vietnamese,
            recording: RecordingSetup::default(),
            show_video_in_folder: true,
            show_start_window: true,
            style: DrawingStyle::default(),
            last_area: Rect::default(),
            last_video_area: Rect::default(),
        }
    }

    /// The area of the last video or of the last picture. Each is chosen for another reason, so neither replaces the other.
    pub fn last_area_of(&mut self, is_video: bool) -> &mut Rect {
        if is_video { &mut self.last_video_area } else { &mut self.last_area }
    }

    /// What pictures and videos have all over them, or nothing.
    pub fn watermark(&self) -> Watermark {
        Watermark::new(if self.watermark { &self.watermark_text } else { "" })
    }

    /// Takes over what the content of a settings file says.
    pub fn read(&mut self, file: &[u8]) {
        let text = decode(file);
        self.parse(text.split(['\r', '\n']));
    }

    /// Unknown keys and invalid values are skipped, leaving what is there.
    pub fn parse<'a>(&mut self, lines: impl IntoIterator<Item = &'a str>) {
        for line in lines {
            let Some((key, value)) = line.split_once('=') else { continue };
            self.apply(key.trim(), value.trim());
        }
    }

    fn apply(&mut self, key: &str, value: &str) {
        let recording = &mut self.recording;
        match key {
            "RegionHotkey" => set(&mut self.region_hotkey, Hotkey::parse(value)),
            "ScreenHotkey" => set(&mut self.screen_hotkey, Hotkey::parse(value)),
            "RecordHotkey" => set(&mut self.record_hotkey, Hotkey::parse(value)),
            "PauseHotkey" => set(&mut self.pause_hotkey, Hotkey::parse(value)),
            "SaveFolder" => folder(&mut self.save_folder, value),
            "VideoFolder" => folder(&mut self.video_folder, value),
            "Format" => match value {
                "Png" => self.format = ImageFormat::Png,
                "Jpg" => self.format = ImageFormat::Jpg,
                _ => {}
            },
            "JpegQuality" => set(&mut self.jpeg_quality, value.parse().ok().map(|q: i32| q.clamp(10, 100))),
            "AskWhereToSave" => switch(&mut self.ask_where_to_save, value),
            "CaptureCursor" => switch(&mut self.capture_cursor, value),
            "ImageStamp" => set(&mut self.image_stamp, choice(value, &STAMPS).map(|i| StampPlace::ALL[i])),
            "Watermark" => switch(&mut self.watermark, value),
            "WatermarkText" => self.watermark_text = value.to_owned(),
            "IncludeTaskbar" => switch(&mut self.include_taskbar, value),
            "NotifyAfterSave" => switch(&mut self.notify_after_save, value),
            "CaptureSound" => switch(&mut self.capture_sound, value),
            "Magnifier" => switch(&mut self.magnifier, value),
            "Language" => set(&mut self.language, choice(value, &LANGUAGES).map(|i| Language::ALL[i])),
            "Theme" => set(&mut self.theme, choice(value, &THEMES).map(|i| ThemeChoice::ALL[i])),
            "RecordFps" => match value {
                "30" => recording.fps = 30,
                "60" => recording.fps = 60,
                _ => {}
            },
            "RecordCountdown" => set(&mut recording.countdown, value.parse().ok().filter(|w| COUNTDOWNS.contains(w))),
            "RecordSystemAudio" => switch(&mut recording.system_sound, value),
            "RecordMicrophone" => switch(&mut recording.microphone, value),
            "RecordPointer" => switch(&mut recording.pointer, value),
            "RecordClickMark" => switch(&mut recording.click_mark, value),
            "RecordClickSound" => switch(&mut recording.click_sound, value),
            "RecordGif" => switch(&mut recording.gif, value),
            "RecordStamp" => set(&mut recording.stamp, choice(value, &STAMPS).map(|i| StampPlace::ALL[i])),
            "ShowVideoInFolder" => switch(&mut self.show_video_in_folder, value),
            "ShowStartWindow" => switch(&mut self.show_start_window, value),
            "Color" => color(&mut self.style.color, value),
            "MarkerColor" => color(&mut self.style.marker_color, value),
            "LineWidth" => set(&mut self.style.width, value.parse().ok().map(|w: i32| w.clamp(1, 20))),
            "Tools" => {
                for name in value.split(',').map(str::trim) {
                    if let Some((tool, _)) = TOOLS.iter().find(|t| t.1 == name) {
                        toolbar::remember(&mut self.style.tools, *tool);
                    }
                }
            }
            "LastArea" => area(&mut self.last_area, value),
            "LastVideoArea" => area(&mut self.last_video_area, value),
            _ => {}
        }
    }

    /// The content of the settings file.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        let mut line = |key: &str, value: &dyn std::fmt::Display| {
            // Writing into a string cannot fail.
            let _ = write!(text, "{key}={value}{LINE_END}");
        };
        let switch = |on: bool| if on { "True" } else { "False" };
        let stamp = |place: StampPlace| STAMPS[place as usize];
        let r = &self.recording;
        line("RegionHotkey", &self.region_hotkey);
        line("ScreenHotkey", &self.screen_hotkey);
        line("RecordHotkey", &self.record_hotkey);
        line("PauseHotkey", &self.pause_hotkey);
        line("SaveFolder", &self.save_folder.display());
        line("VideoFolder", &self.video_folder.display());
        line("Format", &if self.format == ImageFormat::Jpg { "Jpg" } else { "Png" });
        line("JpegQuality", &self.jpeg_quality);
        line("AskWhereToSave", &switch(self.ask_where_to_save));
        line("CaptureCursor", &switch(self.capture_cursor));
        line("ImageStamp", &stamp(self.image_stamp));
        line("IncludeTaskbar", &switch(self.include_taskbar));
        line("NotifyAfterSave", &switch(self.notify_after_save));
        line("CaptureSound", &switch(self.capture_sound));
        line("Magnifier", &switch(self.magnifier));
        line("Language", &LANGUAGES[self.language as usize]);
        line("Theme", &THEMES[self.theme as usize]);
        line("RecordFps", &r.fps);
        line("RecordCountdown", &r.countdown);
        line("RecordSystemAudio", &switch(r.system_sound));
        line("RecordMicrophone", &switch(r.microphone));
        line("RecordPointer", &switch(r.pointer));
        line("RecordClickMark", &switch(r.click_mark));
        line("RecordClickSound", &switch(r.click_sound));
        line("RecordGif", &switch(r.gif));
        line("RecordStamp", &stamp(r.stamp));
        line("ShowVideoInFolder", &switch(self.show_video_in_folder));
        line("ShowStartWindow", &switch(self.show_start_window));
        line("Color", &format_args!("{:06X}", self.style.color & 0x00FF_FFFF));
        line("MarkerColor", &format_args!("{:06X}", self.style.marker_color & 0x00FF_FFFF));
        line("LineWidth", &self.style.width);
        let tools = self.style.tools.map(|tool| TOOLS.iter().find(|t| t.0 == tool).map_or("", |t| t.1));
        line("Tools", &tools.join(","));
        for (key, r) in [("LastArea", self.last_area), ("LastVideoArea", self.last_video_area)] {
            line(key, &format_args!("{},{},{},{}", r.l, r.t, r.r, r.b));
        }
        line("Watermark", &switch(self.watermark));
        line("WatermarkText", &self.watermark_text);
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A full path of this system.
    fn root(rest: &str) -> String {
        if cfg!(windows) { format!(r"D:\{rest}") } else { format!("/{rest}") }
    }

    fn defaults() -> Settings {
        Settings::new(root("Pictures").into(), root("Videos").into())
    }

    fn parsed(lines: &[&str]) -> Settings {
        let mut s = defaults();
        s.parse(lines.iter().copied());
        s
    }

    fn back(s: &Settings) -> Settings {
        let mut read = defaults();
        read.read(s.to_text().as_bytes());
        read
    }

    #[test]
    fn the_start_window_shows_unless_it_was_turned_off() {
        assert!(defaults().show_start_window);
        assert!(parsed(&["Language=English"]).show_start_window); // written before 1.5.0
        assert!(parsed(&["ShowStartWindow=perhaps"]).show_start_window);
        assert!(!back(&Settings { show_start_window: false, ..defaults() }).show_start_window);
    }

    #[test]
    fn settings_survive_a_round_trip() {
        let mut s = defaults();
        s.region_hotkey = Hotkey::new(Modifiers::CTRL | Modifiers::SHIFT, Key::Char('X'));
        s.screen_hotkey = Hotkey::default();
        s.save_folder = root("Screenshots 2026 = ảnh 画像").into();
        s.format = ImageFormat::Jpg;
        s.jpeg_quality = 75;
        s.ask_where_to_save = false;
        s.capture_cursor = true;
        s.include_taskbar = false;
        s.notify_after_save = false;
        s.capture_sound = false;
        s.magnifier = false;
        s.image_stamp = StampPlace::BottomLeft;
        s.language = Language::Japanese;
        s.theme = ThemeChoice::Dark;
        s.record_hotkey = Hotkey::new(Modifiers::ALT, Key::Char('R'));
        s.pause_hotkey = Hotkey::new(Modifiers::ALT, Key::Char('P'));
        s.video_folder = root("Video = 動画").into();
        s.show_video_in_folder = false;
        s.recording = RecordingSetup {
            fps: 60,
            countdown: 10,
            system_sound: false,
            microphone: true,
            pointer: false,
            click_mark: true,
            click_sound: true,
            gif: true,
            stamp: StampPlace::Top,
        };
        s.style.color = 0xFF0A_84FF;
        s.style.width = 8;
        s.style.tools = [ButtonId::Marker, ButtonId::Ellipse, ButtonId::Step];
        s.watermark = true;
        s.watermark_text = "© Cty = Ảnh 画像 100%".into();
        s.last_area = Rect::new(-1920, 10, 5, 900);
        s.last_video_area = Rect::new(1, 2, 3, 4);
        assert_eq!(back(&s), s);
        assert_eq!(back(&s).to_text(), s.to_text());
    }

    #[test]
    fn the_file_is_written_line_for_line_as_before() {
        let [region, screen, record, pause] = if cfg!(target_os = "macos") {
            ["Shift+Win+2", "Shift+Win+1", "Ctrl+Shift+Win+2", "Ctrl+Shift+Win+1"]
        } else {
            ["PrtSc", "Shift+PrtSc", "Ctrl+PrtSc", "Ctrl+Shift+PrtSc"]
        };
        let lines = [
            &format!("RegionHotkey={region}"),
            &format!("ScreenHotkey={screen}"),
            &format!("RecordHotkey={record}"),
            &format!("PauseHotkey={pause}"),
            &format!("SaveFolder={}", defaults().save_folder.display()),
            &format!("VideoFolder={}", defaults().video_folder.display()),
            "Format=Png",
            "JpegQuality=90",
            "AskWhereToSave=True",
            "CaptureCursor=False",
            "ImageStamp=None",
            "IncludeTaskbar=True",
            "NotifyAfterSave=True",
            "CaptureSound=True",
            "Magnifier=True",
            "Language=Vietnamese",
            "Theme=System",
            "RecordFps=30",
            "RecordCountdown=3",
            "RecordSystemAudio=True",
            "RecordMicrophone=False",
            "RecordPointer=True",
            "RecordClickMark=False",
            "RecordClickSound=False",
            "RecordGif=False",
            "RecordStamp=None",
            "ShowVideoInFolder=True",
            "ShowStartWindow=True",
            "Color=FF3B30",
            "MarkerColor=FFD60A",
            "LineWidth=3",
            "Tools=Pen,Arrow,Tick",
            "LastArea=0,0,0,0",
            "LastVideoArea=0,0,0,0",
            "Watermark=False",
            "WatermarkText=",
        ];
        let expected: String = lines.iter().map(|l| format!("{l}{LINE_END}")).collect();
        assert_eq!(defaults().to_text(), expected);
    }

    #[test]
    fn values_are_read_as_leniently_as_before() {
        let s = parsed(&[
            " Theme = 2 ",
            "Language=+1",
            "ImageStamp=TopLeft, Top",
            "CaptureCursor= TRUE",
            "Magnifier=false",
            "Color=0a84ff",
            "MarkerColor=+12345",
            "Format=jpg",
        ]);
        assert_eq!((s.theme, s.language, s.image_stamp), (ThemeChoice::Dark, Language::English, StampPlace::TopRight));
        assert_eq!((s.capture_cursor, s.magnifier), (true, false));
        assert_eq!((s.style.color, s.style.marker_color, s.format), (0xFF0A_84FF, 0xFFFF_D60A, ImageFormat::Png));
        for text in [&b"\xEF\xBB\xBFLineWidth=5\r\nTheme=Light\r"[..], b"\xFF\xFEL\0i\0n\0e\0W\0i\0d\0t\0h\0=\x005\0\n\0"] {
            let mut s = defaults();
            s.read(text);
            assert_eq!(s.style.width, 5);
        }
    }

    #[test]
    fn recording_defaults_keep_the_microphone_off() {
        let s = parsed(&["RecordFps=45", "RecordMicrophone=maybe", "RecordCountdown=4", "VideoFolder=relative"]);
        assert_eq!(s.recording, RecordingSetup::default());
        assert!(!s.recording.microphone);
        assert_eq!(s.record_hotkey, defaults().record_hotkey);
        assert_eq!(s.video_folder, defaults().video_folder);
        assert!(s.show_video_in_folder);
    }

    #[test]
    fn every_shortcut_is_different_by_default() {
        let s = defaults();
        let keys = [s.region_hotkey, s.screen_hotkey, s.record_hotkey, s.pause_hotkey];
        for (i, key) in keys.iter().enumerate() {
            assert!(key.is_usable());
            assert!(!keys[..i].contains(key));
        }
    }

    #[test]
    fn damaged_settings_fall_back_to_defaults() {
        let s = parsed(&[
            "",
            "garbage",
            "=x",
            "RegionHotkey=A",
            "JpegQuality=abc",
            "SaveFolder=relative",
            "Color=zz",
            "LineWidth=999",
            "Language=Klingon",
            "Theme=7",
            "Magnifier=perhaps",
            "ImageStamp=Middle",
            "RecordStamp=9",
            "Tools=Hammer,Pixelate",
            "LastArea=1,2,3",
            "LastVideoArea=a,b,c,d",
        ]);
        assert_eq!(s.region_hotkey, defaults().region_hotkey);
        assert_eq!(s.jpeg_quality, 90);
        assert_eq!(s.save_folder, defaults().save_folder);
        assert_eq!(s.style.width, 20);
        assert_eq!(s.style.tools, DrawingStyle::default().tools);
        assert!(s.last_area.is_empty() && s.last_video_area.is_empty());
        assert_eq!((s.theme, s.magnifier), (ThemeChoice::System, true));
        assert_eq!((s.image_stamp, s.recording.stamp), (StampPlace::None, StampPlace::None));
        assert_eq!(s.language, Language::Vietnamese);
    }

    #[test]
    fn a_watermark_that_is_off_keeps_its_text() {
        let s = parsed(&["WatermarkText=ABC"]);
        assert!(s.watermark().is_empty() && s.watermark_text == "ABC");
        assert!(!parsed(&["WatermarkText=ABC", "Watermark=True"]).watermark().is_empty());
        assert!(parsed(&["Watermark=True"]).watermark().is_empty());
    }

    #[test]
    fn vietnamese_is_the_default() {
        assert_eq!(defaults().language, Language::Vietnamese);
        assert_eq!(parsed(&[]).language, Language::Vietnamese);
    }
}
