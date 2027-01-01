//! What is shown over the screen while capturing: one panel for every display, because a window is shown on one of them only. All
//! of them show parts of the same overlay. At most one exists.
//!
//! Its state is only borrowed for as long as the overlay itself works; everything else happens afterwards, in `perform`.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2_app_kit::{NSScreenSaverWindowLevel, NSWindowCollectionBehavior};
use objc2_core_foundation::{CGPoint, CGRect};
use objc2_quartz_core::CATransaction;
use snaplite_core::corners::Corners;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::overlay::AppWindow;
use snaplite_core::overlay::controller::{Options, Overlay, Request};
use snaplite_core::pixels::Bitmap;
use snaplite_core::stamp::Stamp;
use snaplite_core::watermark::Watermark;
use snaplite_core::{strings, text};

use super::clipboard::{self, Content};
use super::event_loop::{self, Timer};
use super::keys::Press;
use super::regions::Accessibility;
use super::screen::{self, Displays, Rest};
use super::view::{self, At, Mouse, Owner, Panel, Typing, View};
use super::{app, dialog, files, local_time, pin, scroll_capture, trim_memory};
use crate::export::Picture;
use crate::regions::RegionFinder;
use crate::state::settings;
use crate::{recording_control, trace};

const CARET_MS: u32 = 530;
/// How long a picture may wait for the corners of its window.
const CORNERS_WAIT: Duration = Duration::from_millis(1500);
/// After closing, until the memory of all the pictures goes back to macOS.
const TRIM_MS: u32 = 500;

/// What the user chooses an area for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Capture,
    /// The recording is told what was chosen, or that the overlay closed without.
    Record,
    /// One of several monitors, which is saved and copied at once.
    Screen {
        with_taskbar: bool,
    },
}

/// What covers one display.
struct Part {
    panel: Retained<Panel>,
    view: Retained<View>,
    /// In the picture.
    place: Rect,
}

struct Window {
    purpose: Purpose,
    displays: Displays,
    /// The captured part of the screen.
    screen: Rect,
    overlay: Overlay,
    parts: Vec<Part>,
    /// Which overlay this is, since the program started.
    number: u32,
    finder: Option<RegionFinder>,
    /// Showing the overlay comes first; looking for regions would only slow that down.
    first_request: Option<(AppWindow, Point)>,
    is_shown: bool,
    /// The corners of the window that was clicked last, once macOS has shown it alone.
    corners: Option<(isize, Receiver<Corners>)>,
    /// The displays whose picture is still to come. Their panels are shown once it is there.
    rest: Rest,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
    static COUNT: Cell<u32> = const { Cell::new(0) };
    static IS_OPEN: Cell<bool> = const { Cell::new(false) };
    static GONE: RefCell<Vec<Part>> = const { RefCell::new(Vec::new()) };
    static CARET: Timer = const { Timer::new() };
    static TRIM: Timer = const { Timer::new() };
}

/// `None` when there is no overlay.
fn with<R>(use_it: impl FnOnce(&mut Window) -> R) -> Option<R> {
    CURRENT.with(|current| {
        let current = current.try_borrow_mut();
        debug_assert!(current.is_ok(), "something happened while the overlay was at work");
        current.ok()?.as_mut().map(use_it)
    })
}

pub fn is_open() -> bool {
    IS_OPEN.get()
}

