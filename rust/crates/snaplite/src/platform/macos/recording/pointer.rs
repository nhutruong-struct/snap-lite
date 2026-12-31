//! Follows the mouse pointer for the video: where it is, every 4 ms on a thread of its own, and what it looks like.
//!
//! ScreenCaptureKit puts the pointer into a picture where it was when the display showed that picture, and sends one only when
//! something changed. Taken at 60 frames a second from a display with 120 pictures a second, whose times vary a little, a frame
//! showed now the picture before and now the one after, and the pointer jumped by half a step or one and a half; a mouse that tells
//! its place 125 times a second changes the step by half whenever it tells it once more between two frames. So the pictures come
//! without the pointer, and SnapLite paints it into every frame at the place where it was at the moment of the picture under it,
//! as on Windows ([`PointerPath`]).

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSCursor, NSGraphicsContext, NSImage};
use objc2_core_foundation::{CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGEvent, CGImageAlphaInfo, CGImageByteOrderInfo};
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::frame;
use snaplite_core::recording::plan::VideoPlan;
use snaplite_core::recording::pointer_path::{PointerPath, Timing};

use super::super::now;
use super::super::screen::Displays;
use crate::trace;

/// How often the place is read.
const INTERVAL: Duration = Duration::from_millis(4);
/// How often what it looks like is asked for while it moves, and while it rests. Each question costs about 0.3 ms, because macOS
/// makes all sizes of the picture anew for it; most changes come while it moves over something.
const LOOK_MOVING: i64 = SECOND / 40;
const LOOK_RESTING: i64 = SECOND / 10;
/// Looks that are remembered. The way of the pointer names them for two seconds back.
const LOOKS: usize = 64;
/// The largest picture of a pointer, across and down, so that nothing strange takes much memory.
const MOST_PIXELS: f64 = 512.0;

/// A look of the pointer, by its number among the [`Looks`].
pub type Look = u32;

/// What a pointer looks like in the video.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub width: i32,
    pub height: i32,
    /// The point of it that is where the mouse is, in pixels of the video.
    pub hotspot: Point,
    /// With premultiplied alpha.
    pub pixels: Vec<u32>,
}

/// Every look that was seen, each once.
#[derive(Default)]
pub struct Looks(Mutex<(Vec<Arc<Shape>>, usize)>);

impl Looks {
    pub fn get(&self, look: Look) -> Option<Arc<Shape>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).0.get(look as usize % LOOKS).cloned()
    }

    /// Its number, the same as before if it was seen before.
    pub fn add(&self, shape: Shape) -> Look {
        let mut looks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (all, count) = &mut *looks;
        if let Some(known) = all.iter().position(|s| **s == shape) {
            return known as Look;
        }
        let index = *count % LOOKS;
        *count += 1;
        if index < all.len() {
            all[index] = Arc::new(shape);
        } else {
            all.push(Arc::new(shape));
        }
        index as Look
    }
}

/// The way of the pointer and its looks, for the thread that records.
pub struct Pointer {
    pub path: PointerPath<Look>,
    pub looks: Looks,
}

impl Pointer {
    /// Where it goes in the frame whose picture the display showed at a moment, and what it looks like; `None` when it is not in
    /// it.
    pub fn in_frame(&self, plan: VideoPlan, moment: i64) -> Option<(Rect, Look, Arc<Shape>)> {
        // Where it was at that moment, as late as the picture.
        let (at, look) = self.path.at(moment + self.path.timing().delay())?;
        let shape = self.looks.get(look)?;
        let place = frame::shape_rect(plan, at, shape.hotspot, (shape.width, shape.height));
        place.intersects(Rect::new(0, 0, plan.width, plan.height)).then_some((place, look, shape))
    }
}

