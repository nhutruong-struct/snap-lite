//! The screen: its displays, the windows on it, and pictures of it.
//!
//! macOS counts in points, and a display may have one, two or more pixels for each. SnapLite counts in pixels, in a space of its
//! own that has all displays side by side: see [`lay_out`]. Everything that leaves this file is in that space.

use std::cell::RefCell;
use std::sync::mpsc::{self, Sender};
use std::thread::LocalKey;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AllocAnyThread, Message};
use objc2_app_kit::NSScreen;
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFNumberType, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGEvent, CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption, kCGColorSpaceSRGB, kCGNullWindowID,
    kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID,
};
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{
    CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSArray, NSError, NSNumber, NSString};
use objc2_screen_capture_kit::{SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration};
use snaplite_core::corners::Corners;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::overlay::{AppWindow, Monitor};
use snaplite_core::pixels::Bitmap;
use snaplite_core::strings;

use super::{event_loop, main_thread};
use crate::{error_log, trace};

/// How long macOS has for an answer.
const PATIENCE: Duration = Duration::from_secs(5);

/// One display as macOS has it and as SnapLite has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    pub id: u32,
    /// In points, from the top left corner of the main display.
    pub points: CGRect,
    /// The part without the menu bar and the Dock.
    work: CGRect,
    pub pixels: Rect,
    /// Pixels for each point.
    pub scale: f64,
}

impl Display {
    fn to_pixels(self, r: CGRect) -> Rect {
        let x = |x: f64| ((x - self.points.origin.x) * self.scale).round() as i32 + self.pixels.l;
        let y = |y: f64| ((y - self.points.origin.y) * self.scale).round() as i32 + self.pixels.t;
        Rect::new(x(r.origin.x), y(r.origin.y), x(r.origin.x + r.size.width), y(r.origin.y + r.size.height))
    }

    /// The part without the menu bar and the Dock.
    pub fn work_pixels(self) -> Rect {
        self.to_pixels(self.work)
    }

    pub fn to_points(self, r: Rect) -> CGRect {
        let at = |from: i32, start: i32, origin: f64| (from - start) as f64 / self.scale + origin;
        let origin = CGPoint::new(at(r.l, self.pixels.l, self.points.origin.x), at(r.t, self.pixels.t, self.points.origin.y));
        CGRect::new(origin, CGSize::new(r.width() as f64 / self.scale, r.height() as f64 / self.scale))
    }
}

/// All displays, the main one first.
#[derive(Clone, Debug, PartialEq)]
pub struct Displays(pub Vec<Display>);

impl Displays {
    /// As they are now.
    pub fn now() -> Self {
        let screens = NSScreen::screens(main_thread());
        // AppKit counts from the bottom left corner of the main display, everything else from its top left one. Only here and in
        // `to_app_kit` this makes a difference.
        let height = screens.firstObject().map_or(0.0, |main| main.frame().size.height);
        let turned = |r: CGRect| CGRect::new(CGPoint::new(r.origin.x, height - r.origin.y - r.size.height), r.size);
        let displays = screens.iter().map(|screen| {
            let id = screen.deviceDescription().objectForKey(&NSString::from_str("NSScreenNumber"));
            let id = id.and_then(|id| id.downcast::<NSNumber>().ok()).map_or(0, |id| id.unsignedIntValue());
            (id, turned(screen.frame()), turned(screen.visibleFrame()), screen.backingScaleFactor())
        });
        let displays: Vec<_> = displays.collect();
        let places = lay_out(&displays.iter().map(|d| (d.1, d.3)).collect::<Vec<_>>());
        let all = displays.into_iter().zip(places);
        Self(all.map(|((id, points, work, scale), pixels)| Display { id, points, work, pixels, scale }).collect())
    }

    /// The rectangle around all of them.
    pub fn bounds(&self) -> Rect {
        self.0.iter().fold(Rect::default(), |all, d| all.union(d.pixels))
    }

    /// In the coordinates of a picture of an area.
    pub fn monitors_in(&self, area: Rect) -> Vec<Monitor> {
        let moved = |r: Rect| r.offset(-area.l, -area.t);
        self.0.iter().map(|d| Monitor { bounds: moved(d.pixels), work: moved(d.to_pixels(d.work)), scale: d.scale as f32 }).collect()
    }