pub fn open(purpose: Purpose) -> Result<(), String> {
    if is_open() {
        return Ok(());
    }
    trace::go_on("open overlay");
    let displays = Displays::now();
    let area = displays.bounds();
    let mut settings = settings(|s| s.clone());
    let mouse = screen::mouse(&displays);
    let first = displays.0.iter().position(|d| d.pixels.contains(mouse)).map(|i| (i, rest_came as fn()));
    let (image, rest) = screen::capture_first(&displays, settings.capture_cursor, first)?;
    trace::mark("captured");
    let windows = screen::windows(&displays, area);
    trace::mark(&format!("{} windows found", windows.len()));

    let options = Options {
        windows,
        setup: (purpose == Purpose::Record).then_some(settings.recording),
        screens: if let Purpose::Screen { with_taskbar } = purpose { Some(with_taskbar) } else { None },
        last: settings.last_area_of(purpose == Purpose::Record).offset(-area.l, -area.t),
        scrolls: true,
        magnify: settings.magnifier,
        stamp: (purpose != Purpose::Record).then(|| Stamp::new(settings.image_stamp, local_time())),
        watermark: if purpose != Purpose::Record { settings.watermark() } else { Watermark::default() },
        clicks_unknown: false,
    };
    let overlay = Overlay::new(image, settings.style, displays.monitors_in(area), options);
    let cover = |place: Rect| {
        let frame = displays.to_app_kit(place);
        let place = place.offset(-area.l, -area.t);
        let view = View::new(Box::new(Shown { place }), CGRect::new(CGPoint::ZERO, frame.size));
        let panel = Panel::new(frame, &view);
        // Over the menu bar and the Dock, and also beside an app that fills the screen.
        panel.setLevel(NSScreenSaverWindowLevel);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel.setHasShadow(false);
        Part { panel, view, place }
    };
    trace::mark("overlay made");
    let parts: Vec<Part> = displays.0.iter().map(|d| cover(d.pixels)).collect();
    trace::mark("panels made");
    // Those of the other displays come once their pictures are there.
    let panels = parts.iter().enumerate().filter(|(i, _)| !rest.waits_for(*i));
    let panels: Vec<_> = panels.map(|(_, p)| (p.panel.clone(), p.place.offset(area.l, area.t).contains(mouse))).collect();
    let number = COUNT.get() + 1;
    COUNT.set(number);
    let (finder, first_request) = (None, None);
    let window =
        Window { purpose, displays, screen: area, overlay, parts, number, finder, first_request, is_shown: false, corners: None, rest };
    CURRENT.set(Some(window));
    IS_OPEN.set(true);
    // The window under the mouse is highlighted from the first paint, without waiting for the mouse to move.
    act_on_input(|o, screen| o.mouse_move(Point::new(mouse.x - screen.l, mouse.y - screen.t), false));
    for (panel, _) in &panels {
        panel.orderFrontRegardless();
    }
    if let Some((panel, _)) = panels.iter().find(|p| p.1).or(panels.first()) {
        panel.makeKeyWindow();
    }
    // Now, not when the loop comes around to it.
    panels.iter().for_each(|(panel, _)| panel.displayIfNeeded());
    CATransaction::flush();
    trace::mark("overlay visible");
    let first = with(|w| {
        w.is_shown = true;
        w.first_request.take()
    });
    if let Some((window, p)) = first.flatten() {
        find_regions(window, p);
    }
    show_cursor();
    blink();
    Ok(())
}

/// The picture of another display has come.
fn rest_came() {
    show_displays(with(|w| w.rest.take_arrived()).unwrap_or_default());
}

/// Before anything the user does: it may draw on the picture, save or copy it, which needs all of it.
fn finish_picture() {
    show_displays(with(|w| w.rest.finish()).unwrap_or_default());
}

fn show_displays(numbers: Vec<usize>) {
    let parts = with(|w| numbers.iter().filter_map(|&i| w.parts.get(i)).map(|p| (p.panel.clone(), p.view.clone(), p.place)).collect());
    let parts: Vec<_> = parts.unwrap_or_default();
    for (panel, view, place) in &parts {
        view.repaint(Rect::from_size(0, 0, place.width(), place.height()));
        panel.orderFrontRegardless();
        panel.displayIfNeeded();
    }
    if !parts.is_empty() {
        CATransaction::flush();
        trace::mark("another display visible");
    }
}

fn blink() {
    CARET.with(|t| {
        t.start(CARET_MS, || {
            act(Overlay::blink_caret);
            if is_open() {
                blink();
            }
        });
    });
}

/// Nothing was chosen, if there was something to choose.
pub fn close() {
    if close_window() == Some(Purpose::Record) {
        recording_control::chosen(None);
    }
}

/// The displays are not what they were when the picture was made.
pub fn on_displays_changed() {
    let now = Displays::now();
    if with(|w| w.displays != now) == Some(true) {
        close();
    }
}

/// Returns what the overlay was there for. Who asked for it is told last, once it is gone, so that it is not in the recording.
fn close_window() -> Option<Purpose> {
    let window = CURRENT.take()?;
    let purpose = window.purpose;
    IS_OPEN.set(false);
    trace::mark("closing");
    settings(|s| s.style = window.overlay.style());
    CARET.with(Timer::stop);
    for part in &window.parts {
        part.panel.orderOut(None);
        part.panel.close();
    }
    view::set_cursor(Default::default());
    // One of them may be in the middle of telling about the key or the click that closed it, and has to be there until it is done.
    GONE.set(window.parts);
    event_loop::post(|| {
        drop(GONE.take());
        event_loop::let_go();
        // Once all of that is gone.
        TRIM.with(|t| t.start(TRIM_MS, trim_memory));
    });
    drop(window.overlay);
    text::release();
    trace::mark("closed");
    trace::flush();
    Some(purpose)
}

// ---- what the overlay is told, and what it asks for

