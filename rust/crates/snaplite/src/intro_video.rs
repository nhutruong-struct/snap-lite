//! Draws the pictures of the interface for the demo video. It plays a script against the overlay, the recording bar and the settings of
//! SnapLite, and saves what they draw for every frame; `tools/intro-video/scene.html` puts that on a made-up desktop, with the mouse,
//! the camera and the captions.
//!
//! `tools/intro-video/render.mjs` runs it. `SNAPLITE_INTRO` names the folder, and `SNAPLITE_INTRO_LANGUAGE` is `en` or `vi`. The folder has
//! the desktops that the scene draws, as rows of BGRA pixels: `report.raw`, and `menu.raw` with a menu open. It gets the pictures, and
//! `clips.js` with what happens in every frame.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use snaplite_core::app::hotkey::{Hotkey, Modifiers};
use snaplite_core::app::settings::Settings;
use snaplite_core::app::theme::{Palette as Colors, ThemeChoice};
use snaplite_core::app::update::Update;
use snaplite_core::bar;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::{Cursor, Held, Key};
use snaplite_core::overlay::buttons::{ButtonId, rect_of};
use snaplite_core::overlay::controller::{Options, Overlay, Request};
use snaplite_core::overlay::flyout::Flyout;
use snaplite_core::overlay::palette::Palette;
use snaplite_core::overlay::record_bar::RecordBar;
use snaplite_core::overlay::toolbar::{KINDS, Toolbar};
use snaplite_core::overlay::{AppWindow, DrawingStyle, Monitor, painter};
use snaplite_core::pixels::{Bitmap, Surface};
use snaplite_core::recording::countdown;
use snaplite_core::recording::discard::{Answer, DiscardLayout};
use snaplite_core::recording::recorder_bar::{self, RecorderBarLayout, RecorderButton, RecorderState};
use snaplite_core::recording::setup::RecordingSetup;
use snaplite_core::scroll::bar::{Progress, ScrollBar, ScrollButton};
use snaplite_core::stamp::{Moment, Stamp, StampPlace};
use snaplite_core::strings::{self, Language};
use snaplite_core::watermark::Watermark;

use crate::app_icon::app_icon;
use crate::platform::install_for_tests;
use crate::settings_layout::{Desktop, Page, id};
use crate::settings_view::View;
use crate::state::settings;

const FPS: i32 = 30;
const SCALE: f32 = 2.0;
/// One monitor at 200%, with a taskbar.
const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);
const WORK: Rect = Rect::new(0, 0, 1920, 1008);

// Where things are in scene.html.
const APP: Rect = Rect::new(120, 110, 1670, 930);
const SIDE: Rect = Rect::new(120, 166, 530, 930);
const DOCUMENT: Rect = Rect::new(530, 166, 1670, 930);
const CHART: Rect = Rect::new(562, 282, 1638, 600);
const EXPORT_MENU: Rect = Rect::new(1330, 236, 1640, 482);
/// How far the document can be scrolled there.
const SCROLLED: f32 = 860.0;

/// Of the settings, which name a file and a folder.
const PROGRAM: &str = r"D:\Tools\SnapLite.exe";

// ---- what every clip has

/// How many frames a time takes.
fn frames(seconds: f32) -> i32 {
    (seconds * FPS as f32).round() as i32
}

fn ease(v: f32) -> f32 {
    if v < 0.5 { 4.0 * v * v * v } else { 1.0 - (-2.0 * v + 2.0).powi(3) / 2.0 }
}

fn middle(r: Rect) -> Point {
    Point::new((r.l + r.r) / 2, (r.t + r.b) / 2)
}