    /// The display with a point, or the nearest one.
    fn at(&self, p: CGPoint) -> Option<&Display> {
        let away = |d: &&Display| {
            let (min, max) = (d.points.origin, d.points.max());
            let beside = |v: f64, from: f64, to: f64| (from - v).max(v - to).max(0.0);
            // The edge at the end belongs to the next one already.
            let is_past = p.x == max.x || p.y == max.y;
            (beside(p.x, min.x, max.x).hypot(beside(p.y, min.y, max.y)), is_past)
        };
        self.0.iter().min_by(|a, b| away(a).partial_cmp(&away(b)).unwrap_or(std::cmp::Ordering::Equal))
    }

    /// The pixel at a point of macOS.
    pub fn pixel_at(&self, p: CGPoint) -> Point {
        let Some(d) = self.at(p) else { return Point::default() };
        let pixel = |v: f64, origin: f64, start: i32| ((v - origin) * d.scale).floor() as i32 + start;
        d.pixels.clamp(Point::new(pixel(p.x, d.points.origin.x, d.pixels.l), pixel(p.y, d.points.origin.y, d.pixels.t)))
    }

    /// All that is seen of an area that may reach over several displays.
    pub fn pixels_of(&self, r: CGRect) -> Rect {
        self.0.iter().fold(Rect::default(), |all, d| all.union(d.to_pixels(r).intersect(d.pixels)))
    }

    /// All of a window, also what is beyond the displays, and how many pixels it has for each point. `None` when it is on displays
    /// that do not fit together there.
    fn frame_of(&self, r: CGRect) -> Option<(Rect, f64)> {
        let d = self.with_most_of(self.pixels_of(r))?;
        let frame = d.to_pixels(r);
        (frame.intersect(self.bounds()) == self.pixels_of(r)).then_some((frame, d.scale))
    }

    /// The display that shows most of an area.
    pub fn with_most_of(&self, area: Rect) -> Option<&Display> {
        let shown = |d: &&Display| {
            let part = d.pixels.intersect(area);
            part.width() as i64 * part.height() as i64
        };
        self.0.iter().max_by_key(shown)
    }

    /// For windows of AppKit, which has its zero at the bottom.
    pub fn to_app_kit(&self, area: Rect) -> CGRect {
        let (Some(main), Some(d)) = (self.0.first(), self.with_most_of(area)) else { return CGRect::ZERO };
        let r = d.to_points(area);
        CGRect::new(CGPoint::new(r.origin.x, main.points.size.height - r.origin.y - r.size.height), r.size)
    }
}

/// Where displays are in the space of pixels: the first one at its zero, every other one at the edge where it touches in points, as
/// large as its own pixels. Each is its place in points and how many pixels it has for each of them.
fn lay_out(displays: &[(CGRect, f64)]) -> Vec<Rect> {
    let size = |i: usize| {
        let (r, scale) = displays[i];
        ((r.size.width * scale).round() as i32, (r.size.height * scale).round() as i32)
    };
    let mut places: Vec<Option<Rect>> = vec![None; displays.len()];
    for step in 0..displays.len() {
        // The nearest one to those that have a place. All of them touch, as macOS sees to that.
        let distance = |i: usize, k: usize| {
            let (a, b) = (displays[i].0, displays[k].0);
            let beside = (b.min().x - a.max().x).max(a.min().x - b.max().x);
            let above = (b.min().y - a.max().y).max(a.min().y - b.max().y);
            // Those that touch only at a corner come last: there is no edge to line up at.
            (beside.max(0.0) + above.max(0.0), beside.min(0.0) + above.min(0.0))
        };
        let open = (0..displays.len()).filter(|&i| places[i].is_none());
        let pairs = open.flat_map(|i| (0..displays.len()).filter(|&k| places[k].is_some()).map(move |k| (i, k)));
        let next = pairs.min_by(|&(i, k), &(j, l)| distance(i, k).partial_cmp(&distance(j, l)).unwrap_or(std::cmp::Ordering::Equal));
        let Some((i, k)) = next else {
            debug_assert_eq!(step, 0);
            let (w, h) = size(0);
            places[0] = Some(Rect::from_size(0, 0, w, h));
            continue;
        };
        let ((new, new_scale), (old, old_scale), at) = (displays[i], displays[k], places[k].unwrap_or_default());
        let (w, h) = size(i);
        // How far it begins after the other one, in pixels of that one, or before it, in its own.
        let along = |by: f64| (by * if by > 0.0 { old_scale } else { new_scale }).round() as i32;
        let (x, y) = (at.l + along(new.min().x - old.min().x), at.t + along(new.min().y - old.min().y));
        let (mut place, push): (Rect, fn(Rect, Rect) -> Rect) = if new.min().x >= old.max().x {
            (Rect::from_size(at.r, y, w, h), |r, other| r.offset(other.r - r.l, 0))
        } else if new.max().x <= old.min().x {
            (Rect::from_size(at.l - w, y, w, h), |r, other| r.offset(other.l - r.r, 0))
        } else if new.min().y >= old.max().y {
            (Rect::from_size(x, at.b, w, h), |r, other| r.offset(0, other.b - r.t))
        } else {
            (Rect::from_size(x, at.t - h, w, h), |r, other| r.offset(0, other.t - r.b))
        };
        // Different scales can bring two of them into each other's way, which must never happen.
        while let Some(other) = places.iter().flatten().find(|r| r.intersects(place)) {
            place = push(place, *other);
        }
        places[i] = Some(place);
    }
    places.into_iter().map(Option::unwrap_or_default).collect()
}

