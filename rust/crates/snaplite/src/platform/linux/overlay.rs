//! The full-screen window shown while capturing. At most one exists.
//!
//! Its state is only borrowed for as long as the overlay itself works; everything else happens afterwards, in `perform`, where a
//! dialog may wait for the user while events go on.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use snaplite_core::corners::Corners;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::overlay::AppWindow;
use snaplite_core::overlay::controller::{Options, Overlay, Request};
use snaplite_core::pixels::Bitmap;
use snaplite_core::scaling::Scaler;
use snaplite_core::stamp::Stamp;
use snaplite_core::watermark::Watermark;
use snaplite_core::{strings, text};
use x11rb::protocol::Event;
use x11rb::protocol::randr::{ConnectionExt as _, NotifyMask};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, KeyButMask, NotifyMode};

use super::clipboard::{self, Content};
use super::event_loop::{self, Timer};
use super::input_method::Writer;
use super::picture::Picture as Shown;
use super::regions::Accessibility;
use super::screen::OpenWindow;
use super::x::{self, Kind, x};
use super::{
    app, dialog, files, input_method, keys, local_time, mouse, pin, portal, screen, scroll_capture, settings_window, sound, trim_memory,
};
use crate::export::Picture;
use crate::regions::RegionFinder;
use crate::state::settings;
use crate::{recording_control, trace};

const TILE_ROWS: i32 = 256;
const CARET_MS: u32 = 530;
/// How often, and for how long, to try again to get mouse and keyboard when another program has them, such as an open menu.
const TRY_MS: u32 = 100;
const TRIES: i32 = 30;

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

/// Where the picture has more pixels than the screen has for programs: with a scale of the desktop such as 150 %, on Wayland.
struct Enlarged {
    scaler: Scaler,
    tile: Bitmap,
}

struct Window {
    window: u32,
    purpose: Purpose,
    /// The captured part of the screen.
    screen: Rect,
    overlay: Overlay,
    /// Pixels of the picture for each of the screen.
    ratio: f32,
    enlarged: Option<Enlarged>,
    /// What is painted goes through this small picture.
    tile: Option<Shown>,
    /// Those that can be picked, until the finder has them.
    windows: Vec<OpenWindow>,
    finder: Option<RegionFinder>,
    /// Showing the overlay comes first; looking for regions would only slow that down.
    first_request: Option<(AppWindow, Point)>,
    painted: bool,
    dialog_open: bool,
    is_typing: bool,
    /// Where they were when the picture was made.
    monitors: Vec<Rect>,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
    static HANDLE: Cell<u32> = const { Cell::new(0) };
    /// Whether the desktop is making the picture of the screen right now.
    static IS_OPENING: Cell<bool> = const { Cell::new(false) };
    static CARET: Timer = const { Timer::new() };
    static TRYING: Timer = const { Timer::new() };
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
    HANDLE.get() != 0 || IS_OPENING.get()
}

/// Back to the overlay from the dialog for saving, which the user may not find any more: on Wayland the desktop puts it behind.
pub fn stop_asking() {
    if with(|w| w.dialog_open) == Some(true) {
        portal::give_up();
    }
}

