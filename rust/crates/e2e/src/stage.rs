//! One SnapLite with settings of its own, the scene, and hands: what scenarios are made of. Every step waits for what it brings about,
//! and says what did not happen.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use snaplite_core::app::hotkey::{Hotkey, Modifiers};
use snaplite_core::app::settings::Settings;
use snaplite_core::app::settings_layout::{Desktop, Layout};
use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::input::Key;
use snaplite_core::overlay::buttons::{self, Button as BarButton, ButtonId};
use snaplite_core::overlay::flyout::Flyout;
use snaplite_core::overlay::record_bar::RecordBar;
use snaplite_core::overlay::start_bar::StartBar;
use snaplite_core::overlay::toolbar::{self, Toolbar};
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::recorder_bar::{RecorderBarLayout, RecorderButton};
use snaplite_core::scroll::bar::{ScrollBar, ScrollButton};
use snaplite_core::stamp::StampPlace;
use snaplite_core::strings::{self, Language};

use crate::feature::Feature;
use crate::letters;
use crate::picture;
use crate::platform::{self, Button, Display};
use crate::scenarios::Scenario;
use crate::scene::{Kind, Scene};

pub type Done = Result<(), String>;

const SCENE: (i32, i32) = (1200, 840);
/// What nothing takes longer than, except what says so.
const PATIENCE: Duration = Duration::from_secs(6);
/// For something that is only painted anew, about which nobody tells.
const SOON: Duration = Duration::from_millis(250);

pub const NONE: Modifiers = Modifiers::NONE;
/// The key for commands on this system.
pub const COMMAND: Modifiers = if cfg!(target_os = "macos") { Modifiers::WIN } else { Modifiers::CTRL };

/// A person needs the computer, so nothing more may be tried.
pub const INTERRUPTED: &str = "somebody else moved the mouse";

pub fn pause(time: Duration) {
    thread::sleep(time);
}

pub fn seconds(s: f32) -> Duration {
    Duration::from_secs_f32(s)
}

/// Asks again and again until there is something.
pub fn wait_for<T>(what: &str, time: Duration, mut look: impl FnMut() -> Option<T>) -> Result<T, String> {
    let start = Instant::now();
    loop {
        if let Some(found) = look() {
            return Ok(found);
        }
        if start.elapsed() > time {
            return Err(format!("{what}: not within {:.0} s", time.as_secs_f32()));
        }
        pause(Duration::from_millis(25));
    }
}

pub fn expect(is_so: bool, otherwise: impl Into<String>) -> Done {
    if is_so { Ok(()) } else { Err(otherwise.into()) }
}

pub fn middle(r: Rect) -> Point {
    Point::new((r.l + r.r) / 2, (r.t + r.b) / 2)
}

pub struct Stage {
    app: PathBuf,
    pub folder: PathBuf,
    process: Option<u32>,
    pub settings: Settings,
    pub display: Display,
    scene: Option<Scene>,
    /// Where this put the mouse last.
    mouse: Option<Point>,
    /// What the buttons of the toolbar show that several tools share.
    tools: [ButtonId; 3],
}