/// Where the mouse is.
pub fn mouse(displays: &Displays) -> Point {
    displays.pixel_at(CGEvent::location(CGEvent::new(None).as_deref()))
}

/// What macOS says of windows, from front to back. A number is only needed for a single one.
fn told_of(which: CGWindowListOption, id: u32) -> Vec<CFRetained<CFDictionary<CFString, CFType>>> {
    let Some(list) = CGWindowListCopyWindowInfo(which, id) else { return Vec::new() };
    // SAFETY: it is a list of dictionaries, whose keys are strings.
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter().collect()
}

/// Where a window is, in points.
fn place_of(window: &CFDictionary<CFString, CFType>) -> Option<CGRect> {
    let mut points = CGRect::ZERO;
    // SAFETY: the name is one of the system, and there is room for the answer.
    unsafe {
        let bounds = window.get(kCGWindowBounds)?.downcast::<CFDictionary>().ok()?;
        CGRectMakeWithDictionaryRepresentation(Some(&bounds), &mut points).then_some(points)
    }
}

/// The windows of all apps from front to back, in the coordinates of a picture of an area.
pub fn windows(displays: &Displays, area: Rect) -> Vec<AppWindow> {
    /// Above these are the Dock, the menu bar and what covers the whole screen.
    const DOCK: i64 = 20;
    const OPEN_MENU: i64 = 101;
    let all = told_of(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements, kCGNullWindowID);
    let seen = all.iter().filter_map(|window| {
        // SAFETY: the names are those of the system.
        let (layer, alpha, id) =
            unsafe { (number(window, kCGWindowLayer) as i64, number(window, kCGWindowAlpha), number(window, kCGWindowNumber)) };
        if LEFT_OUT.with_borrow(|left_out| left_out.contains(&(id as u32))) {
            return None;
        }
        let bounds = displays.pixels_of(place_of(window)?).offset(-area.l, -area.t);
        let is_of_app = (0..DOCK).contains(&layer) || layer == OPEN_MENU;
        let is_seen = alpha > 0.0 && bounds.width() >= 8 && bounds.height() >= 8;
        (is_of_app && is_seen).then_some(AppWindow { handle: id as isize, bounds })
    });
    seen.collect()
}

/// The process that a window belongs to, and where the window is, in points.
pub fn owner_of(window: AppWindow) -> Option<(i32, CGRect)> {
    let all = told_of(CGWindowListOption::OptionIncludingWindow, window.handle as u32);
    let window = all.first()?;
    // SAFETY: the name is one of the system.
    Some((unsafe { number(window, kCGWindowOwnerPID) } as i32, place_of(window)?))
}

/// The numbers of the windows of SnapLite that are on the screen now, such as the menu of its icon.
pub fn own_windows() -> Vec<u32> {
    let own = std::process::id() as f64;
    let all = told_of(CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID);
    // SAFETY: the names are those of the system.
    let (owner, id) = unsafe { (kCGWindowOwnerPID, kCGWindowNumber) };
    all.iter().filter(|w| number(w, owner) == own).map(|w| number(w, id) as u32).collect()
}

/// Whether macOS shows none of these windows any more: once a menu has faded out, it is not in a picture.
pub fn are_gone(windows: &[u32]) -> bool {
    windows.is_empty() || {
        let all = told_of(CGWindowListOption::OptionOnScreenOnly, kCGNullWindowID);
        // SAFETY: the name is one of the system.
        let id = unsafe { kCGWindowNumber };
        !all.iter().any(|w| windows.contains(&(number(w, id) as u32)))
    }
}

fn number(window: &CFDictionary<CFString, CFType>, name: &CFString) -> f64 {
    let mut value = 0f64;
    if let Some(number) = window.get(name).and_then(|n| n.downcast::<CFNumber>().ok()) {
        // SAFETY: there is room for a number of this kind.
        unsafe { number.value(CFNumberType::Float64Type, (&raw mut value).cast()) };
    }
    value
}

