//! Plays a script of mouse and keys to the overlay without a window, and writes what it paints and asks for. The same is done with
//! the C# version, so that the two can be compared:
//!
//! `SNAPLITE_LOOKS=<folder with script.txt> cargo test -p snaplite -- --ignored looks`

use std::path::PathBuf;
use std::{env, fs};

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Held;
use snaplite_core::overlay::controller::{Options, Overlay, Request};
use snaplite_core::overlay::{AppWindow, DrawingStyle, Monitor};
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::setup::RecordingSetup;
use snaplite_core::stamp::{Moment, Stamp, StampPlace};
use snaplite_core::strings::{self, Language};
use snaplite_core::text;

use super::keys;
use super::text::GdiText;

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
        magnify: true,
        stamp: (!record).then(|| Stamp::new(StampPlace::TopRight, time)),
    };
    Overlay::new(image, DrawingStyle::default(), vec![Monitor { bounds: Rect::new(0, 0, W, H), work, scale }], options)
}

fn describe(request: Request) -> Option<String> {
    let area = |what: &str, r: Rect| Some(format!("{what} {} {} {} {}", r.l, r.t, r.r, r.b));
    match request {
        Request::FindRegions(..) | Request::Paste => None,
        Request::CopyColor(text) => Some(format!("color {text}")),
        Request::Copy(r) => area("copy", r),
        Request::Save(r) => area("save", r),
        Request::Pin(r) => area("pin", r),
        Request::Record(r) => area("record", r),
        Request::SetupChanged(s) => Some(format!("setup {} {} {}", s.fps, s.countdown, if s.gif { "True" } else { "False" })),
        Request::Close => Some("close".into()),
    }
}

#[test]
#[ignore = "writes pictures to compare with those of the C# version"]
fn looks() {
    let folder = PathBuf::from(env::var_os("SNAPLITE_LOOKS").expect("SNAPLITE_LOOKS names a folder"));
    text::install(Box::new(GdiText::new()));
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