fn save(picture: &Bitmap, file: &Path) {
    let rgba: Vec<u8> = picture.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
    let mut encoder = png::Encoder::new(fs::File::create(file).unwrap(), picture.width() as u32, picture.height() as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header().unwrap().write_image_data(&rgba).unwrap();
}

fn desktop(folder: &Path, name: &str) -> Bitmap {
    let bytes = fs::read(folder.join(name)).unwrap();
    let pixels = bytes.as_chunks().0.iter().map(|&p| u32::from_le_bytes(p) | 0xFF00_0000).collect();
    Bitmap::from_pixels(SCREEN.width(), SCREEN.height(), pixels)
}

/// What the scene adds by itself: the mouse, the captions, the keys and the camera, each with the number of its frame.
struct Track {
    folder: PathBuf,
    name: &'static str,
    frames: Vec<usize>,
    mouse: Vec<String>,
    clicks: Vec<usize>,
    keys: Vec<String>,
    says: Vec<String>,
    looks: Vec<String>,
    last: Vec<u32>,
    pictures: usize,
    at: (f32, f32),
}

impl Track {
    fn new(folder: &Path, name: &'static str, mouse: Point) -> Self {
        Self {
            folder: folder.to_owned(),
            name,
            frames: Vec::new(),
            mouse: Vec::new(),
            clicks: Vec::new(),
            keys: Vec::new(),
            says: Vec::new(),
            looks: Vec::new(),
            last: Vec::new(),
            pictures: 0,
            at: (mouse.x as f32, mouse.y as f32),
        }
    }

    fn now(&self) -> usize {
        self.frames.len()
    }

    fn point(&self) -> Point {
        Point::new(self.at.0.round() as i32, self.at.1.round() as i32)
    }

    fn file(&self, what: &str) -> PathBuf {
        self.folder.join(format!("{}-{what}.png", self.name))
    }

    /// Saves the picture unless it looks like the one before.
    fn add(&mut self, picture: &Bitmap, cursor: Cursor) {
        if self.last[..] != picture[..] {
            self.last = picture.to_vec();
            save(picture, &self.file(&format!("{:04}", self.pictures)));
            self.pictures += 1;
        }
        self.frames.push(self.pictures - 1);
        self.mouse.push(format!("[{:.1},{:.1},\"{cursor:?}\"]", self.at.0, self.at.1));
    }

    fn json(&self) -> String {
        let all = |list: &[String]| list.join(",");
        format!(
            "{{\"frames\":{:?},\"mouse\":[{}],\"clicks\":{:?},\"keys\":[{}],\"says\":[{}],\"looks\":[{}]}}",
            self.frames,
            all(&self.mouse),
            self.clicks,
            all(&self.keys),
            all(&self.says),
            all(&self.looks)
        )
    }
}

trait Clip {
    fn track(&mut self) -> &mut Track;
    fn paint(&mut self) -> (Bitmap, Cursor);
    fn moved(&mut self, _shift: bool) {}
    fn down(&mut self) {}
    fn up(&mut self, _shift: bool) {}

    fn tick(&mut self) {
        let (picture, cursor) = self.paint();
        self.track().add(&picture, cursor);
    }

    fn wait(&mut self, time: f32) {
        (0..frames(time)).for_each(|_| self.tick());
    }

    /// Changes the caption to one of the texts in scene.html.
    fn say(&mut self, id: &str) {
        let t = self.track();
        t.says.push(format!("[{},\"{id}\"]", t.now()));
    }

    /// Moves the camera towards a point of the screen.
    fn look(&mut self, zoom: f32, x: i32, y: i32) {
        let t = self.track();
        t.looks.push(format!("[{},{zoom},{x},{y}]", t.now()));
    }

    fn pressed(&mut self, key: &str) {
        let t = self.track();
        t.keys.push(format!("[{},\"{key}\"]", t.now()));
    }

    /// A hand moves in a slight arc, but not while it drags something.
    fn go(&mut self, to: Point, time: f32, shift: bool, is_dragging: bool) {
        let (from, n) = (self.track().at, frames(time).max(1));
        let (dx, dy) = (to.x as f32 - from.0, to.y as f32 - from.1);
        let bend = if is_dragging { 0.0 } else { (dx.hypot(dy) * 0.06).min(40.0) };
        for i in 1..=n {
            let t = ease(i as f32 / n as f32);
            self.track().at = (from.0 + dx * t, from.1 + dy * t - bend * (t * std::f32::consts::PI).sin());
            self.moved(shift);
            self.tick();
        }
    }

    fn move_to(&mut self, x: i32, y: i32, time: f32) {
        self.go(Point::new(x, y), time, false, false);
    }

    fn click(&mut self) {
        let t = self.track();
        let now = t.now();
        t.clicks.push(now);
        self.down();
        self.wait(0.07);
        self.up(false);
        self.tick();
    }

    fn drag(&mut self, x: i32, y: i32, time: f32, shift: bool) {
        self.down();
        self.go(Point::new(x, y), time, shift, true);
        self.up(shift);
        self.tick();
    }

    /// With the button down along some points, which a smooth line joins.
    fn draw(&mut self, points: &[(f32, f32)], time: f32) {
        let all: Vec<(f32, f32)> = std::iter::once(self.track().at).chain(points.iter().copied()).collect();
        let n = frames(time);
        self.down();
        for i in 1..=n {
            let t = ease(i as f32 / n as f32) * (all.len() - 1) as f32;
            let k = (t as usize).min(all.len() - 2);
            let u = t - k as f32;
            let smooth = |of: fn(&(f32, f32)) -> f32| {
                let [a, b, c, d] = [k.saturating_sub(1), k, k + 1, (k + 2).min(all.len() - 1)].map(|i| of(&all[i]));
                0.5 * (2.0 * b + (c - a) * u + (2.0 * a - 5.0 * b + 4.0 * c - d) * u * u + (3.0 * b - a - 3.0 * c + d) * u * u * u)
            };
            self.track().at = (smooth(|p| p.0), smooth(|p| p.1));
            self.moved(false);
            self.tick();
        }
        self.up(false);
        self.tick();
    }
}

// ---- a capture

/// The overlay over the picture of the desktop.
struct OverlayClip {
    track: Track,
    overlay: Overlay,
    /// From front to back: where they are, and the parts that light up in them.
    windows: Vec<(AppWindow, Vec<Rect>)>,
    records: bool,
    frame: Bitmap,
    blink: i32,
}

impl OverlayClip {
    fn new(folder: &Path, name: &'static str, image: &str, mouse: (i32, i32), windows: &[(Rect, &[Rect])], options: Options) -> Self {
        let mouse = Point::new(mouse.0, mouse.1);
        let windows: Vec<_> =
            (1..).zip(windows).map(|(handle, (bounds, parts))| (AppWindow { handle, bounds: *bounds }, parts.to_vec())).collect();
        let records = options.setup.is_some();
        let options = Options { windows: windows.iter().map(|w| w.0).collect(), magnify: true, scrolls: true, ..options };
        let monitor = Monitor { bounds: SCREEN, work: WORK, scale: SCALE };
        let overlay = Overlay::new(desktop(folder, image), DrawingStyle::default(), vec![monitor], options);
        let frame = Bitmap::new(SCREEN.width(), SCREEN.height());
        let mut new = Self { track: Track::new(folder, name, mouse), overlay, windows, records, frame, blink: 0 };
        new.moved(false);
        new
    }

    /// Does what the app would do for the overlay.
    fn answer(&mut self) {
        for request in self.overlay.take_requests() {
            match request {
                Request::FindRegions(window, p) => {
                    let parts = &self.windows.iter().find(|w| w.0 == window).unwrap().1;
                    let parts: Vec<Rect> = parts.iter().filter(|r| r.contains(p)).copied().collect();
                    self.overlay.regions_found(window.handle, &parts);
                }
                Request::CopyColor(_) => self.overlay.color_copied(),
                Request::Copy(area) | Request::Save(area) | Request::Pin(area) => {
                    let file = self.track.file("result");
                    self.overlay.with_stamp(area, |image| save(&image.crop(area), &file));
                }
                _ => {}
            }
        }
    }

    fn press(&mut self, key: Key, held: Held, name: &str) {
        self.pressed(name);
        assert!(self.overlay.key_down(key, held), "{name} did nothing");
        self.answer();
        self.tick();
    }

    fn key(&mut self, letter: char) {
        self.press(Key::Char(letter), Held::NONE, &letter.to_string());
    }

    fn ctrl(&mut self, letter: char) {
        self.press(Key::Char(letter), Held::COMMAND, &format!("Ctrl+{letter}"));
    }

    fn wheel(&mut self, steps: i32) {
        self.overlay.wheel(steps);
        self.answer();
        self.tick();
    }

    fn back(&mut self) {
        self.overlay.right_click();
        self.answer();
        self.tick();
    }

    fn write(&mut self, text: &str, time: f32) {
        let each = time * FPS as f32 / text.chars().count() as f32;
        let mut due = 0.0;
        for c in text.chars() {
            self.overlay.type_text(&c.to_string());
            due += each;
            while due >= 1.0 {
                self.tick();
                due -= 1.0;
            }
        }
    }

    fn toolbar(&self) -> Toolbar {
        Toolbar::new(self.overlay.selection(), SCREEN, SCALE, self.overlay.style().tools, true)
    }

    fn button(&self, id: ButtonId) -> Rect {
        if self.records {
            rect_of(&RecordBar::new(self.overlay.selection(), WORK, SCALE, false).buttons, id)
        } else {
            self.toolbar().rect_of(id)
        }
    }

    /// Goes to a button, which then says what it does.
    fn point(&mut self, id: ButtonId, time: f32) {
        let to = middle(self.button(id));
        assert!(to != Point::default(), "there is no button {id:?}");
        self.go(to, time, false, false);
    }

    fn click_button(&mut self, id: ButtonId, time: f32) {
        self.point(id, time);
        self.wait(0.1);
        self.click();
    }

    /// Opens the list of the tools that share a button, and takes one of them.
    fn choose(&mut self, tool: ButtonId, time: f32) {
        let more = KINDS.iter().find(|kind| kind.tools.contains(&tool)).unwrap().more;
        self.click_button(more, time);
        self.wait(0.35);
        let to = middle(rect_of(&Flyout::new(more, &self.toolbar(), SCREEN).buttons, tool));
        self.go(to, 0.45, false, false);
        self.wait(0.25);
        self.click();
    }

    /// `color` is its place in the palette, which has to be open.
    fn pick(&mut self, color: usize, time: f32) {
        let bar = self.toolbar();
        let palette = Palette::new(bar.rect_of(ButtonId::Color), bar.panel, SCREEN, SCALE);
        self.go(middle(palette.color_cells[color]), time, false, false);
        self.wait(0.1);
        self.click();
    }
}

impl Clip for OverlayClip {
    fn track(&mut self) -> &mut Track {
        &mut self.track
    }

    fn paint(&mut self) -> (Bitmap, Cursor) {
        if self.overlay.is_typing() {
            self.blink += 1;
            if self.blink % 16 == 0 {
                self.overlay.blink_caret();
            }
        }
        self.overlay.paint(&mut self.frame.surface());
        (self.frame.crop(SCREEN), self.overlay.cursor())
    }

    fn moved(&mut self, shift: bool) {
        self.overlay.mouse_move(self.track.point(), shift);
        self.answer();
    }

    fn down(&mut self) {
        self.overlay.mouse_down(self.track.point());
        self.answer();
    }

    fn up(&mut self, shift: bool) {
        self.overlay.mouse_up(self.track.point(), shift);
        self.answer();
    }
}

// ---- a recording

/// Only the bar, its tooltips, its countdown and its question: the desktop goes on below, and is up to the scene.
struct RecorderClip {
    track: Track,
    bar: RecorderBarLayout,
    place: Point,
    places: Vec<String>,
    /// Where the bar is held while it is dragged, from its corner.
    held: Option<Point>,
    area: Rect,
    elapsed: Vec<String>,
    countdown: usize,
    state: RecorderState,
    time: f32,
    /// What is over the desktop besides the bar in each frame, a tooltip or the question: a picture and its place, or null.
    over: Vec<String>,
    saved: HashMap<String, String>,
    question: Option<(DiscardLayout, Rect)>,
}

impl RecorderClip {
    /// `time` is what the clock shows at first; none to begin with the countdown.
    fn new(folder: &Path, name: &'static str, mouse: (i32, i32), area: Rect, time: Option<f32>) -> Self {
        let bar = RecorderBarLayout::new(None, SCALE);
        Self {
            track: Track::new(folder, name, Point::new(mouse.0, mouse.1)),
            place: recorder_bar::place(bar.panel, area, WORK, SCALE),
            bar,
            places: Vec::new(),
            held: None,
            area,
            elapsed: Vec::new(),
            countdown: 0,
            state: if time.is_some() { RecorderState::Recording } else { RecorderState::Preparing },
            time: time.unwrap_or_default(),
            over: Vec::new(),
            saved: HashMap::new(),
            question: None,
        }
    }

    fn hover(&self) -> RecorderButton {
        let p = self.track.point();
        self.bar.button_at(Point::new(p.x - self.place.x, p.y - self.place.y), self.state)
    }

    fn answer(&self) -> Option<Answer> {
        let (p, (question, at)) = (self.track.point(), self.question.as_ref()?);
        question.button_at(Point::new(p.x - at.l, p.y - at.t))
    }

    /// Saves what it looks like the first time it is there.
    fn picture(&mut self, name: &str, at: Rect, paint: impl FnOnce(&mut Surface)) -> String {
        if let Some(known) = self.saved.get(name) {
            return known.clone();
        }
        let mut picture = Bitmap::new(at.width(), at.height());
        let mut s = picture.surface();
        s.fill(Rect::new(0, 0, at.width(), at.height()), bar::FILL);
        paint(&mut s);
        let file = name.to_lowercase();
        save(&picture, &self.track.file(&file));
        let new = format!("[\"{}-{file}\",{},{}]", self.track.name, at.l, at.t);
        self.saved.insert(name.to_owned(), new.clone());
        new
    }

    /// The mouse goes away from the button that cancels meanwhile.
    fn count_down(&mut self, from: i32, x: i32, y: i32) {
        self.countdown = save_countdown(&self.track.folder, self.track.name, from);
        self.move_to(x, y, 1.0);
        (FPS as usize..self.countdown).for_each(|_| self.tick());
        self.state = RecorderState::Recording;
    }

    fn click_at(&mut self, r: Rect, time: f32) {
        self.go(middle(r), time, false, false);
        self.wait(0.25); // to see the tooltip
        self.click();
    }

    fn click_button(&mut self, button: RecorderButton, time: f32) {
        self.click_at(self.bar.rect_of(button).offset(self.place.x, self.place.y), time);
        self.wait(0.1);
    }

    fn reply(&mut self, answer: Answer, time: f32) {
        let (question, at) = self.question.as_ref().unwrap();
        // The layout keeps its buttons for itself.
        let places = (0..at.width()).step_by(4).flat_map(|x| (0..at.height()).step_by(4).map(move |y| Point::new(x, y)));
        let of_button: Vec<Point> = places.filter(|&p| question.button_at(p) == Some(answer)).collect();
        let button = of_button.iter().map(|&p| Rect::at(p)).reduce(|a, b| a.union(b)).unwrap().offset(at.l, at.t);
        self.click_at(button, time);
    }

    /// Drags the bar by its handle.
    fn move_bar(&mut self, dx: i32, dy: i32, time: f32) {
        self.go(middle(self.bar.grip.offset(self.place.x, self.place.y)), 0.6, false, false);
        self.wait(0.5); // to see the tooltip
        let p = self.track.point();
        self.drag(p.x + dx, p.y + dy, time, false);
    }

    fn json(&self) -> String {
        let count = countdown::place(self.area, SCREEN, SCALE);
        format!(
            "{{\"clip\":{},\"at\":[{}],\"countdownAt\":[{},{}],\"countdown\":{},\"elapsed\":[{}],\"over\":[{}]}}",
            self.track.json(),
            self.places.join(","),
            count.l,
            count.t,
            self.countdown,
            self.elapsed.join(","),
            self.over.join(",")
        )
    }
}

impl Clip for RecorderClip {
    fn track(&mut self) -> &mut Track {
        &mut self.track
    }

    fn paint(&mut self) -> (Bitmap, Cursor) {
        if self.state == RecorderState::Recording {
            self.time += 1.0 / FPS as f32;
        }
        self.elapsed.push(format!("{:.3}", self.time));
        self.places.push(format!("[{},{}]", self.place.x, self.place.y));
        let (hover, answer) = (self.hover(), self.answer());
        let mut picture = Bitmap::new(self.bar.panel.width(), self.bar.panel.height());
        let mut s = picture.surface();
        s.fill(self.bar.panel, bar::FILL);
        self.bar.paint(&mut s, self.state, Duration::from_secs_f32(self.time), hover);

        let over = if let Some((question, at)) = self.question.take() {
            let over = self.picture(&format!("ask-{answer:?}"), at, |s| question.paint(s, Answer::Keep, answer));
            self.question = Some((question, at));
            over
        } else if hover != RecorderButton::None && self.held.is_none() {
            let key = |held| Hotkey::new(held, Key::PrintScreen);
            let tip = recorder_bar::tip_of(hover, self.state, key(Modifiers::CTRL), key(Modifiers::CTRL | Modifiers::SHIFT)).into_owned();
            let on_screen = |r: Rect| r.offset(self.place.x, self.place.y);
            let at = painter::tip_rect(&tip, on_screen(self.bar.rect_of(hover)), on_screen(self.bar.panel), SCREEN, SCALE);
            let all = Rect::new(0, 0, at.width(), at.height());
            let name = format!("tip-{hover:?}-{:?}-{}", self.state, at.l);
            self.picture(&name, at, |s| painter::label(s, &tip, all, SCALE))
        } else {
            "null".into()
        };
        self.over.push(over);

        let cursor = if answer.is_some() {
            Cursor::Hand
        } else if self.held.is_some() || hover == RecorderButton::Move {
            Cursor::Move
        } else if hover != RecorderButton::None {
            Cursor::Hand
        } else {
            Cursor::Arrow
        };
        (picture, cursor)
    }

    fn moved(&mut self, _: bool) {
        if let Some(held) = self.held {
            let p = self.track.point();
            self.place = Point::new(p.x - held.x, p.y - held.y);
        }
    }

    fn down(&mut self) {
        if self.hover() == RecorderButton::Move {
            let p = self.track.point();
            self.held = Some(Point::new(p.x - self.place.x, p.y - self.place.y));
        }
    }

    fn up(&mut self, _: bool) {
        self.held = None;
        if let Some(answer) = self.answer() {
            self.question = None;
            self.state = if answer == Answer::Discard { RecorderState::Saving } else { RecorderState::Recording };
            return;
        }
        match self.hover() {
            RecorderButton::Pause if self.state == RecorderState::Paused => self.state = RecorderState::Recording,
            RecorderButton::Pause => self.state = RecorderState::Paused,
            RecorderButton::Stop => self.state = RecorderState::Saving,
            RecorderButton::Discard => {
                let length = recorder_bar::elapsed_text(Duration::from_secs_f32(self.time));
                let question = DiscardLayout::new(&length, false, SCALE);
                let at = Rect::in_middle(self.area, WORK, question.panel.width(), question.panel.height());
                self.question = Some((question, at));
                self.state = RecorderState::Asking;
            }
            _ => {}
        }
    }
}

/// Pictures of the number in its ring, one for each frame. Returns how many.
fn save_countdown(folder: &Path, name: &str, from: i32) -> usize {
    let (size, n) = (countdown::size_of(SCALE), from * FPS);
    let mut face = Bitmap::new(size, size);
    for i in 0..n {
        let left = from as f32 - i as f32 / FPS as f32;
        countdown::paint(&mut face.surface(), left.ceil() as i64, left / from as f32, SCALE);
        save(&face, &folder.join(format!("{name}-count-{i:04}.png")));
    }
    n as usize
}

/// Pictures of the date and time in the corner of a recorded area, one for each second. Returns where they are.
fn save_clock(folder: &Path, area: Rect, from: Moment, seconds: u8) -> String {
    let mut image = desktop(folder, "report.raw");
    let mut stamp = Stamp::new(StampPlace::TopRight, from);
    for i in 0..seconds {
        stamp.time.second = from.second + i;
        stamp.fit(area, SCALE);
        let at = stamp.rect();
        stamp.while_on(&mut image, |image| save(&image.crop(at), &folder.join(format!("clock-{i:04}.png"))));
    }
    format!("[{},{}]", stamp.rect().l, stamp.rect().t)
}

// ---- a long picture

/// Only the bar: the document scrolls below it, which is up to the scene.
struct ScrollClip {
    track: Track,
    bar: ScrollBar,
    place: Point,
    progress: Progress,
    scrolled: f32,
    by_frame: Vec<String>,
}

impl ScrollClip {
    fn new(folder: &Path, name: &'static str, mouse: (i32, i32)) -> Self {
        let bar = ScrollBar::new(SCALE);
        Self {
            track: Track::new(folder, name, Point::new(mouse.0, mouse.1)),
            place: recorder_bar::place(bar.panel, DOCUMENT, WORK, SCALE),
            bar,
            progress: Progress::Waiting,
            scrolled: 0.0,
            by_frame: Vec::new(),
        }
    }

    fn hover(&self) -> Option<ScrollButton> {
        let p = self.track.point();
        self.bar.button_at(Point::new(p.x - self.place.x, p.y - self.place.y))
    }

    /// Turns the wheel for some time.
    fn scroll_to(&mut self, to: f32, time: f32) {
        let (from, n) = (self.scrolled, frames(time));
        for i in 1..=n {
            // One notch after the other, each of them soft.
            let t = i as f32 / n as f32 * 6.0;
            let v = (t.floor() + ease(t.fract())) / 6.0;
            self.scrolled = from + (to - from) * v;
            self.progress = Progress::Growing(DOCUMENT.height() + self.scrolled.round() as i32);
            self.tick();
        }
    }

    fn json(&self) -> String {
        format!("{{\"clip\":{},\"at\":[{},{}],\"scrolled\":[{}]}}", self.track.json(), self.place.x, self.place.y, self.by_frame.join(","))
    }
}

impl Clip for ScrollClip {
    fn track(&mut self) -> &mut Track {
        &mut self.track
    }

    fn paint(&mut self) -> (Bitmap, Cursor) {
        self.by_frame.push(format!("{:.1}", self.scrolled));
        let hover = self.hover();
        let mut picture = Bitmap::new(self.bar.panel.width(), self.bar.panel.height());
        let mut s = picture.surface();
        s.fill(self.bar.panel, bar::FILL);
        self.bar.paint(&mut s, self.progress, hover);
        (picture, if hover.is_some() { Cursor::Hand } else { Cursor::Arrow })
    }
}

// ---- the windows

fn save_view(view: &View, colors: &Colors, file: &Path) {
    let (width, height) = view.size();
    let mut picture = Bitmap::new(width, height);
    view.paint(&mut picture.surface(), colors, app_icon);
    save(&picture, file);
}

/// The settings as somebody has them who has just begun.
fn use_settings(language: Language, theme: ThemeChoice) {
    strings::set_language(language);
    let mut new = Settings::new(r"D:\Pictures".into(), r"D:\Videos".into());
    (new.language, new.theme) = (language, theme);
    (new.save_folder, new.video_folder) = (r"D:\Pictures\SnapLite".into(), r"D:\Videos\SnapLite".into());
    let key = |held| Hotkey::new(held, Key::PrintScreen);
    (new.region_hotkey, new.screen_hotkey) = (key(Modifiers::NONE), key(Modifiers::SHIFT));
    (new.record_hotkey, new.pause_hotkey) = (key(Modifiers::CTRL), key(Modifiers::CTRL | Modifiers::SHIFT));
    settings(|s| *s = new);
}

fn code(language: Language) -> &'static str {
    match language {
        Language::English => "en",
        Language::Japanese => "ja",
        Language::Vietnamese => "vi",
    }
}