/// Tells the overlay something, then shows what changed and does what it asks for.
fn act<R>(tell: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    let (result, areas, requests, left) = with(|w| {
        let was_composing = w.overlay.is_composing();
        let result = tell(&mut w.overlay);
        let mut areas = Vec::new();
        for area in w.overlay.take_dirty() {
            for part in &w.parts {
                let seen = area.intersect(part.place);
                if !seen.is_empty() {
                    areas.push((part.view.clone(), seen.offset(-part.place.l, -part.place.t)));
                }
            }
        }
        // The user went elsewhere in the middle of a word.
        let left: Vec<_> = if was_composing && !w.overlay.is_composing() {
            w.parts.iter().filter(|p| p.panel.isKeyWindow()).map(|p| p.view.clone()).collect()
        } else {
            Vec::new()
        };
        (result, areas, w.overlay.take_requests(), left)
    })?;
    if !IS_WRITING.get() {
        left.iter().for_each(|view| view.leave_draft());
    }
    areas.into_iter().for_each(|(view, area)| view.repaint(area));
    requests.into_iter().for_each(perform);
    Some(result)
}

thread_local! {
    /// Whether it is the input method itself that changes the text.
    static IS_WRITING: Cell<bool> = const { Cell::new(false) };
}

/// The same for what the user did: the pointer may look different afterwards. `tell` also gets the area that the picture shows.
fn act_on_input<R>(tell: impl FnOnce(&mut Overlay, Rect) -> R) -> Option<R> {
    let screen = with(|w| w.screen)?;
    let result = act(|o| tell(o, screen));
    show_cursor();
    result
}

/// Every time the mouse has moved: macOS changes the pointer by itself when a window comes or goes.
fn show_cursor() {
    if let Some(cursor) = with(|w| w.overlay.cursor()) {
        view::set_cursor(cursor);
    }
}

fn perform(request: Request) {
    match request {
        Request::FindRegions(window, p) => find_regions(window, p),
        Request::FindCorners(window) => {
            _ = with(|w| w.corners = screen::corners_of(window, &w.displays, w.screen).map(|answer| (window.handle, answer)));
        }
        Request::Save(area) => save(area),
        Request::Pin(area) => {
            remember(area);
            let picture = with(|w| {
                let (scale, at) = (w.scale_of(area), w.displays.to_app_kit(area.offset(w.screen.l, w.screen.t)));
                w.finish_corners();
                let corner = Point::new(area.l, area.t);
                (w.overlay.with_corners(area, |image, cutout| (pin::copy_of(image, area), cutout.from(corner))), at, scale)
            });
            // Before the overlay goes, so that the picture does not disappear for a moment.
            if let Some(((picture, cutout), at, scale)) = picture {
                pin::open(picture, cutout, at, scale);
            }
            close();
        }
        Request::Paste => {
            if let Some(text) = clipboard::read_text() {
                act(|o| o.insert_text(&text));
            }
        }
        Request::CopyColor(color) => {
            if Content::Text(color).hand_over() {
                act(Overlay::color_copied);
            }
        }
        Request::Copy(area) => {
            remember(area);
            let picture = with(|w| {
                let scale = w.scale_of(area);
                w.finish_corners();
                w.overlay.with_corners(area, |image, cutout| Content::cut_picture(image, area, scale, cutout))
            });
            let picture = picture.flatten();
            let is_copied = picture.is_some_and(Content::hand_over);
            trace::mark("copied");
            close();
            if is_copied {
                app::play_shutter();
            } else {
                dialog::message(strings::clipboard_busy());
            }
        }
        Request::Scroll(area) => {
            let area = remember(area);
            close_window();
            scroll_capture::open(area);
        }
        Request::Record(area) => {
            let corners = with(|w| {
                w.finish_corners();
                w.overlay.corners_in(area).offset(w.screen.l, w.screen.t)
            });
            let area = remember(area);
            close_window();
            recording_control::chosen(Some((area, corners.unwrap_or_default())));
        }
        Request::Screen(area) => {
            app::play_shutter();
            let taken = with(|w| {
                let scale = w.scale_of(area);
                let take = |image: &Bitmap| (Content::picture(image, area, scale), Picture::new(image, area).with_scale(scale));
                w.overlay.with_stamp(area, take)
            });
            close();
            if let Some((content, picture)) = taken {
                app::keep_screen(content, picture);
            }
        }
        Request::SetupChanged(setup) => settings(|s| s.recording = setup),
        Request::Close => close(),
    }
}

