//! The full-screen window shown while capturing. At most one exists.
//!
//! Many calls of Windows send messages back to the window before they return. Its state is therefore only borrowed for as long as
//! the overlay itself works; everything else happens afterwards, in `perform`.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::{Cursor, Held, Key};
use snaplite_core::overlay::AppWindow;
use snaplite_core::overlay::controller::{Options, Overlay, Request};
use snaplite_core::stamp::Stamp;
use snaplite_core::vietnamese::Composed;
use snaplite_core::watermark::Watermark;
use snaplite_core::{strings, text};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateRectRgn, DeleteObject, EndPaint, GetRegionData, GetUpdateRgn, HDC, InvalidateRect, PAINTSTRUCT, RGNDATAHEADER,
    UpdateWindow,
};
use windows::Win32::UI::Input::Ime::{
    CFS_POINT, COMPOSITIONFORM, HIMC, IACE_DEFAULT, ImmAssociateContext, ImmAssociateContextEx, ImmGetContext, ImmReleaseContext,
    ImmSetCompositionWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_MENU, VK_PACKET, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::clipboard::{self, Content};
use super::dib::Dib;
use super::regions::Automation;
use super::{
    crash, create_window, dialogs, front, is_down, keys, local_time, main_window, mouse, pin, point_in, register_class, screen,
    scroll_capture, to_win, trim_memory, warn,
};
use crate::export::Picture;
use crate::regions::RegionFinder;
use crate::state::settings;
use crate::{recording_control, trace};

const CLASS: PCWSTR = w!("SnapLite.Overlay");
const TILE_ROWS: i32 = 256;
const CARET_TIMER: usize = 1;
const REGIONS_FOUND: u32 = WM_APP + 1;

/// The window for other threads.
static SHOWN: AtomicIsize = AtomicIsize::new(0);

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

type Found = Arc<Mutex<Option<(isize, Vec<Rect>)>>>;

struct Window {
    hwnd: HWND,
    purpose: Purpose,
    /// The captured part of the screen.
    screen: Rect,
    overlay: Overlay,
    /// What is painted goes through this small picture.
    tile: Option<Dib>,
    finder: Option<RegionFinder>,
    found: Found,
    /// Showing the overlay comes first; looking for regions would only slow that down.
    first_request: Option<(AppWindow, Point)>,
    painted: bool,
    dialog_open: bool,
    wheel: i32,
    /// Whether input methods are on.
    ime: bool,
    /// How often it tried to get the keyboard back since another program took it.
    front_tries: i32,
    /// Letters outside the first 65,536 come in two halves.
    first_half: Option<u16>,
    /// Whether the last key was a letter that a program sent as itself, such as one for typing Vietnamese.
    is_sent: bool,
    /// What such a program sent at once, and the keys behind it.
    sent: String,
    composed: Composed,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
    static HANDLE: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static RELEASING: Cell<bool> = const { Cell::new(false) };
}

/// `None` when there is no overlay.
fn with<R>(use_it: impl FnOnce(&mut Window) -> R) -> Option<R> {
    CURRENT.with(|current| {
        let current = current.try_borrow_mut();
        debug_assert!(current.is_ok(), "a message came while the overlay was at work");
        current.ok()?.as_mut().map(use_it)
    })
}

pub fn is_open() -> bool {
    !HANDLE.get().is_invalid()
}

pub fn open(purpose: Purpose) -> Result<(), String> {
    if is_open() {
        return Ok(());
    }
    trace::go_on("open overlay");
    let area = screen::all();
    let mut settings = settings(|s| s.clone());
    let image = screen::capture(area, settings.capture_cursor)?;
    trace::mark("captured");
    let windows = screen::windows(area);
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
    let overlay = Overlay::new(image, settings.style, screen::monitors(area), options);
    register_class(CLASS, window_proc, HICON::default());
    let hwnd = create_window(CLASS, "SnapLite", WS_EX_TOPMOST | WS_EX_TOOLWINDOW, area).map_err(|e| strings::window_failed(e.code().0))?;
    enable_ime(hwnd, false);
    let window = Window {
        hwnd,
        purpose,
        screen: area,
        overlay,
        tile: None,
        finder: None,
        found: Found::default(),
        first_request: None,
        painted: false,
        dialog_open: false,
        wheel: 0,
        ime: false,
        front_tries: 0,
        first_half: None,
        is_sent: false,
        sent: String::new(),
        composed: Composed::default(),
    };
    CURRENT.set(Some(window));
    HANDLE.set(hwnd);
    SHOWN.store(hwnd.0 as isize, Ordering::Relaxed);
    show(hwnd, area);
    Ok(())
}

fn show(hwnd: HWND, area: Rect) {
    // The window under the mouse is highlighted from the first paint, without waiting for the mouse to move.
    let p = mouse();
    act(|o| o.mouse_move(Point::new(p.x - area.l, p.y - area.t), false));
    // They are in the picture already.
    front::close_open_menu();
    front::close_open_panel();
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    come_to_front(hwnd);
    set_cursor(with(|w| w.overlay.cursor()).unwrap_or_default());
    // SAFETY: the window is this thread's own.
    unsafe {
        let _ = UpdateWindow(hwnd);
        SetTimer(Some(hwnd), CARET_TIMER, 530, None);
    }
}

fn come_to_front(hwnd: HWND) {
    front::bring(hwnd);
    let _ = unsafe { SetFocus(Some(hwnd)) };
    if unsafe { GetForegroundWindow() } != hwnd {
        trace::mark(&format!("the keyboard is with {}", front::about()));
        trace::flush();
    }
}

/// An overlay without the keyboard covers the screen, and Escape does not close it. Whenever another program has the keyboard, the
/// overlay asks for it again, twice a second; a dialog of SnapLite itself keeps it.
fn keep_in_front(hwnd: HWND) {
    if unsafe { GetForegroundWindow() } == hwnd || front::is_own() {
        if with(|w| std::mem::take(&mut w.front_tries)).is_some_and(|tries| tries > 0) {
            trace::mark("the keyboard is back");
        }
        return;
    }
    let Some(tries) = with(|w| {
        w.front_tries += 1;
        w.front_tries
    }) else {
        return;
    };
    // Each try writes the trace: not more than a few, while the user looks at something else.
    if tries <= 3 || tries % 20 == 0 {
        come_to_front(hwnd);
    } else {
        front::bring(hwnd);
        let _ = unsafe { SetFocus(Some(hwnd)) };
    }
}

/// Out of the way of a message about something that broke. Works from every thread, and touches nothing else.
pub fn hide() {
    let hwnd = HWND(SHOWN.load(Ordering::Relaxed) as *mut _);
    if !hwnd.is_invalid() {
        let _ = unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
    }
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
    HANDLE.set(HWND::default());
    SHOWN.store(0, Ordering::Relaxed);
    trace::mark("closing");
    settings(|s| s.style = window.overlay.style());
    set_cursor(Cursor::Arrow); // what is below the overlay may not set one before the mouse moves
    // SAFETY: the window is this thread's own, and its state is out of reach of the messages that this sends.
    unsafe {
        let _ = KillTimer(Some(window.hwnd), CARET_TIMER);
        let _ = DestroyWindow(window.hwnd);
    }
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

fn enable_ime(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            let _ = ImmAssociateContextEx(hwnd, HIMC::default(), IACE_DEFAULT);
        } else {
            ImmAssociateContext(hwnd, HIMC::default());
        }
    }
}

