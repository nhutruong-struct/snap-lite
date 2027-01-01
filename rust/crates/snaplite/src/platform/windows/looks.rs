//! Plays a script of mouse and keys to the overlay without a window, and writes what it paints and asks for, so that two versions
//! can be compared. The tests of 1.6.1, the last one in C#, play the same script:
//!
//! `SNAPLITE_LOOKS=<folder with script.txt> cargo test -p snaplite -- --ignored looks`
//!
//! The windows of a recording keep out of every picture of the screen. The other test here writes what they look like to
//! `recorder.png` in that folder.

use std::path::PathBuf;
use std::time::Duration;
use std::{env, fs};

use snaplite_core::app::settings::ImageFormat;
use snaplite_core::bar;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Held;
use snaplite_core::overlay::controller::{Options, Overlay, Request};
use snaplite_core::overlay::{AppWindow, DrawingStyle, Monitor, painter};
use snaplite_core::pixels::{Bitmap, Surface};
use snaplite_core::recording::countdown;
use snaplite_core::recording::discard::{Answer, DiscardLayout};
use snaplite_core::recording::plan::RecordingIssues;
use snaplite_core::recording::recorder_bar::{RecorderBarLayout, RecorderButton, RecorderState};
use snaplite_core::recording::setup::RecordingSetup;
use snaplite_core::stamp::{Moment, Stamp, StampPlace};
use snaplite_core::strings::{self, Language};

use super::keys;
use super::text::install_for_tests;
use crate::export::{self, Picture};

const W: i32 = 1920;
const H: i32 = 1200;

fn pixel(x: i32, y: i32) -> u32 {
    let blue = if (x / 40 + y / 40) & 1 == 0 { 90 } else { 200 };
    let grain = ((x * 7) ^ (y * 13)) & 31;
    ((x * 255 / W) << 16 | (y * 255 / H) << 8 | (blue + grain)) as u32
}

fn open(record: bool, scale: f32) -> Overlay {
    let mut image = Bitmap::new(W, H);
    (0..H).for_each(|y| (0..W).for_each(|x| image[(y * W + x) as usize] = pixel(x, y)));
    let work = Rect::new(0, 0, W, H - 96);
    let time = Moment { year: 2026, month: 12, day: 24, hour: 9, minute: 5, second: 7 };
    let options = Options {
        windows: vec![AppWindow { handle: 5, bounds: Rect::new(200, 150, 1500, 900) }, AppWindow { handle: 6, bounds: work }],
        setup: record.then(RecordingSetup::default),
        last: Rect::new(50, 60, 700, 500),
        scrolls: true,
        magnify: true,
        stamp: (!record).then(|| Stamp::new(StampPlace::TopRight, time)),
        ..Options::default()
    };
    Overlay::new(image, DrawingStyle::default(), vec![Monitor { bounds: Rect::new(0, 0, W, H), work, scale }], options)
}

fn describe(request: Request) -> Option<String> {
    let area = |what: &str, r: Rect| Some(format!("{what} {} {} {} {}", r.l, r.t, r.r, r.b));
    match request {
        Request::FindRegions(..) | Request::FindCorners(_) | Request::Paste => None,
        Request::CopyColor(text) => Some(format!("color {text}")),
        Request::Copy(r) => area("copy", r),
        Request::Save(r) => area("save", r),
        Request::Pin(r) => area("pin", r),
        Request::Scroll(r) => area("scroll", r),
        Request::Record(r) => area("record", r),
        Request::Screen(r) => area("screen", r),
        Request::SetupChanged(s) => Some(format!("setup {} {} {}", s.fps, s.countdown, if s.gif { "True" } else { "False" })),
        Request::Close => Some("close".into()),
    }
}