pub fn open(purpose: Purpose) -> Result<(), String> {
    if is_open() {
        return Ok(());
    }
    trace::go_on("open overlay");
    let area = screen::all();
    let mut settings = settings(|s| s.clone());
    IS_OPENING.set(true);
    let image = screen::capture(area, settings.capture_cursor);
    IS_OPENING.set(false);
    let image = image?;
    trace::mark("captured");
    let windows = screen::windows(area, &image);
    trace::mark(&format!("{} windows found", windows.len()));

    let ratio = image.width() as f32 / area.width().max(1) as f32;
    let enlarged = (image.width() != area.width() || image.height() != area.height())
        .then(|| Enlarged { scaler: Scaler::new((image.width(), image.height()), (area.width(), area.height())), tile: Bitmap::new(0, 0) });
    let options = Options {
        windows: windows.iter().map(|w| w.window).collect(),
        setup: (purpose == Purpose::Record).then_some(settings.recording),
        screens: if let Purpose::Screen { with_taskbar } = purpose { Some(with_taskbar) } else { None },
        last: *settings.last_area_of(purpose == Purpose::Record),
        scrolls: screen::can_watch(),
        magnify: settings.magnifier,
        stamp: (purpose != Purpose::Record).then(|| Stamp::new(settings.image_stamp, local_time())),
        watermark: if purpose != Purpose::Record { settings.watermark() } else { Watermark::default() },
        clicks_unknown: screen::is_wayland(),
    };
    let monitors = screen::monitors_in(area, &image);
    let overlay = Overlay::new(image, settings.style, monitors, options);
    let is_managed = screen::is_wayland();
    // The desktop gives the keyboard only to windows that it manages. On X11 nothing of it may be in between.
    let window = x::create_window(if is_managed { Kind::Dialog } else { Kind::Free }, "SnapLite", area)?;
    if is_managed {
        fill_the_screen(window);
    }
    let state = Window {
        window,
        purpose,
        screen: area,
        overlay,
        ratio,
        enlarged,
        tile: None,
        windows,
        finder: None,
        first_request: None,
        painted: false,
        dialog_open: false,
        is_typing: false,
        monitors: screen::bounds(),
    };
    CURRENT.set(Some(state));
    HANDLE.set(window);
    event_loop::listen(window, on_event);
    let _ = x().conn.randr_select_input(window, NotifyMask::SCREEN_CHANGE);
    // The window under the mouse is highlighted from the first paint, without waiting for the mouse to move.
    let p = mouse();
    act_on_input(|o, at| o.mouse_move(at(p), false));
    x::show(window);
    if !is_managed {
        repaint(area.offset(-area.l, -area.t)); // at once, not when the screen asks for it
    }
    take_input();
    blink();
    Ok(())
}

fn fill_the_screen(window: u32) {
    let x = x();
    let a = &x.atoms;
    x::remove_frame(window);
    // Its size is up to the desktop now.
    let _ = x.conn.delete_property(window, AtomEnum::WM_NORMAL_HINTS.into());
    x.set_numbers(
        window,
        a._NET_WM_STATE,
        AtomEnum::ATOM,
        &[a._NET_WM_STATE_FULLSCREEN, a._NET_WM_STATE_ABOVE, a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER],
    );
}

/// Over all monitors, not only over one of them. Said once the desktop shows the window.
fn spread(window: u32) {
    if let Some([top, bottom, left, right]) = screen::outer_monitors() {
        x().ask(window, x().atoms._NET_WM_FULLSCREEN_MONITORS, [top, bottom, left, right, 1]);
    }
}

/// Everything that mouse and keyboard do goes to the overlay from now on.
pub fn take_input() {
    if screen::is_wayland() {
        x::activate(HANDLE.get());
    } else {
        try_to_grab(TRIES);
    }
}

fn try_to_grab(tries: i32) {
    let Some((window, dialog_open)) = with(|w| (w.window, w.dialog_open)) else { return };
    if !dialog_open && !x::grab(window) && tries > 0 {
        TRYING.with(|t| t.start(TRY_MS, move || try_to_grab(tries - 1)));
    }
}