fn find_regions(window: AppWindow, p: Point) {
    with(|w| {
        if !w.is_shown {
            w.first_request = Some((window, p));
            return;
        }
        let finder = w.finder.get_or_insert_with(|| {
            let (number, displays) = (w.number, w.displays.clone());
            let found = move |window, regions: Vec<Rect>| {
                event_loop::post(move || {
                    // It may be another one by now, or none.
                    if with(|w| w.number) == Some(number) {
                        act(|o| o.regions_found(window, &regions));
                    }
                });
            };
            RegionFinder::new(|| Accessibility::new(displays), found)
        });
        finder.request(window, p);
    });
}

fn save(area: Rect) {
    remember(area);
    let settings = settings(|s| s.clone());
    let Some((path, format)) = files::image_path(&settings) else {
        // The keys were with the dialog.
        if let Some(panel) = with(|w| w.parts.first().map(|p| p.panel.clone())).flatten() {
            panel.makeKeyWindow();
        }
        return;
    };
    let picture = with(|w| {
        let scale = w.scale_of(area);
        w.finish_corners();
        w.overlay.with_corners(area, |image, cutout| Picture::new(image, area).with_cutout(cutout, image, area)).with_scale(scale)
    });
    close();
    if let Some(picture) = picture {
        app::play_shutter();
        app::save_in_background(picture, path, format, None);
    }
}

impl Window {
    /// Pixels for each point where most of an area of the picture is.
    fn scale_of(&self, area: Rect) -> f32 {
        self.displays.with_most_of(area.offset(self.screen.l, self.screen.t)).map_or(1.0, |d| d.scale as f32)
    }

    /// Before a picture is taken out: the corners of the window in it have to be known. Without an answer they stay as they are.
    fn finish_corners(&mut self) {
        if let Some((window, answer)) = self.corners.take()
            && let Ok(corners) = answer.recv_timeout(CORNERS_WAIT)
        {
            self.overlay.corners_found(window, corners);
            trace::mark("corners");
        }
    }
}

/// To choose it again. Returns where it is on the screen.
fn remember(area: Rect) -> Rect {
    let Some((purpose, screen)) = with(|w| (w.purpose, w.screen)) else { return area };
    let area = area.offset(screen.l, screen.t);
    settings(|s| *s.last_area_of(purpose == Purpose::Record) = area);
    area
}

// ---- one display

/// What a view shows of the overlay.
struct Shown {
    place: Rect,
}

thread_local!(static PAINTING_SINCE: Cell<Option<Instant>> = const { Cell::new(None) });

impl Owner for Shown {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        PAINTING_SINCE.set(PAINTING_SINCE.get().or_else(|| Some(Instant::now())));
        with(|w| w.overlay.paint(&mut to.surface_for(area.offset(self.place.l, self.place.t))));
    }

    fn painted(&self) {
        if let Some(since) = PAINTING_SINCE.take() {
            trace::paint(since);
        }
    }

    fn mouse(&self, what: Mouse, at: At) {
        // Not in pixels of the view: while dragging, events go to the panel where the button went down.
        let Some(pixel) = with(|w| w.displays.pixel_at(at.screen)) else { return };
        if !matches!(what, Mouse::Move | Mouse::Left) {
            finish_picture();
        }
        act_on_input(|o, screen| {
            let p = Point::new(pixel.x - screen.l, pixel.y - screen.t);
            match what {
                Mouse::Move => o.mouse_move(p, at.shift),
                Mouse::Down => o.mouse_down(p),
                Mouse::Up => o.mouse_up(p, at.shift),
                Mouse::RightUp => o.right_click(),
                Mouse::Wheel(steps) => o.wheel(steps),
                Mouse::Left => {}
            }
        });
    }

    fn key(&self, press: Press) -> bool {
        let Some(key) = press.key.filter(|_| !press.is_other) else { return false };
        if press.is_repeated && !Overlay::repeats(key, press.held.command) {
            return false;
        }
        finish_picture();
        act_on_input(|o, _| o.key_down(key, press.held)) == Some(true)
    }

    fn typing(&self) -> Option<Typing> {
        with(|w| w.overlay.typed().map(|(text, caret, draft)| Typing { text: text.into(), caret, draft })).flatten()
    }

    fn write(&self, part: Range<usize>, text: &str, is_draft: bool) {
        IS_WRITING.set(true);
        act(|o| o.replace_typed(part, text, is_draft));
        IS_WRITING.set(false);
    }

    fn caret(&self) -> CGRect {
        let caret = with(|w| {
            let p = w.overlay.caret_position();
            w.displays.to_app_kit(Rect::from_size(p.x + w.screen.l, p.y + w.screen.t, 2, 48))
        });
        caret.unwrap_or(CGRect::ZERO)
    }
}