pub fn play(scenario: &Scenario, app: &Path, folder: &Path) -> Done {
    if folder.exists() {
        fs::remove_dir_all(folder).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    strings::set_language(Language::English);
    let display = *platform::displays().first().ok_or("there is no display")?;
    let mut settings = Settings::new(folder.join("SnapLite-e2e-pictures"), folder.join("SnapLite-e2e-videos"));
    settings.save_folder = folder.join("SnapLite-e2e-pictures");
    settings.video_folder = folder.join("SnapLite-e2e-videos");
    settings.language = Language::English;
    // Not the usual ones: many people have another app for pictures of the screen, which would open as well and get the mouse.
    let own = |n| Hotkey::new(Modifiers { ctrl: true, shift: true, alt: true, win: false }, Key::Char(n));
    (settings.region_hotkey, settings.screen_hotkey) = (own('6'), own('7'));
    (settings.record_hotkey, settings.pause_hotkey) = (own('8'), own('9'));
    // Nothing but what a scenario asks for: no questions, no messages, no other windows.
    (settings.ask_where_to_save, settings.notify_after_save, settings.capture_sound) = (false, false, false);
    (settings.show_start_window, settings.show_video_in_folder) = (false, false);
    let r = &mut settings.recording;
    (r.countdown, r.system_sound, r.microphone, r.pointer) = (0, false, false, false);
    let tools = settings.style.tools;
    let mut stage = Stage { app: app.into(), folder: folder.into(), process: None, settings, display, scene: None, mouse: None, tools };

    let mut result = (scenario.play)(&mut stage);
    if result.is_err() {
        stage.keep_evidence();
    }
    // Also after a failure: no button may stay down, and nothing may stay open.
    platform::press_mouse(Button::Left, false, 1);
    let ended = stage.quit();
    if result.is_ok() {
        result = ended;
    }
    let errors = platform::settings_file(folder).with_file_name("error.log");
    match (result, fs::read_to_string(errors)) {
        (Ok(()), Ok(log)) => Err(format!("SnapLite wrote an error: {}", log.trim())),
        (result, _) => result,
    }
}

/// SnapLite offers nothing about clicks where the system does not tell of them.
pub fn clicks_unknown() -> bool {
    platform::missing(Feature::Clicks).is_some()
}

/// Nor about the pointer in pictures where the system leaves it out.
pub fn pointer_unknown() -> bool {
    platform::missing(Feature::PointerInPictures).is_some()
}

impl Stage {
    // ---- the app

    /// With the settings as they are now. Waits until a shortcut opens the overlay, and closes that again.
    pub fn start(&mut self) -> Done {
        self.launch()?;
        // Nothing tells when the shortcuts work.
        for _ in 0..10 {
            self.check_mouse()?;
            self.shortcut(self.settings.region_hotkey);
            if self.wait_for_overlay(seconds(1.5)).is_ok() {
                return self.leave_overlay();
            }
        }
        Err("the shortcut does not open the overlay".into())
    }

    /// The same without waiting for the shortcuts.
    pub fn launch(&mut self) -> Done {
        self.quit()?;
        let file = platform::settings_file(&self.folder);
        let write = |file: &Path| fs::create_dir_all(file.parent()?).and_then(|()| fs::write(file, self.settings.to_text())).ok();
        write(&file).ok_or("the settings cannot be written")?;
        self.process = Some(platform::start(&self.app, &self.folder, &self.folder.join("trace.txt"))?);
        Ok(())
    }

    pub fn start_again(&self) {
        platform::start_again(&self.app);
    }

    pub fn process(&self) -> u32 {
        self.process.unwrap_or_default()
    }

    pub fn is_running(&self) -> bool {
        self.process.is_some_and(platform::is_running)
    }

    /// As the system closes an app.
    pub fn quit(&mut self) -> Done {
        let Some(process) = self.process.take() else { return Ok(()) };
        platform::ask_to_close(process);
        let gone = wait_for("SnapLite does not close", seconds(15.0), || (!platform::is_running(process)).then_some(()));
        if gone.is_err() {
            platform::kill(process);
        }
        gone
    }

    /// What the app wrote into its settings file. Changes of the overlay are there once the app has closed.
    pub fn saved_settings(&self) -> Settings {
        let mut read = self.settings.clone();
        if let Ok(file) = fs::read(platform::settings_file(&self.folder)) {
            read.read(&file);
        }
        read
    }

    fn keep_evidence(&self) {
        let around = Rect::new(0, 0, self.scene_area().r + 400, self.scene_area().b + 200).intersect(self.display.bounds);
        let _ = platform::photograph(around, &self.folder.join("failed.png"));
    }

    // ---- the scene

    pub fn scene_area(&self) -> Rect {
        let work = self.display.work;
        Rect::from_size(work.l + scaled(110.0, self.display.scale), work.t + scaled(80.0, self.display.scale), SCENE.0, SCENE.1)
    }

    pub fn show_scene(&mut self) -> Done {
        self.show_scene_at(self.scene_area())
    }

    pub fn show_scene_at(&mut self, area: Rect) -> Done {
        self.show_scene_with(area, Kind::Plain)
    }

    /// In a window with round corners.
    pub fn show_round_scene(&mut self) -> Done {
        self.show_scene_with(self.scene_area(), Kind::Round)
    }

    /// One that goes down and up again by itself all the time, as if somebody scrolled.
    pub fn show_scrolling_scene(&mut self) -> Done {
        self.show_scene_with(self.scene_area(), Kind::Scrolling)
    }

    fn show_scene_with(&mut self, area: Rect, kind: Kind) -> Done {
        // Above it, but not in the corner of the display: a desktop has icons there, and the name of one would lie over the scene.
        // For a scene on the whole display, in its far corner, which is not filmed.
        let beside = Point::new(area.l + 200, area.t - 30);
        let is_on_screen = |d: &Display| (d.bounds.l..d.bounds.r).contains(&beside.x) && (d.bounds.t..d.bounds.b).contains(&beside.y);
        let is_beside = platform::displays().iter().any(is_on_screen);
        self.move_mouse(if is_beside { beside } else { Point::new(area.r - 2, area.b - 2) })?;
        self.scene = Some(Scene::show(area, kind)?);
        wait_for("the scene does not show", seconds(10.0), || self.shows_scene(area))
    }

    /// Its colours at the edge: then all of it is there.
    fn shows_scene(&self, area: Rect) -> Option<()> {
        let file = self.folder.join("scene.png");
        platform::photograph(Rect::from_size(area.l, area.t + 200, 200, 100), &file).ok()?;
        let photo = picture::from_png(&fs::read(&file).ok()?).ok()?;
        picture::expect_scene(&photo, Rect::from_size(0, 200, 200, 100), &[], picture::PHOTO).ok()
    }

    pub fn hide_scene(&mut self) {
        self.scene = None;
        pause(SOON);
    }

    /// A part of the scene on the screen.
    pub fn on_screen(&self, part: Rect) -> Rect {
        let area = self.scene.as_ref().map_or(self.scene_area(), |s| s.area);
        part.offset(area.l, area.t)
    }

    /// What a part of the screen looks like.
    pub fn photograph(&self, area: Rect, name: &str) -> Result<Bitmap, String> {
        let file = self.folder.join(name);
        platform::photograph(area, &file)?;
        picture::from_png(&fs::read(&file).map_err(|e| e.to_string())?)
    }

    // ---- hands

    /// Fails if the mouse is not where this left it: a person needs the computer.
    fn check_mouse(&self) -> Done {
        let is = platform::mouse();
        let is_there = self.mouse.is_none_or(|m| (m.x - is.x).abs() <= 4 && (m.y - is.y).abs() <= 4);
        expect(is_there, INTERRUPTED)
    }

    pub fn move_mouse(&mut self, to: Point) -> Done {
        self.check_mouse()?;
        platform::move_mouse(to);
        self.mouse = Some(to);
        pause(Duration::from_millis(30));
        Ok(())
    }

    pub fn drag(&mut self, from: Point, to: Point) -> Done {
        const STEPS: i32 = 12;
        self.move_mouse(from)?;
        platform::press_mouse(Button::Left, true, 1);
        for i in 1..=STEPS {
            platform::move_mouse(Point::new(from.x + (to.x - from.x) * i / STEPS, from.y + (to.y - from.y) * i / STEPS));
        }
        self.mouse = Some(to);
        platform::press_mouse(Button::Left, false, 1);
        pause(Duration::from_millis(60));
        Ok(())
    }

    fn click_with(&mut self, button: Button, at: Point, times: i64) -> Done {
        self.move_mouse(at)?;
        for click in 1..=times {
            platform::press_mouse(button, true, click);
            platform::press_mouse(button, false, click);
        }
        pause(Duration::from_millis(80));
        Ok(())
    }

    pub fn click(&mut self, at: Point) -> Done {
        self.click_with(Button::Left, at, 1)
    }

    pub fn double_click(&mut self, at: Point) -> Done {
        self.click_with(Button::Left, at, 2)
    }

    /// A double click by a hand that moves a few pixels while the button is down the first time.
    pub fn shaky_double_click(&mut self, at: Point) -> Done {
        self.move_mouse(at)?;
        let shaken = Point::new(at.x + 3, at.y + 2);
        platform::press_mouse(Button::Left, true, 1);
        platform::move_mouse(shaken);
        self.mouse = Some(shaken);
        platform::press_mouse(Button::Left, false, 1);
        platform::press_mouse(Button::Left, true, 2);
        platform::press_mouse(Button::Left, false, 2);
        pause(Duration::from_millis(80));
        Ok(())
    }

    pub fn right_click(&mut self, at: Point) -> Done {
        self.click_with(Button::Right, at, 1)
    }

    pub fn wheel(&mut self, steps: i32, held: Modifiers) -> Done {
        self.check_mouse()?;
        platform::turn_wheel(steps, held);
        pause(SOON);
        Ok(())
    }

    /// Only for shortcuts of the whole system. Other keys go to the app in front, so they need [`Self::key`].
    pub fn shortcut(&self, shortcut: Hotkey) {
        let s = &self.settings;
        let named = [(s.region_hotkey, "capture"), (s.screen_hotkey, "screen"), (s.record_hotkey, "record"), (s.pause_hotkey, "pause")];
        if let Some((_, name)) = named.iter().find(|n| n.0 == shortcut)
            && platform::shortcut_by_desktop(name)
        {
            return;
        }
        if let Some(key) = shortcut.key {
            platform::press_key(key, shortcut.modifiers);
        }
    }

    /// Fails if SnapLite has no window: the key would end up in what the user has open.
    pub fn key(&self, key: Key, held: Modifiers) -> Done {
        self.check_window()?;
        platform::press_key(key, held);
        pause(Duration::from_millis(60));
        Ok(())
    }

    pub fn letter(&self, letter: char) -> Done {
        self.key(Key::Char(letter), NONE)
    }

    pub fn write(&self, text: &str) -> Done {
        self.check_window()?;
        platform::type_text(text);
        pause(Duration::from_millis(60));
        Ok(())
    }

    fn check_window(&self) -> Done {
        self.check_mouse()?;
        let has_window = !self.windows().is_empty() || self.recorder().is_some_and(|r| !platform::windows(r).is_empty());
        expect(has_window, "SnapLite has no window that a key could be for")
    }

    // ---- windows

    pub fn windows(&self) -> Vec<Rect> {
        self.process.map(platform::windows).unwrap_or_default()
    }

    /// The first window that is no overlay, once it keeps its place: clicks are aimed by it, and a title bar, for one, may come late.
    pub fn wait_for_window(&self, what: &str) -> Result<Rect, String> {
        let find = || self.windows().into_iter().find(|w| !self.covers_display(*w));
        let mut seen = wait_for(what, PATIENCE, find)?;
        wait_for("the window does not keep its place", PATIENCE, || {
            pause(SOON);
            let now = find()?;
            let is_steady = now == seen;
            seen = now;
            is_steady.then_some(now)
        })
    }

    /// One in front of the overlay, where it can be seen.
    pub fn wait_for_dialog(&self) -> Done {
        wait_for("no dialog comes to the front", PATIENCE, || {
            self.windows().first().is_some_and(|w| !self.covers_display(*w)).then_some(())
        })?;
        pause(seconds(1.0)); // it comes with an animation
        Ok(())
    }

    pub fn wait_for_no_window(&self, what: &str) -> Done {
        wait_for(what, PATIENCE, || self.windows().is_empty().then_some(()))
    }

    fn covers_display(&self, window: Rect) -> bool {
        window.inflate(3).contains_rect(self.display.bounds)
    }

    pub fn is_overlay_open(&self) -> bool {
        self.windows().iter().any(|w| self.covers_display(*w))
    }

    fn wait_for_overlay(&self, time: Duration) -> Done {
        wait_for("the overlay does not open", time, || self.is_overlay_open().then_some(()))?;
        pause(Duration::from_millis(150));
        Ok(())
    }

    pub fn wait_until_overlay_closed(&self) -> Done {
        wait_for("the overlay stays open", PATIENCE, || (!self.is_overlay_open()).then_some(()))?;
        // A desktop that puts the windows together may show it a little longer, a slow one much longer: the next picture of the screen
        // would have it in. Where something else now covers the scene, that is never seen, and the scenario goes on.
        if let Some(area) = self.scene.as_ref().map(|s| s.area) {
            let _ = wait_for("", seconds(1.0), || self.shows_scene(area));
        }
        Ok(())
    }

    // ---- the overlay

    pub fn open_overlay(&self) -> Done {
        self.shortcut(self.settings.region_hotkey);
        self.wait_for_overlay(PATIENCE)
    }

    pub fn wait_for_open_overlay(&self, time: f32) -> Done {
        self.wait_for_overlay(seconds(time))
    }

    /// After the command for a whole display: of several, the one to capture is clicked.
    pub fn click_display(&mut self, display: Display) -> Done {
        if platform::displays().len() > 1 {
            self.wait_for_open_overlay(3.0)?;
            let r = display.bounds;
            self.click(Point::new((r.l + r.r) / 2, (r.t + r.b) / 2))?;
            self.wait_until_overlay_closed()?;
        }
        Ok(())
    }

    pub fn open_overlay_to_record(&self) -> Done {
        self.shortcut(self.settings.record_hotkey);
        self.wait_for_overlay(PATIENCE)
    }

    /// By Esc, as often as it takes: it ends a text and a drag first.
    pub fn leave_overlay(&self) -> Done {
        for _ in 0..4 {
            if self.is_overlay_open() {
                self.key(Key::Escape, NONE)?;
                pause(SOON);
            }
        }
        self.wait_until_overlay_closed()
    }

    /// Drags from the first to the last pixel of a part of the scene.
    pub fn select(&mut self, part: Rect) -> Done {
        let r = self.on_screen(part);
        self.drag(Point::new(r.l, r.t), Point::new(r.r - 1, r.b - 1))
    }

    /// Opens the overlay and selects a part of the scene.
    pub fn capture(&mut self, part: Rect) -> Done {
        self.open_overlay()?;
        self.select(part)
    }

    /// Copies what is selected, and returns the picture.
    pub fn copy(&self) -> Result<Bitmap, String> {
        platform::fill_clipboard("nothing yet")?;
        self.key(Key::Enter, NONE)?;
        self.copied()
    }

    /// The picture that comes to the clipboard after [`platform::fill_clipboard`].
    pub fn copied(&self) -> Result<Bitmap, String> {
        let file = wait_for("no picture comes to the clipboard", PATIENCE, platform::picture_on_clipboard)?;
        let _ = fs::write(self.folder.join("copied.png"), &file);
        picture::from_png(&file)
    }

    pub fn copy_and_compare(&self, part: Rect, except: &[Rect]) -> Done {
        let picture = self.copy()?;
        self.wait_until_overlay_closed()?;
        picture::expect_scene(&picture, part, except, picture::EXACT)
    }

    /// Where the buttons at a selection are.
    pub fn toolbar(&self, part: Rect) -> Toolbar {
        let scrolls = platform::missing(Feature::LongPictures).is_none();
        Toolbar::new(self.on_screen(part), self.display.bounds, self.display.scale, self.tools, scrolls)
    }

    /// Clicks a button of the bar that is shown while a picture grows.
    pub fn click_scroll_bar(&mut self, button: ScrollButton) -> Done {
        let window = self.wait_for_window("the bar of the long picture does not show")?;
        // Only the system knows how wide its texts are, so this one is laid out until it is as wide.
        let bar = || ScrollBar::new(self.display.scale);
        letters::fit(|| bar().panel.width() > window.width());
        self.click(middle(bar().rect_of(button).offset(window.l, window.t)))
    }

    /// The bar at the top of the display before anything is selected, with the button for the last area. Its texts decide how wide it is,
    /// and only the system knows how wide they are, so that is taken from the screen.
    pub fn start_bar(&self) -> Result<StartBar, String> {
        let knows_windows = platform::missing(Feature::PickWindows).is_none();
        let bar = || StartBar::new(self.display.bounds, self.display.scale, false, knows_windows, true);
        pause(SOON);
        // Between its edge and what is in it, where it has one colour.
        let y = bar().panel.t + scaled(3.0, self.display.scale);
        let all = self.display.bounds;
        let line = self.photograph(Rect::from_size(all.l, y, all.width(), 1), "bar.png")?;
        let center = line.width() / 2;
        let is_bar = |x: &i32| picture::is_near(line.at(Point::new(*x, 0)), line.at(Point::new(center, 0)), 12);
        let width = (center..line.width()).take_while(is_bar).count() + (0..center).rev().take_while(is_bar).count();
        // The round corners are cut off there.
        let width = width as i32 + scaled(8.0, self.display.scale);
        expect(width < all.width() * 9 / 10, "the bar at the top is not seen")?;
        letters::fit(|| bar().panel.width() > width);
        Ok(bar())
    }

    /// Clicks a button of the toolbar. One that is not seen is behind the arrow beside one of its kind.
    pub fn click_tool(&mut self, part: Rect, id: ButtonId) -> Done {
        let bar = self.toolbar(part);
        if bar.buttons.iter().any(|b| b.id == id) {
            return self.click(middle(bar.rect_of(id)));
        }
        let more = toolbar::kind_of(id).ok_or(format!("no button has {id:?}"))?.more;
        self.click(middle(bar.rect_of(more)))?;
        pause(SOON);
        let list = Flyout::new(more, &bar, self.display.bounds);
        toolbar::remember(&mut self.tools, id);
        self.click_button(&list.buttons, id)
    }

    pub fn click_button(&mut self, all: &[BarButton], id: ButtonId) -> Done {
        self.click(middle(buttons::rect_of(all, id)))
    }

    // ---- files

    fn files_in(folder: &Path) -> Vec<PathBuf> {
        let all = fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path());
        // Not yet complete: SnapLite gives it its name at the end.
        let mut all: Vec<_> =
            all.filter(|p| p.extension().is_some_and(|e| ["png", "jpg", "mp4", "webm", "gif"].iter().any(|x| e == *x))).collect();
        all.sort();
        all
    }

    pub fn pictures(&self) -> Vec<PathBuf> {
        Self::files_in(&self.settings.save_folder)
    }

    pub fn videos(&self) -> Vec<PathBuf> {
        Self::files_in(&self.settings.video_folder)
    }

    /// The picture that is saved after there were `before`.
    pub fn saved_after(&self, before: usize) -> Result<PathBuf, String> {
        let file = wait_for("no picture is saved", PATIENCE, || self.pictures().into_iter().nth(before))?;
        pause(SOON);
        Ok(file)
    }

    pub fn open_picture(&self, file: &Path) -> Result<Bitmap, String> {
        picture::from_png(&fs::read(file).map_err(|e| e.to_string())?)
    }

    // ---- recording

    pub fn recorder(&self) -> Option<u32> {
        self.process.and_then(platform::recorder_of)
    }

    pub fn record_bar(&self, part: Rect) -> RecordBar {
        RecordBar::new(self.on_screen(part), self.display.work, self.display.scale, clicks_unknown())
    }

    /// Selects a part of the scene and starts to record it.
    pub fn record(&mut self, part: Rect) -> Done {
        self.open_overlay_to_record()?;
        self.select(part)?;
        self.key(Key::Enter, NONE)?;
        self.wait_until_overlay_closed()
    }

    /// Until the first frame is in the file.
    pub fn wait_for_first_frame(&self, time: f32) -> Result<PathBuf, String> {
        let has_frame = |file: &PathBuf| fs::metadata(file).is_ok_and(|m| m.len() > 2000);
        wait_for("the recording does not begin", seconds(time), || self.recording_file().filter(has_frame))
    }

    /// The newest one, whatever it is called while it is written.
    fn recording_file(&self) -> Option<PathBuf> {
        let all = fs::read_dir(&self.settings.video_folder).ok()?.flatten().map(|f| f.path());
        all.max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok())
    }

    pub fn stop_recording(&self) -> Result<PathBuf, String> {
        self.shortcut(self.settings.record_hotkey);
        self.finished_video()
    }

    pub fn wait_for_recorder_to_end(&self) -> Done {
        wait_for("the recorder does not end", seconds(20.0), || self.recorder().is_none().then_some(()))
    }

    pub fn finished_video(&self) -> Result<PathBuf, String> {
        self.wait_for_recorder_to_end()?;
        self.videos().pop().ok_or_else(|| "there is no video".into())
    }

    /// Records a part of the scene, and waits until the first frame is in the file.
    pub fn begin_recording(&mut self, part: Rect) -> Done {
        self.record(part)?;
        self.wait_for_first_frame(8.0).map(|_| ())
    }

    /// Records a part of the scene for some seconds.
    pub fn film(&mut self, part: Rect, time: f32) -> Result<PathBuf, String> {
        self.begin_recording(part)?;
        pause(seconds(time));
        self.stop_recording()
    }

    /// The bar while recording: where it is, and its buttons on the screen.
    pub fn recorder_bar(&self) -> Result<Rect, String> {
        wait_for("there is no bar while recording", PATIENCE, || {
            let windows = platform::windows(self.recorder()?);
            windows.into_iter().find(|w| {
                w.width() > 3 * w.height() && w.width() > scaled(150.0, self.display.scale) && w.width() < self.display.bounds.width() / 2
            })
        })
    }

    pub fn click_recorder(&mut self, button: RecorderButton) -> Done {
        let (bar, layout) = (self.recorder_bar()?, RecorderBarLayout::new(None, self.display.scale));
        let r = layout.rect_of(button);
        // The buttons are at the right end, the grip at the left one; between them there may be more than is known here.
        let x = if button == RecorderButton::Move { bar.l + r.l } else { bar.r - layout.panel.r + r.l };
        self.click(Point::new(x + r.width() / 2, bar.t + r.t + r.height() / 2))
    }

    // ---- menus and windows

    /// Opens the menu of the icon and chooses the entry that is `down` below the first one. On Windows and Linux the menu is on the
    /// right button; the left one captures there.
    pub fn choose_from_tray(&mut self, down: usize) -> Done {
        #[cfg(windows)]
        {
            // The list of hidden icons may be closing just then, and the click go to what is under it. The keys must not follow it.
            for _ in 0..3 {
                let icon = wait_for("the icon is not there", PATIENCE, || self.process.and_then(platform::tray_icon))?;
                self.right_click(icon)?;
                if wait_for("", seconds(1.5), || platform::is_menu_open(self.process()).then_some(())).is_ok() {
                    return self.choose_entry(down);
                }
            }
            Err("the menu of the icon does not open".into())
        }
        #[cfg(not(windows))]
        {
            let icon = wait_for("the icon is not there", PATIENCE, || self.process.and_then(platform::tray_icon))?;
            if cfg!(target_os = "macos") {
                self.click(icon)?
            } else {
                self.right_click(icon)?
            }
            // The Mac has one entry more before these until every app may be asked about the parts of its windows.
            use crate::scenarios::windows::entry;
            if cfg!(target_os = "macos") && down >= entry::SETTINGS {
                return self.choose_by(Key::Up, entry::EXIT - down);
            }
            self.choose_entry(down)
        }
    }

    pub fn tray_icon(&self) -> Result<Point, String> {
        wait_for("the icon is not there", PATIENCE, || self.process.and_then(platform::tray_icon))
    }

    /// Does what the user does to the icon instead of opening its menu: a click, or where a click opens the menu, what the system has
    /// for that.
    pub fn click_tray_icon(&mut self, icon: Point) -> Done {
        self.click_with(Button::Left, icon, platform::clicks_on_tray_icon())
    }

    /// In a menu that has just opened.
    pub fn choose_entry(&self, down: usize) -> Done {
        self.choose_by(Key::Down, down)
    }

    /// `Key::Up` begins at the last entry.
    fn choose_by(&self, key: Key, steps: usize) -> Done {
        pause(seconds(0.5));
        for _ in 0..=steps {
            platform::press_key(key, NONE);
            pause(Duration::from_millis(40));
        }
        platform::press_key(Key::Enter, NONE);
        pause(seconds(0.4));
        Ok(())
    }

    pub fn settings_layout(&self) -> Layout {
        let shortcut = platform::missing(Feature::DesktopShortcut).is_none().then_some(false);
        let desktop =
            Desktop { clicks_unknown: clicks_unknown(), pointer_unknown: pointer_unknown(), shortcut, ..Desktop::usual(String::new()) };
        Layout::settings(&self.settings, false, "", &desktop)
    }

    /// Clicks a control of a window, whose title bar is above what `layout` describes.
    pub fn click_control(&mut self, window: Rect, layout: &Layout, id: i32) -> Done {
        let control = layout.controls.iter().find(|c| c.id == id).ok_or(format!("there is no control {id}"))?;
        let size = |v: i32| scaled(v as f32, self.display.scale);
        let r = control.rect;
        let (left, top) = (window.l + (window.width() - size(layout.width)) / 2, window.b - size(layout.height));
        self.click(Point::new(left + size(r.l + r.r) / 2, top + size(r.t + r.b) / 2))
    }
}

/// All places but none.
pub fn stamp_places() -> impl Iterator<Item = StampPlace> {
    StampPlace::ALL.into_iter().filter(|&p| p != StampPlace::None)
}