fn blink() {
    CARET.with(|t| {
        t.start(CARET_MS, || {
            act(Overlay::blink_caret);
            if HANDLE.get() != 0 {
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

/// Returns what the overlay was there for. Who asked for it is told last, once it is gone, so that it is not in the recording.
fn close_window() -> Option<Purpose> {
    let window = CURRENT.take()?;
    let purpose = window.purpose;
    HANDLE.set(0);
    trace::mark("closing");
    settings(|s| s.style = window.overlay.style());
    CARET.with(Timer::stop);
    TRYING.with(Timer::stop);
    input_method::close();
    settings_window::type_again();
    if !screen::is_wayland() {
        x::let_go();
    }
    x::destroy(window.window);
    trace::mark("window destroyed");
    drop(window);
    text::release();
    trace::mark("memory released");
    trim_memory(); // the app now sits idle, possibly for hours
    trace::mark("closed");
    trace::flush();
    Some(purpose)
}

// ---- what the overlay is told, and what it asks for

/// Tells the overlay something, then shows what changed and does what it asks for.
fn act<R>(tell: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    let (result, areas, requests, typing) = with(|w| {
        let result = tell(&mut w.overlay);
        let areas: Vec<Rect> = w.overlay.take_dirty().collect();
        let areas = areas.into_iter().map(|r| w.on_screen(r)).collect::<Vec<_>>();
        // Letters are text only while something is typed; before and after, an input method would swallow the shortcuts.
        let is_typing = w.overlay.is_typing();
        let typing = (w.is_typing != is_typing).then_some(is_typing);
        w.is_typing = is_typing;
        (result, areas, w.overlay.take_requests(), typing)
    })?;
    if with(|w| w.overlay.is_composing()) != Some(true) {
        input_method::leave_draft();
    }
    if with(|w| w.painted) == Some(true) {
        areas.into_iter().for_each(repaint);
    }
    match typing {
        Some(true) => input_method::start(Writer { write, draft }),
        Some(false) => input_method::stop(),
        None => {}
    }
    if let Some(caret) = with(|w| w.is_typing.then(|| w.caret())).flatten() {
        input_method::place(caret);
    }
    requests.into_iter().for_each(perform);
    Some(result)
}

/// What the input method made of several keys.
fn write(text: &str) {
    act(|o| o.type_text(text));
}

fn draft(text: &str) {
    act(|o| o.compose(text));
}

/// The same for what the user did: the pointer may look different afterwards. `tell` also gets what makes a point of the picture
/// from one of the window.
fn act_on_input<R>(tell: impl FnOnce(&mut Overlay, &dyn Fn(Point) -> Point) -> R) -> Option<R> {
    let ratio = with(|w| w.ratio)?;
    let in_picture = move |p: Point| {
        let scaled = |v: i32| ((v as f32 + 0.5) * ratio) as i32;
        if ratio == 1.0 { p } else { Point::new(scaled(p.x), scaled(p.y)) }
    };
    let result = act(|o| tell(o, &in_picture));
    if let Some((window, cursor)) = with(|w| (w.window, w.overlay.cursor())) {
        thread_local!(static SHOWN: Cell<Option<(u32, snaplite_core::input::Cursor)>> = const { Cell::new(None) });
        if SHOWN.replace(Some((window, cursor))) != Some((window, cursor)) {
            x::set_cursor(window, cursor);
        }
    }
    result
}

fn perform(request: Request) {
    match request {
        Request::FindRegions(window, p) => find_regions(window, p),
        Request::FindCorners(_) => {} // apps draw them on their own here, and nobody tells
        Request::Paste => {
            if let Some(text) = clipboard::read_text() {
                act(|o| o.insert_text(&text));
            }
        }
        Request::CopyColor(color) => {
            if Content::text(&color).hand_over() {
                act(Overlay::color_copied);
            }
        }
        Request::Copy(area) => {
            remember(area);
            let picture = with(|w| w.overlay.with_stamp(area, |image| Content::picture(image, area))).flatten();
            if picture.is_some_and(Content::hand_over) {
                sound::play_shutter();
                close();
            } else {
                dialog::message(HANDLE.get(), strings::clipboard_busy());
            }
        }
        Request::Save(area) => save(area),
        Request::Pin(area) => {
            remember(area);
            // Before the overlay goes, so that the picture does not disappear for a moment.
            let picture = with(|w| (w.overlay.with_stamp(area, |image| image.crop(area)), w.on_desktop(area)));
            if let Some((picture, at)) = picture {
                pin::open(picture, at);
            }
            close();
        }
        Request::Scroll(area) => {
            remember(area);
            let at = with(|w| w.on_desktop(area));
            close_window();
            if let Some(at) = at {
                scroll_capture::open(at);
            }
        }
        Request::Record(area) => {
            remember(area);
            let at = with(|w| w.on_desktop(area));
            close_window();
            recording_control::chosen(at.map(|at| (at, Corners::default())));
        }
        Request::Screen(area) => {
            sound::play_shutter();
            let taken = with(|w| w.overlay.with_stamp(area, |image| (Content::picture(image, area), Picture::new(image, area))));
            if let Some((content, picture)) = taken {
                app::keep_screen(content, picture); // while the overlay has the keyboard: see `hand_over`
            }
            close();
        }
        Request::SetupChanged(setup) => settings(|s| s.recording = setup),
        Request::Close => close(),
    }
}

/// In pixels of the picture, to choose it again.
fn remember(area: Rect) {
    if let Some(purpose) = with(|w| w.purpose) {
        settings(|s| *s.last_area_of(purpose == Purpose::Record) = area);
    }
}

fn find_regions(window: AppWindow, p: Point) {
    with(|w| {
        if !w.painted {
            w.first_request = Some((window, p));
            return;
        }
        let finder = w.finder.get_or_insert_with(|| {
            let overlay = w.window;
            let found = move |window, regions: Vec<Rect>| {
                event_loop::post(move || {
                    // It may be another one by now, or none.
                    if HANDLE.get() == overlay {
                        act(|o| o.regions_found(window, &regions));
                    }
                });
            };
            let windows = std::mem::take(&mut w.windows);
            RegionFinder::new(|| Accessibility::new(windows), found)
        });
        finder.request(window, p);
    });
}

fn save(area: Rect) {
    remember(area);
    let (settings, window) = (settings(|s| s.clone()), HANDLE.get());
    // The dialog belongs to another program, which can only show it once the overlay is out of the way.
    let asks = settings.ask_where_to_save;
    if asks {
        with(|w| w.dialog_open = true);
        x::let_go();
        x::hide(window);
    }
    let target = files::image_path(0, &settings);
    with(|w| w.dialog_open = false);
    let Some((path, format)) = target else {
        if HANDLE.get() == window {
            // A hidden window has lost its state to the desktop, which would show it again as a window in the free part of the screen.
            if screen::is_wayland() {
                fill_the_screen(window);
            }
            x::show(window);
            take_input();
        }
        return;
    };
    let picture = with(|w| w.overlay.with_stamp(area, |image| Picture::new(image, area)));
    close();
    if let Some(picture) = picture {
        sound::play_shutter();
        app::save_in_background(picture, path, format, None);
    }
}

// ---- events

fn on_event(event: &Event) {
    let shift = |state: KeyButMask| u16::from(state) & u16::from(KeyButMask::SHIFT) != 0;
    let moved = |x: i16, y: i16, state: KeyButMask| {
        let p = Point::new(x.into(), y.into());
        act_on_input(|o, at| o.mouse_move(at(p), shift(state)));
    };
    match event {
        Event::Expose(e) => repaint(Rect::from_size(e.x.into(), e.y.into(), e.width.into(), e.height.into())),
        // On Wayland it is not known before where the mouse is.
        Event::EnterNotify(e) => moved(e.event_x, e.event_y, e.state),
        Event::MotionNotify(e) => moved(e.event_x, e.event_y, e.state),
        Event::ButtonPress(e) => {
            x().time.set(e.time);
            let p = Point::new(e.event_x.into(), e.event_y.into());
            match e.detail {
                1 => _ = act_on_input(|o, at| o.mouse_down(at(p))),
                4 => _ = act_on_input(|o, _| o.wheel(1)),
                5 => _ = act_on_input(|o, _| o.wheel(-1)),
                _ => {}
            }
        }
        Event::ButtonRelease(e) => {
            x().time.set(e.time);
            let p = Point::new(e.event_x.into(), e.event_y.into());
            match e.detail {
                1 => _ = act_on_input(|o, at| o.mouse_up(at(p), shift(e.state))),
                3 => _ = act_on_input(|o, _| o.right_click()),
                _ => {}
            }
        }
        Event::KeyPress(e) => key_down(&keys::press(e)),
        Event::KeyRelease(e) => {
            keys::release(e);
            if with(|w| w.is_typing) == Some(true) {
                input_method::takes(&keys::look_at(e), true);
            }
        }
        // Another window came in front, which only the desktop can do.
        Event::FocusOut(e) if e.mode == NotifyMode::NORMAL => _ = act(Overlay::cancel_drag),
        // The capture no longer matches the screen.
        Event::RandrScreenChangeNotify(_) if with(|w| w.monitors != screen::bounds()) == Some(true) => close(),
        Event::ConfigureNotify(e) => {
            let size = with(|w| (w.screen.width(), w.screen.height()));
            if size.is_some_and(|s| s == (e.width.into(), e.height.into())) {
                return;
            }
            trace::mark(&format!("the desktop made it {} x {}", e.width, e.height));
        }
        Event::ClientMessage(e) if e.data.as_data32()[0] == x().atoms.WM_DELETE_WINDOW => close(),
        // The desktop forgets what it is asked about a window that it does not show yet.
        Event::MapNotify(e) if screen::is_wayland() => spread(e.window),
        _ => {}
    }
}

fn key_down(press: &keys::Press) {
    if with(|w| w.is_typing) == Some(true) && input_method::takes(press, false) {
        return;
    }
    // Ctrl with Alt is for shortcuts of the desktop.
    let is_other = press.modifiers.alt || press.modifiers.win;
    if let Some(key) = press.key.filter(|_| !is_other)
        && (!press.is_repeated || Overlay::repeats(key, press.held.command))
        && act_on_input(|o, _| o.key_down(key, press.held)) == Some(true)
    {
        return;
    }
    if with(|w| w.is_typing) == Some(true)
        && let Some(letter) = press.text()
    {
        act(|o| o.type_text(letter.encode_utf8(&mut [0; 4])));
    }
}

// ---- painting

fn repaint(area: Rect) {
    let started = Instant::now();
    let first = with(|w| {
        w.paint(area);
        !std::mem::replace(&mut w.painted, true)
    });
    if first != Some(true) {
        return trace::paint(started);
    }
    x().sync();
    trace::mark("overlay visible");
    if let Some((window, p)) = with(|w| w.first_request.take()).flatten() {
        find_regions(window, p);
    }
}

impl Window {
    /// The part of the window that shows an area of the picture.
    fn on_screen(&self, area: Rect) -> Rect {
        if self.enlarged.is_none() {
            return area;
        }
        let (low, high) = (|v: i32| (v as f32 / self.ratio).floor() as i32, |v: i32| (v as f32 / self.ratio).ceil() as i32);
        Rect::new(low(area.l), low(area.t), high(area.r), high(area.b)).intersect(Rect::new(
            0,
            0,
            self.screen.width(),
            self.screen.height(),
        ))
    }

    /// Where an area of the picture is on the whole desktop.
    fn on_desktop(&self, area: Rect) -> Rect {
        self.on_screen(area).offset(self.screen.l, self.screen.t)
    }

    /// Where the next letter goes, on the screen.
    fn caret(&self) -> Rect {
        let p = self.overlay.caret_position();
        let at = |v: i32| (v as f32 / self.ratio) as i32;
        Rect::from_size(at(p.x) + self.screen.l, at(p.y) + self.screen.t, 2, 24)
    }

    /// In bands, which keeps the picture in between small even when the whole screen changes.
    fn paint(&mut self, area: Rect) {
        let area = area.intersect(Rect::new(0, 0, self.screen.width(), self.screen.height()));
        for y in (area.t..area.b).step_by(TILE_ROWS as usize) {
            let band = Rect::new(area.l, y, area.r, area.b.min(y + TILE_ROWS));
            if band.is_empty() {
                return;
            }
            if self.tile.as_ref().is_none_or(|t| t.bitmap.width() < band.width()) {
                self.tile = None; // gives its memory back first
            }
            let tile = self.tile.get_or_insert_with(|| Shown::new(band.width().max(512), TILE_ROWS));
            match &mut self.enlarged {
                None => self.overlay.paint(&mut tile.bitmap.surface_for(band)),
                Some(e) => {
                    let from = e.scaler.source_of(band);
                    if e.tile.width() < from.width() || e.tile.height() < from.height() {
                        e.tile = Bitmap::new(from.width(), from.height());
                    }
                    self.overlay.paint(&mut e.tile.surface_for(from));
                    e.scaler.scale(&e.tile, Point::new(from.l, from.t), band, &mut tile.bitmap);
                }
            }
            tile.show(self.window, band);
        }
    }
}