// ---- pictures

/// Something of ScreenCaptureKit on its way from one thread to another. Its objects belong to no thread.
struct Sent<T>(T);

// SAFETY: only used for objects that never change and can be used on every thread, as Apple says of ScreenCaptureKit; and for
// pictures, which only one thread has at a time.
unsafe impl<T> Send for Sent<T> {}

/// Filters that let everything through, one for each display. Asking for them takes longer than the picture itself, so they are
/// kept for as long as the displays stay the same.
struct Ready {
    displays: Displays,
    filters: Vec<Retained<SCContentFilter>>,
    /// The windows that the filters leave out.
    left_out: Vec<u32>,
}

thread_local! {
    static READY: RefCell<Option<Ready>> = const { RefCell::new(None) };
    /// The same without the menu of the icon, made while it is open: then a picture can be taken while it still fades out.
    static WITHOUT_MENU: RefCell<Option<Ready>> = const { RefCell::new(None) };
    /// Windows of SnapLite that are on their way out: left out of the next picture and of its windows.
    static LEFT_OUT: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn reason(error: *mut NSError) -> String {
    // SAFETY: it is null or an error that lives as long as this call.
    unsafe { error.as_ref() }.map_or_else(|| "no answer".into(), |e| e.localizedDescription().to_string())
}

/// Asks what there is to see. The answer comes on another thread.
fn ask(answer: impl Fn(Result<Sent<Retained<SCShareableContent>>, String>) + 'static) {
    let block = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
        // SAFETY: it is null or lives as long as this call.
        answer(unsafe { content.as_ref() }.map(|c| Sent(c.retain())).ok_or_else(|| reason(error)));
    });
    // SAFETY: the block takes what macOS hands over.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &block);
    }
}

/// What there is to see: displays, apps and windows.
pub fn content() -> Result<Retained<SCShareableContent>, String> {
    let (sender, answer) = mpsc::channel();
    ask(move |content| _ = sender.send(content));
    answer.recv_timeout(PATIENCE).map_err(|e| e.to_string())?.map(|content| content.0)
}

pub fn display_in(content: &SCShareableContent, id: u32) -> Option<Retained<SCDisplay>> {
    // SAFETY: only reads.
    unsafe { content.displays().iter().find(|d| d.displayID() == id) }
}

impl Ready {
    /// `left_out` are numbers of windows; those that are not in `content` stay in the picture.
    fn new(displays: Displays, content: &SCShareableContent, left_out: &[u32]) -> Option<Self> {
        // SAFETY: only reads.
        let windows: Vec<_> = unsafe { content.windows().iter().filter(|w| left_out.contains(&w.windowID())).collect() };
        // SAFETY: as above.
        let left_out = windows.iter().map(|w| unsafe { w.windowID() }).collect();
        let windows = NSArray::from_retained_slice(&windows);
        let filter = |display: &Display| {
            let shown = display_in(content, display.id)?;
            // SAFETY: the windows and the display come from the same answer.
            Some(unsafe { SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &shown, &windows) })
        };
        let filters: Option<Vec<_>> = displays.0.iter().map(filter).collect();
        Some(Self { filters: filters?, displays, left_out })
    }
}

/// Gets ready for the next picture without waiting for it. macOS may have forgotten what it said long ago, or after sleep.
pub fn prepare() {
    ask(|content| {
        let Ok(content) = content else { return };
        event_loop::post(move || {
            let content = content; // all of it, not only what is inside
            READY.set(Ready::new(Displays::now(), &content.0, &[]));
        });
    });
}

/// The same, for a picture without these windows of SnapLite, which are on the screen now: those of an open menu.
pub fn prepare_without(menu: Vec<u32>) {
    ask(move |content| {
        let Ok(content) = content else { return };
        let menu = menu.clone();
        event_loop::post(move || {
            let content = content;
            WITHOUT_MENU.set(Ready::new(Displays::now(), &content.0, &menu));
        });
    });
}

/// Whether the next picture can leave out these windows, then does so; also the list of windows does. False when it is not ready
/// for that, or the displays are other ones. An empty list is always left out.
pub fn leave_out(windows: Vec<u32>) -> bool {
    let is_ready = windows.is_empty()
        || WITHOUT_MENU
            .with_borrow(|w| w.as_ref().is_some_and(|w| windows.iter().all(|id| w.left_out.contains(id)) && w.displays == Displays::now()));
    LEFT_OUT.set(if is_ready { windows } else { Vec::new() });
    is_ready
}

/// What `leave_out` said is over: everything is in the pictures again.
pub fn leave_nothing_out() {
    LEFT_OUT.set(Vec::new());
    WITHOUT_MENU.set(None);
}