fn desktop_of_windows(update: Update) -> Desktop {
    Desktop { shortcut: Some(false), update, ..Desktop::usual(String::new()) }
}

/// The pages of the settings and the window that opens first. Returns where the button for the chosen language is in that window, and the
/// one for updates on the page about SnapLite.
fn save_windows(folder: &Path, chosen: Language) -> (String, String) {
    let place = |view: &View, id| {
        let p = view.middle_of(id);
        format!("[{},{}]", p.x, p.y)
    };
    let mut update = String::new();
    for language in Language::ALL {
        for (theme, colors, name) in [(ThemeChoice::Light, &Colors::LIGHT, "light"), (ThemeChoice::Dark, &Colors::DARK, "dark")] {
            use_settings(language, theme);
            for page in [Page::Pictures, Page::Recording, Page::Shortcuts, Page::General] {
                let view = View::settings(page, SCALE, true, desktop_of_windows(Update::Unknown));
                let page = format!("{page:?}").to_lowercase();
                save_view(&view, colors, &folder.join(format!("settings-{}-{name}-{page}.png", code(language))));
            }
        }
        use_settings(language, ThemeChoice::Light);
        for (state, name) in [(Update::Unknown, "about"), (Update::Newest, "newest")] {
            let view = View::settings(Page::About, SCALE, true, desktop_of_windows(state));
            save_view(&view, &Colors::LIGHT, &folder.join(format!("settings-{}-light-{name}.png", code(language))));
            update = place(&view, id::UPDATE);
        }
    }
    // It opens in Vietnamese, whoever opens it.
    let mut button = String::new();
    for language in [Language::Vietnamese, chosen] {
        use_settings(language, ThemeChoice::Light);
        let view = View::start(SCALE, false, desktop_of_windows(Update::Unknown), Path::new(PROGRAM));
        save_view(&view, &Colors::LIGHT, &folder.join(format!("start-{}.png", code(language))));
        let at = Language::ALL.iter().position(|&l| l == chosen).unwrap();
        button = place(&view, id::LANGUAGE + at as i32);
    }
    (button, update)
}