/// Tells the overlay something, then shows what changed and does what it asks for.
fn act<R>(tell: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    let (result, requests, ime) = with(|w| {
        let result = tell(&mut w.overlay);
        for area in w.overlay.take_dirty() {
            let _ = unsafe { InvalidateRect(Some(w.hwnd), Some(&to_win(area)), false) };
        }
        // Letters are text only while something is typed; before and after, an input method would swallow the shortcuts.
        let typing = w.overlay.is_typing();
        let ime = (w.ime != typing).then_some((w.hwnd, typing));
        w.ime = typing;
        (result, w.overlay.take_requests(), ime)
    })?;
    if let Some((hwnd, on)) = ime {
        enable_ime(hwnd, on);
    }
    requests.into_iter().for_each(perform);
    Some(result)
}

/// The same for what the user did: the pointer may look different afterwards.
fn act_on_input<R>(tell: impl FnOnce(&mut Overlay) -> R) -> Option<R> {
    let result = act(tell);
    if let Some(cursor) = with(|w| w.overlay.cursor()) {
        set_cursor(cursor);
    }
    result
}

fn perform(request: Request) {
    let hwnd = HANDLE.get();
    match request {
        Request::FindRegions(window, p) => find_regions(window, p),
        Request::FindCorners(window) => {
            let corners = with(|w| screen::corners_of(window, w.screen, w.overlay.image())).unwrap_or_default();
            act(|o| o.corners_found(window.handle, corners));
        }
        Request::Paste => {
            if let Some(text) = clipboard::read_text(hwnd) {
                act(|o| o.insert_text(&text));
            }
        }
        Request::CopyColor(color) => {
            if Content::text(&color).is_some_and(|c| c.hand_over(hwnd)) {
                act(Overlay::color_copied);
            }
        }
        Request::Copy(area) => {
            remember(area);
            let picture = with(|w| w.overlay.with_corners(area, |image, cutout| Content::cut_picture(image, area, cutout))).flatten();
            if picture.is_some_and(|p| p.hand_over(hwnd)) {
                main_window::play_shutter();
                close();
            } else {
                warn(hwnd, strings::clipboard_busy());
            }
        }
        Request::Save(area) => save(hwnd, area),
        Request::Pin(area) => {
            let at = remember(area);
            // Before the overlay goes, so that the picture does not disappear for a moment.
            let corner = Point::new(area.l, area.t);
            let picture = with(|w| w.overlay.with_corners(area, |image, cutout| (pin::copy_of(image, area), cutout.from(corner))));
            if let Some((Some(picture), cutout)) = picture {
                pin::open(picture, cutout, at);
            }
            close();
        }
        Request::Scroll(area) => {
            let area = remember(area);
            close_window();
            scroll_capture::open(area);
        }
        Request::Record(area) => {
            let corners = with(|w| w.overlay.corners_in(area).offset(w.screen.l, w.screen.t)).unwrap_or_default();
            let area = remember(area);
            close_window();
            recording_control::chosen(Some((area, corners)));
        }
        Request::Screen(area) => {
            main_window::play_shutter();
            let taken = with(|w| w.overlay.with_stamp(area, |image| (Content::picture(image, area), Picture::new(image, area))));
            close();
            if let Some((content, picture)) = taken {
                main_window::keep_screen(content, picture);
            }
        }
        Request::SetupChanged(setup) => settings(|s| s.recording = setup),
        Request::Close => close(),
    }
}