/// A picture of all displays, in the area around them.
pub fn capture(displays: &Displays, with_pointer: bool) -> Result<Bitmap, String> {
    let (image, mut rest) = capture_first(displays, with_pointer, None)?;
    rest.finish();
    Ok(image)
}

/// The same, but only the display `first` is in it when this returns: macOS takes one display after the other, each in 40 to 90 ms,
/// and the overlay can be shown on the display with the mouse meanwhile. The others come in `Rest`; `then` is called on the main
/// thread whenever one of them has come.
pub fn capture_first(displays: &Displays, with_pointer: bool, first: Option<(usize, fn())>) -> Result<(Bitmap, Rest), String> {
    let left_out = LEFT_OUT.with_borrow(Clone::clone);
    let ready = if left_out.is_empty() { &READY } else { &WITHOUT_MENU };
    let is_ready = ready.with_borrow(|r| r.as_ref().is_some_and(|r| r.displays == *displays));
    if is_ready && let Ok(image) = take_picture(ready, with_pointer, first) {
        return Ok(image);
    }
    trace::mark("asking anew");
    // Anew: the displays may have changed, or macOS has forgotten what it said before.
    let failed = |why: String| {
        error_log::log(&format!("picture of the screen: {why}"));
        strings::screen_unreadable().to_owned()
    };
    let new = Ready::new(displays.clone(), &*content().map_err(failed)?, &left_out);
    ready.set(Some(new.ok_or("a display is missing").map_err(|why| failed(why.into()))?));
    take_picture(ready, with_pointer, first).map_err(failed)
}

type Taken = Result<Sent<CFRetained<CMSampleBuffer>>, String>;

/// The displays of a picture that are still to come, and where they go. Only for the main thread, while the picture lives.
pub struct Rest {
    /// The pixels of the picture, which the overlay owns by then.
    start: *mut u32,
    width: i32,
    height: i32,
    /// The number of the display, its place in the picture, and its answer.
    waiting: Vec<(usize, Rect, mpsc::Receiver<Taken>)>,
}

impl Rest {
    fn none() -> Self {
        Self { start: std::ptr::null_mut(), width: 0, height: 0, waiting: Vec::new() }
    }

    /// Whether the picture of this display is still to come.
    pub fn waits_for(&self, display: usize) -> bool {
        self.waiting.iter().any(|w| w.0 == display)
    }

    /// Puts what has come into the picture. Returns the numbers of those displays.
    pub fn take_arrived(&mut self) -> Vec<usize> {
        self.take(|answer| answer.try_recv().ok())
    }

    /// Waits for all of them, as a picture that is saved or copied has to be whole.
    pub fn finish(&mut self) -> Vec<usize> {
        self.take(|answer| Some(answer.recv_timeout(PATIENCE).unwrap_or_else(|e| Err(e.to_string()))))
    }

    fn take(&mut self, answer: impl Fn(&mpsc::Receiver<Taken>) -> Option<Taken>) -> Vec<usize> {
        let mut done = Vec::new();
        for (number, place, picture) in std::mem::take(&mut self.waiting) {
            let Some(picture) = answer(&picture) else {
                self.waiting.push((number, place, picture));
                continue;
            };
            // SAFETY: the overlay that owns these pixels outlives this, and holds no part of them while the main thread is here.
            let mut image = unsafe { Bitmap::from_system(self.start, self.width, self.height, Box::new(())) };
            // A display that cannot be had stays black; the others are still of use.
            if let Err(why) = picture.and_then(|p| copy(&p.0, place, &mut image).ok_or("an empty picture".into())) {
                error_log::log(&format!("picture of a display: {why}"));
            }
            done.push(number);
        }
        done
    }
}