// ---- the script

#[test]
#[ignore = "draws the pictures for the demo video"]
fn intro_video() {
    let folder = PathBuf::from(std::env::var_os("SNAPLITE_INTRO").expect("SNAPLITE_INTRO names a folder"));
    let folder = folder.as_path();
    let vietnamese = std::env::var("SNAPLITE_INTRO_LANGUAGE").as_deref() == Ok("vi");
    let language = if vietnamese { Language::Vietnamese } else { Language::English };
    install_for_tests();
    strings::set_language(language);
    let parts: &[Rect] = &[SIDE, DOCUMENT, CHART];
    let window: &[(Rect, &[Rect])] = &[(APP, parts)];
    let moment = Moment { year: 2026, month: 12, day: 23, hour: 9, minute: 41, second: 7 };
    let mut clips: Vec<(&str, String)> = Vec::new();

    // choosing, then every drawing tool
    let mut c = OverlayClip::new(folder, "capture", "report.raw", (1180, 1000), window, Options::default());
    c.wait(0.5);
    c.say("point");
    c.move_to(400, 640, 0.9);
    c.wait(0.7);
    c.move_to(1010, 470, 0.8);
    c.wait(0.7);
    c.say("wheel");
    c.wait(0.3);
    for (steps, time) in [(1, 0.6), (1, 0.6), (-1, 0.35), (-1, 0.6)] {
        c.wheel(steps);
        c.wait(time);
    }
    c.say("whole");
    c.wait(0.4);
    for (key, time) in [('A', 0.8), ('F', 0.8), ('W', 0.9)] {
        c.key(key);
        c.wait(time);
        c.back();
        c.wait(0.15);
    }
    c.say("color");
    c.look(1.32, 1392, 420);
    c.move_to(1392, 470, 0.9);
    c.wait(0.7);
    c.key('C');
    c.wait(1.0);
    c.say("drag");
    c.look(1.0, 960, 540);
    c.move_to(530, 166, 0.9);
    c.wait(0.35);
    c.drag(1480, 850, 1.3, false);
    c.wait(0.3);
    c.drag(1669, 929, 0.7, false); // by its corner, to the edge of the window
    c.wait(0.4);

    c.say("mark");
    c.look(1.12, 1000, 640);
    c.choose(ButtonId::Box, 0.8);
    c.move_to(1322, 350, 0.5);
    c.drag(1456, 592, 0.6, false);
    c.say("arrow");
    c.wait(0.3);
    c.key('A');
    c.move_to(if vietnamese { 1140 } else { 1110 }, 336, 0.45);
    c.drag(1306, 384, 0.5, false);
    c.key('T');
    c.move_to(if vietnamese { 864 } else { 858 }, 326, 0.5);
    c.click();
    c.write(if vietnamese { "Cao nhất tuần" } else { "Best day yet" }, 0.9);
    c.wait(0.4);

    c.say("style");
    c.click_button(ButtonId::Color, 0.7); // the text is still being written
    c.wait(0.25);
    c.pick(5, 0.45);
    c.wait(0.3);
    c.overlay.key_down(Key::Escape, Held::NONE); // the text is done
    c.key('E');
    c.wheel(1);
    c.wait(0.12);
    c.wheel(1);
    c.wait(0.25);
    c.move_to(546, 184, 0.6);
    c.drag(652, 254, 0.5, false);
    c.say("more");
    c.wait(0.3);
    c.key('L');
    c.move_to(676, 250, 0.3);
    c.drag(if vietnamese { 1030 } else { 960 }, 252, 0.45, true);
    c.key('P');
    c.move_to(1500, 692, 0.55);
    c.draw(&[(1516.0, 712.0), (1550.0, 668.0)], 0.4);
    c.say("marker");
    c.key('H');
    c.move_to(584, 748, 0.6);
    c.drag(800, 748, 0.5, true);
    c.say("signs");
    c.choose(ButtonId::Tick, 0.7);
    c.move_to(1391, 330, 0.55);
    c.click();
    c.wait(0.3);
    c.key('X');
    c.move_to(811, 420, 0.6);
    c.click();
    c.wait(0.5);
    c.say("steps");
    c.key('N');
    for (x, time) in [(1391, 0.5), (1536, 0.4), (1246, 0.5)] {
        c.move_to(x, 500, time);
        c.click();
        c.wait(0.14);
    }
    c.say("blur");
    c.key('B');
    c.move_to(892, 668, 0.6);
    c.drag(1236, 886, 0.8, false);
    c.wait(0.45);
    c.say("undo");
    c.wait(0.3);
    for (key, time) in [('Z', 0.35), ('Z', 0.35), ('Y', 0.3), ('Y', 0.5)] {
        c.ctrl(key);
        c.wait(time);
    }
    c.look(1.0, 960, 540);
    c.say("copy");
    c.wait(1.1);
    c.ctrl('C');
    clips.push(("capture", c.track.json()));

    // the same area again, with what a picture can have on it
    let options = Options {
        last: DOCUMENT,
        stamp: Some(Stamp::new(StampPlace::BottomRight, moment)),
        watermark: Watermark::new(if vietnamese { "Cửa hàng Hoa Sen" } else { "Moss & Co." }),
        ..Options::default()
    };
    let mut c = OverlayClip::new(folder, "again", "report.raw", (1200, 640), window, options);
    c.wait(0.5);
    c.key('R');
    c.wait(0.9);
    c.say("watermark");
    c.wait(2.3);
    c.say("stamp");
    c.look(1.5, 1420, 760);
    c.wait(2.0);
    c.look(1.0, 960, 540);
    c.say("save");
    c.wait(1.7);
    c.ctrl('S');
    clips.push(("again", c.track.json()));

    // a long picture
    let mut c = OverlayClip::new(folder, "long", "report.raw", (1500, 640), window, Options::default());
    c.move_to(1000, 236, 0.6);
    c.wait(0.3);
    c.click();
    c.wait(0.3);
    c.click_button(ButtonId::Scroll, 0.7);
    clips.push(("long", c.track.json()));
    let from = c.track.point();
    let mut c = ScrollClip::new(folder, "scroll", (from.x, from.y));
    c.say("scrolling");
    c.move_to(1120, 620, 0.7);
    c.scroll_to(SCROLLED, 3.2);
    c.wait(0.4);
    let button = c.bar.rect_of(ScrollButton::Save).offset(c.place.x, c.place.y);
    c.go(middle(button), 0.7, false, false);
    c.wait(0.2);
    c.click();
    clips.push(("scroll", c.json()));

    // pinning
    let mut c = OverlayClip::new(folder, "pin", "report.raw", (1500, 640), window, Options::default());
    c.move_to(1100, 440, 0.6);
    c.wait(0.25);
    c.click();
    c.wait(0.5);
    c.ctrl('P');
    clips.push(("pin", c.track.json()));

    // a menu, captured after a wait
    save_countdown(folder, "later", 5);
    let mut c = OverlayClip::new(folder, "later", "menu.raw", (1470, 330), &[(EXPORT_MENU, &[]), (APP, parts)], Options::default());
    c.wait(0.6);
    c.click();
    c.wait(1.0);
    clips.push(("later", c.track.json()));

    // choosing what goes into a recording
    let options = Options { setup: Some(RecordingSetup::default()), ..Options::default() };
    let mut c = OverlayClip::new(folder, "setup", "report.raw", (1500, 640), window, options);
    c.move_to(1100, 470, 0.7);
    c.wait(0.3);
    c.click();
    c.say("tips");
    c.look(1.32, 1100, 640);
    c.wait(0.4);
    c.point(ButtonId::Microphone, 0.7);
    c.wait(1.0);
    c.click();
    c.wait(0.9);
    c.say("choices");
    c.move_to(1100, 470, 0.5);
    c.key('C');
    c.wait(1.2);
    c.key('H');
    c.wait(1.0);
    c.say("format");
    c.wait(0.4);
    for (key, time) in [('R', 1.2), ('G', 0.9), ('G', 0.4)] {
        c.key(key);
        c.wait(time);
    }
    c.look(1.0, 960, 540);
    c.click_button(ButtonId::Record, 0.7);
    let from = c.track.point();
    clips.push(("setup", c.track.json()));

    // recording
    let mut c = RecorderClip::new(folder, "record", (from.x, from.y), CHART, None);
    c.say("count");
    c.count_down(3, 1246, 480);
    c.say("rings");
    c.wait(0.5);
    c.click();
    c.wait(0.6);
    c.move_to(956, 500, 0.6);
    c.click();
    c.wait(0.6);
    c.move_to(1391, 450, 0.6);
    c.click();
    c.wait(0.5);
    c.say("move");
    c.move_bar(-330, 210, 0.9);
    c.wait(0.5);
    c.say("pause");
    c.click_button(RecorderButton::Pause, 0.7);
    c.wait(1.1);
    c.click();
    c.wait(0.9);
    c.say("ready");
    c.click_button(RecorderButton::Stop, 0.5);
    c.wait(0.35);
    clips.push(("record", c.json()));

    // a recording that is not kept
    let mut c = RecorderClip::new(folder, "discard", (1330, 470), CHART, Some(7.2));
    c.wait(0.6);
    c.click_button(RecorderButton::Discard, 0.7);
    c.wait(1.1);
    c.reply(Answer::Discard, 0.6);
    c.wait(0.15);
    clips.push(("discard", c.json()));

    // the clock in the finished video
    clips.push(("clock", save_clock(folder, CHART, Moment { second: 26, ..moment }, 5)));

    let (start, update) = save_windows(folder, language);
    clips.push(("start", start));
    clips.push(("update", update));
    let clips: Vec<String> = clips.iter().map(|(name, clip)| format!("{name:?}:{clip}")).collect();
    fs::write(folder.join("clips.js"), format!("const CLIPS = {{{}}};\n", clips.join(",\n"))).unwrap();
}