#[test]
#[ignore = "writes pictures to compare with those of another version"]
fn looks() {
    let folder = PathBuf::from(env::var_os("SNAPLITE_LOOKS").expect("SNAPLITE_LOOKS names a folder"));
    install_for_tests();
    let mut log = Vec::new();
    let mut overlay = None;
    for line in fs::read_to_string(folder.join("script.txt")).unwrap().lines() {
        let parts: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| parts[i].parse::<i32>().unwrap();
        if parts[0] == "open" {
            log.push(line.to_owned());
            strings::set_language(Language::ALL[n(2) as usize]);
            overlay = Some(open(parts[1] == "record", parts[3].parse().unwrap()));
            continue;
        }
        let o = overlay.as_mut().unwrap();
        match parts[0] {
            "move" => o.mouse_move(Point::new(n(1), n(2)), false),
            "down" => o.mouse_down(Point::new(n(1), n(2))),
            "up" => o.mouse_up(Point::new(n(1), n(2)), false),
            "right" => o.right_click(),
            "wheel" => o.wheel(n(1)),
            "key" => _ = o.key_down(keys::from_windows(n(1) as u32).unwrap(), Held { command: n(2) & 2 != 0, shift: n(2) & 1 != 0 }),
            "char" => line[5..].chars().for_each(|c| o.type_text(c.encode_utf8(&mut [0; 4]))),
            _ => {
                log.push(format!("{line} {:?}", o.cursor()));
                let mut picture = Bitmap::new(W, H);
                o.paint(&mut picture.surface());
                let bytes: Vec<u8> = picture.iter().flat_map(|p| p.to_le_bytes()).collect();
                fs::write(folder.join(format!("{}.rs.raw", parts[1])), bytes).unwrap();
            }
        }
        let requests = o.take_requests();
        if requests.iter().any(|r| matches!(r, Request::CopyColor(_))) {
            o.color_copied();
        }
        log.extend(requests.into_iter().filter_map(describe));
    }
    fs::write(folder.join("rs.log"), log.join("\n") + "\n").unwrap();
}

#[test]
#[ignore = "writes a picture to look at"]
fn recorder_looks() {
    const SCALE: f32 = 2.0;
    let folder = PathBuf::from(env::var_os("SNAPLITE_LOOKS").expect("SNAPLITE_LOOKS names a folder"));
    install_for_tests();
    let mut sheet = Bitmap::new(2560, 1780);
    sheet.fill(0x0060_7080);
    let mut put = |x: i32, y: i32, size: Rect, paint: &dyn Fn(&mut Surface)| {
        let mut picture = Bitmap::new(size.width(), size.height());
        paint(&mut picture.surface());
        for line in 0..size.height() {
            let start = ((y + line) * sheet.width() + x) as usize;
            sheet[start..][..size.width() as usize].copy_from_slice(picture.row(0, line, size.width()));
        }
    };
    for (column, language) in Language::ALL.into_iter().enumerate() {
        strings::set_language(language);
        let x = 20 + 850 * column as i32;
        // One above the other: at this scale a question is wider than a column.
        let question = DiscardLayout::new("01:02", language == Language::English, SCALE);
        let at = (20 + 980 * (column as i32 % 2), 690 + 340 * (column as i32 / 2));
        put(at.0, at.1, question.panel, &|s| question.paint(s, Answer::Keep, Some(Answer::Discard)));
        let bars = [
            (RecorderState::Preparing, RecorderButton::Stop, RecordingIssues::NONE),
            (RecorderState::Recording, RecorderButton::Pause, RecordingIssues::NONE),
            (RecorderState::Paused, RecorderButton::Discard, RecordingIssues::NONE),
            (RecorderState::Recording, RecorderButton::None, RecordingIssues::NO_MICROPHONE),
            (RecorderState::Saving, RecorderButton::None, RecordingIssues::NONE),
        ];
        for (row, (state, hover, issues)) in bars.into_iter().enumerate() {
            let bar = RecorderBarLayout::new(issues.short_text(), SCALE);
            put(x, 20 + 130 * row as i32, bar.panel, &|s| bar.paint(s, state, Duration::from_secs(3725), hover));
        }
        let tip = Rect::new(0, 0, 420, 60);
        put(x, 1400, tip, &|s| {
            s.fill(tip, bar::FILL);
            painter::label(s, strings::stop_and_save(), tip, SCALE);
        });
        let size = countdown::size_of(SCALE);
        put(x, 1500, Rect::new(0, 0, size, size), &|s| countdown::paint(s, 3 - column as i64, 0.7, SCALE));
    }
    let picture = Picture::new(&sheet, sheet.bounds());
    export::save(&picture, &folder.join("recorder.png"), ImageFormat::Png, 90).unwrap();
}