fn take_picture(
    ready: &'static LocalKey<RefCell<Option<Ready>>>,
    with_pointer: bool,
    first: Option<(usize, fn())>,
) -> Result<(Bitmap, Rest), String> {
    ready.with_borrow(|ready| {
        let Ready { displays, filters, .. } = ready.as_ref().ok_or("not ready")?;
        let area = displays.bounds();
        let place = |d: &Display| d.pixels.offset(-area.l, -area.t);
        let ask = |i: usize, then: Option<fn()>| {
            let (sender, answer) = mpsc::channel();
            start_picture(&displays.0[i], displays.0[i].pixels, &filters[i], with_pointer, sender, then);
            (i, place(&displays.0[i]), answer)
        };
        let (mut image, start) = large_bitmap(area.width(), area.height());
        let first = first.filter(|f| displays.0.len() > 1 && f.0 < displays.0.len() && !start.is_null());
        let Some((first, then)) = first else {
            // All at once, so that a window on two displays fits together as well as macOS allows.
            let answers: Vec<_> = (0..displays.0.len()).map(|i| ask(i, None)).collect();
            for (_, place, answer) in answers {
                let picture = answer.recv_timeout(PATIENCE).map_err(|e| e.to_string())??;
                copy(&picture.0, place, &mut image).ok_or("an empty picture")?;
            }
            return Ok((image, Rest::none()));
        };
        let (_, place, answer) = ask(first, None);
        let picture = answer.recv_timeout(PATIENCE).map_err(|e| e.to_string())??;
        copy(&picture.0, place, &mut image).ok_or("an empty picture")?;
        trace::mark("the display with the mouse");
        // Only now: macOS would take them before the first one anyway.
        let waiting = (0..displays.0.len()).filter(|&i| i != first).map(|i| ask(i, Some(then))).collect();
        Ok((image, Rest { start, width: area.width(), height: area.height(), waiting }))
    })
}

/// A black one, in memory that goes back to macOS as soon as it is dropped. `malloc` keeps what was freed last, whatever its size.
/// Also where its pixels begin, or null for memory of `malloc`.
fn large_bitmap(width: i32, height: i32) -> (Bitmap, *mut u32) {
    struct Pages(*mut libc::c_void, usize);
    impl Drop for Pages {
        fn drop(&mut self) {
            // SAFETY: these are the pages from below, and nobody uses them any more.
            unsafe { libc::munmap(self.0, self.1) };
        }
    }
    let bytes = width as usize * height as usize * 4;
    // SAFETY: new pages, wherever there is room for them. They are zero at first, and belong to the picture alone.
    unsafe {
        let how = (libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANON);
        let start = libc::mmap(std::ptr::null_mut(), bytes, how.0, how.1, -1, 0);
        if start == libc::MAP_FAILED {
            return (Bitmap::new(width, height), std::ptr::null_mut());
        }
        (Bitmap::from_system(start.cast(), width, height, Box::new(Pages(start, bytes))), start.cast())
    }
}

/// Of an area of a display, in pixels.
/// `then` is called on the main thread once it has come.
fn start_picture(display: &Display, area: Rect, filter: &SCContentFilter, with_pointer: bool, to: Sender<Taken>, then: Option<fn()>) {
    let done = RcBlock::new(move |picture: *mut CMSampleBuffer, error: *mut NSError| {
        // SAFETY: it is null or lives as long as this call.
        let picture = unsafe { picture.as_ref() }.map(|p| Sent(p.retain().into())).ok_or_else(|| reason(error));
        let _ = to.send(picture);
        if let Some(then) = then {
            event_loop::post(then);
        }
    });
    // SAFETY: all values are of the kinds that macOS wants.
    unsafe {
        let how = SCStreamConfiguration::new();
        if area != display.pixels {
            // In points, from the top left corner of the display.
            let mut part = display.to_points(area);
            part.origin.x -= display.points.origin.x;
            part.origin.y -= display.points.origin.y;
            how.setSourceRect(part);
        }
        how.setWidth(area.width() as usize);
        how.setHeight(area.height() as usize);
        how.setPixelFormat(kCVPixelFormatType_32BGRA);
        how.setColorSpaceName(kCGColorSpaceSRGB);
        how.setShowsCursor(with_pointer);
        SCScreenshotManager::captureSampleBufferWithFilter_configuration_completionHandler(filter, &how, Some(&done));
    }
}