/// To choose it again. Returns where it is on the screen.
fn remember(area: Rect) -> Rect {
    let Some((purpose, screen)) = with(|w| (w.purpose, w.screen)) else { return area };
    let area = area.offset(screen.l, screen.t);
    settings(|s| *s.last_area_of(purpose == Purpose::Record) = area);
    area
}

fn save(hwnd: HWND, area: Rect) {
    remember(area);
    with(|w| w.dialog_open = true);
    let target = dialogs::image_path(hwnd, &settings(|s| s.clone()));
    with(|w| w.dialog_open = false);
    let Some((path, format)) = target else {
        let _ = unsafe { SetFocus(Some(hwnd)) };
        return;
    };
    let picture = with(|w| w.overlay.with_corners(area, |image, cutout| Picture::new(image, area).with_cutout(cutout, image, area)));
    close();
    if let Some(picture) = picture {
        main_window::play_shutter();
        main_window::save_in_background(picture, path, format, None);
    }
}

fn find_regions(window: AppWindow, p: Point) {
    with(|w| {
        if !w.painted {
            w.first_request = Some((window, p));
            return;
        }
        let finder = w.finder.get_or_insert_with(|| {
            let (screen, found, hwnd) = (w.screen, w.found.clone(), w.hwnd.0 as isize);
            let found = move |window, regions| {
                *found.lock().unwrap_or_else(PoisonError::into_inner) = Some((window, regions));
                // The window may be gone by now, which does no harm.
                let _ = unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), REGIONS_FOUND, WPARAM(0), LPARAM(0)) };
            };
            RegionFinder::new(move || Automation::new(screen), found)
        });
        finder.request(window, p);
    });
}

fn set_cursor(cursor: Cursor) {
    let id = match cursor {
        Cursor::None => {
            unsafe { SetCursor(None) };
            return;
        }
        Cursor::Arrow => IDC_ARROW,
        Cursor::Cross => IDC_CROSS,
        Cursor::Hand => IDC_HAND,
        Cursor::Move => IDC_SIZEALL,
        Cursor::SizeNS => IDC_SIZENS,
        Cursor::SizeWE => IDC_SIZEWE,
        Cursor::SizeNWSE => IDC_SIZENWSE,
        Cursor::SizeNESW => IDC_SIZENESW,
        Cursor::Text => IDC_IBEAM,
    };
    unsafe { SetCursor(LoadCursorW(None, id).ok()) };
}