pub struct PointerWatch {
    pub pointer: Arc<Pointer>,
    is_over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl PointerWatch {
    /// `pixels` is how many pixels of the video a point of the display has. `None` when macOS does not tell what the pointer looks
    /// like: then ScreenCaptureKit has to put it in.
    pub fn new(displays: Displays, pixels: f64) -> Option<Self> {
        let pixels = pixels * cursor_size();
        let first = shape_now(pixels)?;
        let pointer = Arc::new(Pointer { path: PointerPath::new(Timing::LOCAL), looks: Looks::default() });
        let is_over = Arc::new(AtomicBool::new(false));
        let (its_pointer, its_over) = (pointer.clone(), is_over.clone());
        let follow = move || {
            be_on_time();
            let look = first.map(|s| its_pointer.looks.add(s));
            let typing = Typing { key: now(), hides: false };
            let mut watch = Watch { displays, pixels, look, asked: now(), moved: now(), at: None, typing };
            while !its_over.load(Ordering::Relaxed) {
                watch.look_at(&its_pointer);
                thread::sleep(INTERVAL);
            }
        };
        let thread = thread::Builder::new().name("Pointer".into()).stack_size(256 * 1024).spawn(follow).ok()?;
        trace::mark(&format!("the pointer is painted, {pixels} pixels a point"));
        Some(Self { pointer, is_over, thread: Some(thread) })
    }
}

impl Drop for PointerWatch {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Watch {
    displays: Displays,
    pixels: f64,
    /// `None` while it shows nothing.
    look: Option<Look>,
    /// When the look was asked for, and the place last changed.
    asked: i64,
    moved: i64,
    at: Option<Point>,
    typing: Typing,
}

impl Watch {
    fn look_at(&mut self, pointer: &Pointer) {
        let moment = now();
        // A new event without a source only tells where the mouse is.
        let Some(at) = CGEvent::new(None).map(|e| self.displays.pixel_at(CGEvent::location(Some(&e)))) else { return };
        if self.at.replace(at) != Some(at) {
            self.moved = moment;
        }
        let wait = if moment - self.moved < LOOK_RESTING { LOOK_MOVING } else { LOOK_RESTING };
        if moment - self.asked >= wait {
            self.asked = moment;
            if let Some(shape) = shape_now(self.pixels) {
                self.look = shape.map(|s| pointer.looks.add(s));
            }
        }
        let is_hidden = self.typing.hides_pointer(last_key(moment), is_text_key, || last_mouse(moment));
        let look = self.look.filter(|_| !is_hidden);
        pointer.path.add(moment, at, look);
    }
}

/// What the pointer looks like now: `Some(None)` when it is a picture without anything in it, `None` when macOS does not say.
fn shape_now(pixels: f64) -> Option<Option<Shape>> {
    // It is the only way to learn what an app has made of the pointer. Should a later macOS give nothing back, the pointer is left
    // to ScreenCaptureKit again.
    // The thread that asks has no event loop, which would let go of what AppKit makes on the way: some 600 KB for each question.
    autoreleasepool(|_| {
        #[allow(deprecated)]
        let cursor = NSCursor::currentSystemCursor()?;
        Some(shape_of(&cursor.image(), cursor.hotSpot(), pixels))
    })
}

/// `pixels` for each point of the picture.
fn shape_of(image: &NSImage, hotspot: CGPoint, pixels: f64) -> Option<Shape> {
    let size = image.size();
    let (width, height) = ((size.width * pixels).round().min(MOST_PIXELS), (size.height * pixels).round().min(MOST_PIXELS));
    if width < 1.0 || height < 1.0 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    let mut shape = vec![0u32; w * h];
    // SAFETY: the context paints into the pixels, which are as large as it is told and outlive it.
    unsafe {
        let how = CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::PremultipliedFirst.0;
        let space = super::super::picture::color_space();
        let context = CGBitmapContextCreate(shape.as_mut_ptr().cast(), w, h, 8, w * 4, space.as_deref(), how)?;
        let drawing = NSGraphicsContext::graphicsContextWithCGContext_flipped(&context, false);
        let before = NSGraphicsContext::currentContext();
        NSGraphicsContext::setCurrentContext(Some(&drawing));
        image.drawInRect(CGRect::new(CGPoint::ZERO, CGSize::new(width, height)));
        NSGraphicsContext::setCurrentContext(before.as_deref());
    }
    let hotspot = Point::new((hotspot.x * width / size.width).round() as i32, (hotspot.y * height / size.height).round() as i32);
    shape.iter().any(|&p| p != 0).then_some(Shape { width: w as i32, height: h as i32, hotspot, pixels: shape })
}

/// How much larger the user has made the pointer in the settings for accessibility, 1 to 4.
fn cursor_size() -> f64 {
    unsafe extern "C" {
        fn CFPreferencesCopyAppValue(key: &CFString, application: &CFString) -> *mut c_void;
    }
    let (key, domain) = (CFString::from_static_str("mouseDriverCursorSize"), CFString::from_static_str("com.apple.universalaccess"));
    // SAFETY: the answer is null or made for whoever asked.
    let value = unsafe { NonNull::new(CFPreferencesCopyAppValue(&key, &domain)).map(|v| CFRetained::<CFType>::from_raw(v.cast())) };
    let size = value.and_then(|v| v.downcast::<CFNumber>().ok()).and_then(|n| n.as_f64());
    size.filter(|s| s.is_finite()).map_or(1.0, |s| s.clamp(1.0, 4.0))
}

/// While the user types, apps hide the pointer until the mouse moves, and ScreenCaptureKit leaves it out then. macOS does not tell
/// other apps whether it is hidden, but it does tell when the keyboard and the mouse were used last, and which keys are down.
struct Typing {
    /// When the last key that is known went down. Those before the recording, such as the one that began it, do not count.
    key: i64,
    hides: bool,
}

impl Typing {
    /// `key` and `mouse` are when each was used last. What is not needed is not asked for: this runs 250 times a second.
    fn hides_pointer(&mut self, key: i64, is_text: impl FnOnce() -> bool, mouse: impl FnOnce() -> i64) -> bool {
        // The time is counted back from now, so that of the same key differs a little each time.
        if key > self.key + SECOND / 500 {
            self.key = key;
            self.hides = is_text();
        }
        if self.hides && mouse() > self.key {
            self.hides = false;
        }
        self.hides
    }
}

/// Events of all sources: of the hardware, and those made by programs.
const ALL_SOURCES: i32 = 0;

unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(source: i32, kind: u32) -> f64;
    fn CGEventSourceFlagsState(source: i32) -> u64;
    fn CGEventSourceKeyState(source: i32, key: u16) -> bool;
}

fn last_of(kind: u32, now: i64) -> i64 {
    // SAFETY: only asks.
    now - (unsafe { CGEventSourceSecondsSinceLastEventType(ALL_SOURCES, kind) } * SECOND as f64) as i64
}

fn last_key(now: i64) -> i64 {
    const KEY_DOWN: u32 = 10;
    last_of(KEY_DOWN, now)
}

fn last_mouse(now: i64) -> i64 {
    // Moved, dragged with each button, and pressed.
    [5, 6, 7, 27, 1, 3, 25].map(|kind| last_of(kind, now)).into_iter().max().unwrap_or_default()
}

/// Whether the key that is down now writes: not a shortcut, and not one that turns the pages of a talk.
fn is_text_key() -> bool {
    const COMMAND_OR_CONTROL: u64 = 0x10_0000 | 0x4_0000;
    // Esc, Home, Page Up, End, Page Down and the arrows, then F1 to F12.
    const OTHERS: [u16; 21] = [53, 115, 116, 119, 121, 123, 124, 125, 126, 122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
    // SAFETY: only asks.
    unsafe {
        CGEventSourceFlagsState(ALL_SOURCES) & COMMAND_OR_CONTROL == 0 && !OTHERS.iter().any(|&key| CGEventSourceKeyState(ALL_SOURCES, key))
    }
}

/// The places have to be read on time, also while the processor is busy.
fn be_on_time() {
    const USER_INTERACTIVE: u32 = 0x21;
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }
    // SAFETY: this only concerns the thread that calls it.
    unsafe { pthread_set_qos_class_self_np(USER_INTERACTIVE, 0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(hotspot: i32) -> Shape {
        Shape { width: 2, height: 1, hotspot: Point::new(hotspot, 0), pixels: vec![0xFF00_0000, 0] }
    }

    const MS: i64 = SECOND / 1000;

    #[test]
    fn the_pointer_is_where_it_was_at_the_moment_of_the_picture() {
        // 640 × 360 pixels of the screen at 3 pixels of the video each, a hand that moves a pixel every 4 ms.
        let plan = VideoPlan { source: Rect::from_size(1000, 500, 640, 360), width: 1920, height: 1080 };
        let pointer = Pointer { path: PointerPath::new(Timing::LOCAL), looks: Looks::default() };
        let (arrow, hand) = (pointer.looks.add(shape(1)), pointer.looks.add(Shape { width: 3, ..shape(2) }));
        for t in 0..500 {
            let look = if t < 300 { arrow } else { hand };
            pointer.path.add(t * 4 * MS, Point::new(1000 + t as i32, 600), (t < 400).then_some(look));
        }
        let x_at = |ms: i64| pointer.in_frame(plan, ms * MS).map(|(place, _, shape)| (place.l + shape.hotspot.x, place.t, shape.width));
        // At 3 pixels of the video for each of the screen, and as large as the look.
        for ms in [100, 400, 777] {
            let (x, y, width) = x_at(ms).unwrap();
            assert!((x - ms as i32 / 4 * 3).abs() <= 3, "{ms}: {x}");
            assert_eq!((y, width), (300, 2));
        }
        // Its look changes where it did, and it is gone while it was hidden.
        assert_eq!(x_at(1300).unwrap().2, 3);
        assert!(x_at(1700).is_none());
        // Left of the area it is not in the frame.
        assert!(pointer.in_frame(VideoPlan { source: Rect::from_size(9000, 500, 640, 360), ..plan }, 400 * MS).is_none());
    }

    #[test]
    fn only_typing_hides_the_pointer_until_the_mouse_is_used() {
        let mut typing = Typing { key: 1000 * MS, hides: false };
        // The key that began the recording, whose time is off by a little each time.
        assert!(!typing.hides_pointer(1000 * MS + 9, || true, || 0));
        // A shortcut, then a letter.
        assert!(!typing.hides_pointer(2000 * MS, || false, || 0));
        assert!(!typing.hides_pointer(2000 * MS - 7, || true, || 0));
        assert!(typing.hides_pointer(3000 * MS, || true, || 1500 * MS));
        assert!(typing.hides_pointer(3000 * MS + 5, || false, || 1500 * MS));
        // The mouse moves, then rests.
        assert!(!typing.hides_pointer(3000 * MS, || true, || 3100 * MS));
        assert!(!typing.hides_pointer(3000 * MS + 3, || true, || 3100 * MS));
    }

    #[test]
    fn a_look_seen_again_keeps_its_number() {
        let looks = Looks::default();
        let (arrow, hand) = (looks.add(shape(0)), looks.add(shape(1)));
        assert_ne!(arrow, hand);
        assert_eq!(looks.add(shape(0)), arrow);
        assert_eq!(looks.get(hand).unwrap().hotspot, Point::new(1, 0));
        for i in 2..LOOKS as i32 + 5 {
            looks.add(shape(i));
        }
        // The oldest make room.
        assert_eq!(looks.get(arrow).unwrap().hotspot, Point::new(LOOKS as i32, 0));
    }

    #[test]
    fn a_picture_of_the_pointer_has_the_size_of_the_video_and_its_point_where_the_mouse_is() {
        use objc2::AllocAnyThread;
        use snaplite_core::pixels::Bitmap;
        // 10 × 20 points, with one opaque pixel at (2, 4) of 20 × 40, and half transparent white everywhere else.
        let mut picture = Bitmap::new(20, 40);
        picture.copy_from_slice(&[0x8080_8080; 800]);
        picture.surface().fill(snaplite_core::geometry::Rect::from_size(4, 8, 2, 2), 0xFF00_00FF);
        let image = super::super::super::picture::image_of(picture, true).unwrap();
        let image = NSImage::initWithCGImage_size(NSImage::alloc(), &image, CGSize::new(10.0, 20.0));
        let shape = shape_of(&image, CGPoint::new(2.0, 4.0), 3.0).unwrap();
        assert_eq!((shape.width, shape.height, shape.hotspot), (30, 60, Point::new(6, 12)));
        // Upright, and its colours as they were, with premultiplied alpha.
        let at = |x: i32, y: i32| shape.pixels[(y * shape.width + x) as usize];
        assert_eq!(at(shape.hotspot.x + 1, shape.hotspot.y + 1), 0xFF00_00FF);
        let other = at(25, 50);
        assert!((0x7E..=0x82).contains(&(other >> 24)) && other >> 24 >= (other & 0xFF), "{other:x}");
        assert!(cursor_size() >= 1.0);
        // Without an app it may say nothing, but it must not fail.
        let _ = shape_now(2.0);
    }

    #[test]
    fn asking_what_the_pointer_looks_like_keeps_no_memory() {
        fn megabytes() -> i64 {
            // SAFETY: there is room for the answer, of the kind that is named.
            let info = unsafe {
                let mut info: libc::rusage_info_v4 = std::mem::zeroed();
                libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, (&raw mut info).cast());
                info
            };
            (info.ri_phys_footprint >> 20) as i64
        }
        // On a thread without an event loop, as while recording. It was 595 MB; other tests take some meanwhile.
        let asked = thread::spawn(|| {
            let before = megabytes();
            (0..1000).for_each(|_| _ = shape_now(2.0));
            megabytes() - before
        });
        let more = asked.join().unwrap();
        assert!(more < 300, "{more} MB more");
    }
}