/// Which corners a window has in a picture of an area: macOS is asked for a picture of the window alone, whose alpha tells. That
/// takes about a tenth of a second, so the answer comes later, or never. `None` when the window is not where it was.
pub fn corners_of(window: AppWindow, displays: &Displays, area: Rect) -> Option<mpsc::Receiver<Corners>> {
    /// No window of macOS has larger ones, in points.
    const MOST: f64 = 40.0;
    let id = window.handle as u32;
    let place = place_of(&*told_of(CGWindowListOption::OptionIncludingWindow, id).into_iter().next()?)?;
    let (frame, scale) = displays.frame_of(place)?;
    if displays.pixels_of(place).offset(-area.l, -area.t) != window.bounds {
        return None;
    }
    let (frame, most) = (frame.offset(-area.l, -area.t), (MOST * scale) as i32);
    let (sender, answer) = mpsc::channel();
    ask(move |content| {
        let Ok(content) = content else { return };
        let sender = sender.clone();
        let done = RcBlock::new(move |picture: *mut CMSampleBuffer, _: *mut NSError| {
            // SAFETY: it is null or lives as long as this call.
            let Some(picture) = (unsafe { picture.as_ref() }) else { return };
            let (mut alone, _) = large_bitmap(frame.width(), frame.height());
            let all = alone.bounds();
            if copy(picture, all, &mut alone).is_some() {
                let _ = sender.send(Corners::of_window(frame, &alone, most));
            }
        });
        // SAFETY: all values are of the kinds that macOS wants.
        unsafe {
            let Some(window) = content.0.windows().iter().find(|w| w.windowID() == id) else { return };
            let filter = SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window);
            let how = SCStreamConfiguration::new();
            how.setWidth(frame.width() as usize);
            how.setHeight(frame.height() as usize);
            how.setPixelFormat(kCVPixelFormatType_32BGRA);
            how.setShowsCursor(false);
            how.setIgnoreShadowsSingleWindow(true);
            SCScreenshotManager::captureSampleBufferWithFilter_configuration_completionHandler(&filter, &how, Some(&done));
        }
    });
    Some(answer)
}

/// Looks at a part of one display again and again.
pub struct Watch {
    display: Display,
    filter: Retained<SCContentFilter>,
    /// In pixels, on that display.
    area: Rect,
}

impl Watch {
    /// `left_out` are the numbers of windows that must not be in the pictures. They have to be on the screen already.
    pub fn new(display: Display, area: Rect, left_out: &[isize]) -> Result<Self, String> {
        let content = content()?;
        let shown = display_in(&content, display.id).ok_or("a display is missing")?;
        // SAFETY: the windows and the display come from the same answer.
        let filter = unsafe {
            let windows: Vec<_> = content.windows().iter().filter(|w| left_out.contains(&(w.windowID() as isize))).collect();
            SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &shown, &NSArray::from_retained_slice(&windows))
        };
        Ok(Self { display, filter, area: area.intersect(display.pixels) })
    }

    pub fn take(&self) -> Result<Bitmap, String> {
        let (sender, answer) = mpsc::channel();
        start_picture(&self.display, self.area, &self.filter, false, sender, None);
        let picture = answer.recv_timeout(PATIENCE).map_err(|e| e.to_string())??;
        let (mut image, _) = large_bitmap(self.area.width(), self.area.height());
        let all = image.bounds();
        copy(&picture.0, all, &mut image).ok_or("an empty picture")?;
        Ok(image)
    }
}