// ---- messages

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = if hwnd == HANDLE.get() && !crash::is_broken() { handle(hwnd, msg, wp, lp) } else { None };
    handled.map_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) }, LRESULT)
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<isize> {
    match msg {
        WM_ERASEBKGND | WM_SETCURSOR => return Some(1),
        WM_PAINT => paint(hwnd),
        WM_LBUTTONDOWN => {
            // A click lets a window come to the front, also where Windows did not let the overlay at first.
            if unsafe { GetForegroundWindow() } != hwnd && !front::is_own() {
                come_to_front(hwnd);
            }
            unsafe { SetCapture(hwnd) };
            act_on_input(|o| o.mouse_down(point_in(lp)));
        }
        WM_MOUSEMOVE => _ = act_on_input(|o| o.mouse_move(point_in(lp), is_down(VK_SHIFT))),
        WM_LBUTTONUP => {
            // Released first: the button may open a dialog, which needs the mouse.
            RELEASING.set(true);
            let _ = unsafe { ReleaseCapture() };
            RELEASING.set(false);
            act_on_input(|o| o.mouse_up(point_in(lp), is_down(VK_SHIFT)));
        }
        WM_CAPTURECHANGED => {
            if !RELEASING.get() {
                act(Overlay::cancel_drag);
            }
        }
        WM_RBUTTONUP => _ = act_on_input(Overlay::right_click),
        WM_MOUSEWHEEL => {
            let steps = with(|w| {
                w.wheel += (wp.0 >> 16) as i16 as i32;
                let steps = w.wheel / 120;
                w.wheel %= 120;
                steps
            })?;
            act_on_input(|o| o.wheel(steps));
        }
        WM_KEYDOWN => {
            let is_sent = wp.0 == VK_PACKET.0 as usize;
            with(|w| w.is_sent = is_sent);
            let key = keys::from_windows(wp.0 as u32)?;
            // AltGr, which types letters on many keyboards, comes as Ctrl and Alt together.
            let held = Held { command: is_down(VK_CONTROL) && !is_down(VK_MENU), shift: is_down(VK_SHIFT) };
            let repeated = lp.0 & 0x4000_0000 != 0;
            if !repeated || Overlay::repeats(key, held.command) {
                return act_on_input(|o| o.key_down(key, held))?.then_some(0);
            }
        }
        WM_CHAR => {
            let Some(letter) = with(|w| letter(&mut w.first_half, wp.0 as u16)).flatten() else { return Some(0) };
            if with(|w| w.is_sent && !w.overlay.is_typing())? {
                key_behind(hwnd, letter);
            } else {
                act(|o| o.type_text(letter.encode_utf8(&mut [0; 4])));
            }
        }
        WM_IME_STARTCOMPOSITION => {
            place_ime_window(hwnd);
            return None;
        }
        REGIONS_FOUND => {
            let found = with(|w| w.found.lock().unwrap_or_else(PoisonError::into_inner).take()).flatten();
            if let Some((window, regions)) = found {
                act(|o| o.regions_found(window, &regions));
            }
        }
        WM_TIMER => {
            if with(|w| !w.dialog_open)? {
                keep_in_front(hwnd);
            }
            act(Overlay::blink_caret);
        }
        // The capture no longer matches the screen.
        WM_DISPLAYCHANGE => {
            if with(|w| !w.dialog_open)? {
                close();
            }
        }
        WM_CLOSE => close(),
        _ => return None,
    }
    Some(0)
}

/// A program for typing Vietnamese, such as UniKey, does not know that SnapLite wants a key and not a text. After `A` and `R`, in the
/// order of Telex, it takes away the `R`, and sends a backspace and an `ả` instead, as letters without a key. The key is found from
/// all that it sent at once.
fn key_behind(hwnd: HWND, letter: char) {
    with(|w| w.sent.push(letter));
    let mut next = MSG::default();
    // SAFETY: it only looks at the queue.
    let is_more = unsafe { PeekMessageW(&mut next, Some(hwnd), WM_KEYDOWN, WM_KEYDOWN, PM_NOREMOVE) }.as_bool()
        && next.wParam.0 == VK_PACKET.0 as usize;
    if is_more {
        return;
    }
    let key = with(|w| {
        let sent = std::mem::take(&mut w.sent);
        w.composed.key(&sent)
    })
    .flatten();
    if let Some(key) = key {
        let held = Held { command: false, shift: is_down(VK_SHIFT) };
        act_on_input(|o| o.key_down(Key::Char(key), held));
    }
}

fn letter(first_half: &mut Option<u16>, unit: u16) -> Option<char> {
    let first = first_half.take();
    match unit {
        0xD800..=0xDBFF => {
            *first_half = Some(unit);
            None
        }
        _ => char::decode_utf16(first.into_iter().chain([unit])).last()?.ok(),
    }
}

fn place_ime_window(hwnd: HWND) {
    let Some(p) = with(|w| w.overlay.is_typing().then(|| w.overlay.caret_position())).flatten() else { return };
    // SAFETY: the context is given back.
    unsafe {
        let context = ImmGetContext(hwnd);
        if !context.is_invalid() {
            let form = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x: p.x, y: p.y }, ..Default::default() };
            let _ = ImmSetCompositionWindow(context, &form);
            let _ = ImmReleaseContext(hwnd, context);
        }
    }
}

// ---- painting

fn paint(hwnd: HWND) {
    let started = Instant::now();
    let areas = areas_to_paint(hwnd);
    let mut about = PAINTSTRUCT::default();
    // SAFETY: the two calls belong together.
    let first = unsafe {
        let dc = BeginPaint(hwnd, &mut about);
        let first = with(|w| {
            areas.into_iter().for_each(|area| w.paint(dc, area));
            !std::mem::replace(&mut w.painted, true)
        });
        let _ = EndPaint(hwnd, &about);
        first
    };
    if first != Some(true) {
        return trace::paint(started);
    }
    trace::mark("overlay visible");
    if let Some((window, p)) = with(|w| w.first_request.take()).flatten() {
        find_regions(window, p);
    }
}

/// The exact rectangles, not just the one around them: dragging a selection touches only thin strips.
fn areas_to_paint(hwnd: HWND) -> Vec<Rect> {
    // SAFETY: the buffer is as large as Windows says, begins at a multiple of four, and is a header followed by rectangles.
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        GetUpdateRgn(hwnd, region, false);
        let size = GetRegionData(region, 0, None);
        let mut data = vec![0u32; (size as usize).div_ceil(4)];
        let written = GetRegionData(region, size, Some(data.as_mut_ptr().cast()));
        let _ = DeleteObject(region.into());
        const HEADER: usize = size_of::<RGNDATAHEADER>() / 4;
        if written == 0 || data.len() < HEADER {
            return Vec::new();
        }
        let numbers = |i: usize| data[i].cast_signed();
        let count = data[2] as usize; // nCount
        (0..count).map(|i| HEADER + i * 4).map(|at| Rect::new(numbers(at), numbers(at + 1), numbers(at + 2), numbers(at + 3))).collect()
    }
}

impl Window {
    /// In bands, which keeps the picture in between small even when the whole screen changes.
    fn paint(&mut self, dc: HDC, area: Rect) {
        for y in (area.t..area.b).step_by(TILE_ROWS as usize) {
            let band = Rect::new(area.l, y, area.r, area.b.min(y + TILE_ROWS));
            if self.tile.as_ref().is_none_or(|t| t.bitmap.width() < band.width()) {
                self.tile = None; // gives its memory back first
                self.tile = Dib::new(band.width().max(512), TILE_ROWS);
            }
            let Some(tile) = &mut self.tile else { return };
            tile.finish();
            self.overlay.paint(&mut tile.bitmap.surface_for(band));
            tile.copy_to(dc, band);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_input_method_can_be_turned_off_and_on_again() {
        let hwnd =
            unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None) }.unwrap();
        let has_ime = || unsafe {
            let context = ImmGetContext(hwnd);
            let _ = ImmReleaseContext(hwnd, context);
            !context.is_invalid()
        };
        let at_first = has_ime();
        enable_ime(hwnd, false);
        let off = has_ime();
        enable_ime(hwnd, true);
        let on = has_ime();
        let _ = unsafe { DestroyWindow(hwnd) };
        assert_eq!((at_first, off, on), (true, false, true));
    }
}