/// Puts a picture in its place. `None` if it has no pixels.
fn copy(picture: &CMSampleBuffer, place: Rect, to: &mut Bitmap) -> Option<()> {
    // SAFETY: the pixels are only read while they are locked, and no more of them than there are.
    unsafe {
        let pixels = picture.image_buffer()?;
        if CVPixelBufferLockBaseAddress(&pixels, CVPixelBufferLockFlags::ReadOnly) != 0 {
            return None;
        }
        let start = CVPixelBufferGetBaseAddress(&pixels).cast::<u8>();
        let (width, height) = (CVPixelBufferGetWidth(&pixels) as i32, CVPixelBufferGetHeight(&pixels) as i32);
        let (width, height) = (width.min(place.width()), height.min(place.height()));
        // Rows are longer than the picture is wide.
        let row_length = CVPixelBufferGetBytesPerRow(&pixels);
        let mut surface = to.surface();
        if !start.is_null() {
            for y in 0..height {
                let row = std::slice::from_raw_parts(start.add(y as usize * row_length).cast::<u32>(), width as usize);
                surface.row(place.l, place.t + y, width).copy_from_slice(row);
            }
        }
        CVPixelBufferUnlockBaseAddress(&pixels, CVPixelBufferLockFlags::ReadOnly);
        (!start.is_null()).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(x: f64, y: f64, w: f64, h: f64) -> CGRect {
        CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
    }

    fn displays(all: &[(CGRect, f64)]) -> Displays {
        let places = lay_out(all);
        Displays(all.iter().zip(places).map(|(&(points, scale), pixels)| Display { id: 0, points, work: points, pixels, scale }).collect())
    }

    #[test]
    fn displays_keep_all_their_pixels_and_lie_at_the_edge_where_they_touch() {
        let retina = (points(0.0, 0.0, 1512.0, 982.0), 2.0);
        assert_eq!(lay_out(&[retina]), [Rect::new(0, 0, 3024, 1964)]);
        // To the right with one pixel for each point, 100 points lower.
        let right = (points(1512.0, 100.0, 1920.0, 1080.0), 1.0);
        assert_eq!(lay_out(&[retina, right])[1], Rect::from_size(3024, 200, 1920, 1080));
        // Above and to the left; it begins 200 points before the main one.
        let above = (points(-200.0, -1080.0, 1920.0, 1080.0), 1.0);
        assert_eq!(lay_out(&[retina, above])[1], Rect::from_size(-200, -1080, 1920, 1080));
        let left = (points(-1920.0, -98.0, 1920.0, 1080.0), 2.0);
        assert_eq!(lay_out(&[retina, left])[1], Rect::from_size(-3840, -196, 3840, 2160));
    }

    #[test]
    fn displays_never_cover_each_other_whatever_their_scales_are() {
        let sizes = [(1512.0, 982.0, 2.0), (1920.0, 1080.0, 1.0), (1280.0, 800.0, 3.0)];
        for (i, a) in sizes.iter().enumerate() {
            for b in sizes {
                for shift in [-900.0, -100.0, 0.0, 300.0] {
                    // One to the right of the first, one below both, and one that touches only the second.
                    let first = points(0.0, 0.0, a.0, a.1);
                    let second = points(a.0, shift, b.0, b.1);
                    let third = points(shift, (shift + b.1).max(a.1), 1000.0, 700.0);
                    let fourth = points(a.0 + b.0, shift, a.0, a.1);
                    let all = lay_out(&[(first, a.2), (second, b.2), (third, 1.0), (fourth, sizes[(i + 1) % 3].2)]);
                    assert_eq!((all[0].l, all[0].t), (0, 0));
                    for (k, r) in all.iter().enumerate() {
                        assert!(!r.is_empty() && all[..k].iter().all(|other| !other.intersects(*r)), "{all:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_mouse_is_on_the_pixel_that_it_points_at() {
        let all = displays(&[(points(0.0, 0.0, 1512.0, 982.0), 2.0), (points(1512.0, 0.0, 1920.0, 1080.0), 1.0)]);
        for ((x, y), pixel) in [
            ((0.0, 0.0), (0, 0)),
            ((10.5, 20.25), (21, 40)),
            ((1511.9, 981.9), (3023, 1963)),
            ((1512.0, 5.0), (3024, 5)), // where the next display begins
            ((3431.9, 1079.0), (3024 + 1919, 1079)),
            ((3432.0, 1080.0), (3024 + 1919, 1079)), // the mouse at the last edge
            ((700.0, 982.0), (1400, 1963)),
            ((700.0, 1200.0), (1400, 1963)), // below the first one, which is the nearest
            ((3000.0, 5000.0), (3024 + 1488, 1079)),
        ] {
            assert_eq!(all.pixel_at(CGPoint::new(x, y)), Point::new(pixel.0, pixel.1), "{x} {y}");
        }
    }

    #[test]
    fn what_becomes_points_comes_back_as_the_same_pixels() {
        let all = displays(&[(points(0.0, 0.0, 1512.0, 982.0), 2.0), (points(-1920.0, 40.0, 1920.0, 1080.0), 1.0)]);
        for area in [Rect::new(11, 13, 301, 500), Rect::new(-1900, 100, -5, 300)] {
            let d = all.with_most_of(area).unwrap();
            assert_eq!(all.pixels_of(d.to_points(area)), area);
        }
        // AppKit has its zero at the bottom of the main display.
        assert_eq!(all.to_app_kit(Rect::new(0, 0, 3024, 1964)), points(0.0, 0.0, 1512.0, 982.0));
        assert_eq!(all.to_app_kit(Rect::new(0, 0, 20, 10)), points(0.0, 977.0, 10.0, 5.0));
    }

    #[test]
    fn a_window_beyond_the_edge_has_its_whole_frame() {
        let all = displays(&[(points(0.0, 0.0, 1000.0, 800.0), 2.0), (points(1000.0, 0.0, 1000.0, 800.0), 1.0)]);
        assert_eq!(all.frame_of(points(-50.0, 700.0, 200.0, 300.0)), Some((Rect::new(-100, 1400, 300, 2000), 2.0)));
        assert_eq!(all.frame_of(points(900.0, 100.0, 300.0, 200.0)), None, "it has two scales");
    }

    #[test]
    fn a_window_on_two_displays_is_seen_on_both() {
        let all = displays(&[(points(0.0, 0.0, 1000.0, 800.0), 2.0), (points(1000.0, 0.0, 1000.0, 800.0), 1.0)]);
        assert_eq!(all.pixels_of(points(900.0, 100.0, 300.0, 200.0)), Rect::new(1800, 100, 2200, 600));
        assert!(all.pixels_of(points(3000.0, 0.0, 10.0, 10.0)).is_empty());
    }
}
