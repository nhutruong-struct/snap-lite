//! macOS: events that go the way of a real mouse and a real keyboard, and what Accessibility and the list of windows say.
//!
//! macOS asks for two permissions, in the name of the app that this was started from, such as Terminal: Accessibility for the events,
//! and Screen Recording for the photographs. SnapLite itself needs its own ones, as `tools/macos/run.sh` describes.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio, exit};
use std::ptr::NonNull;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use std::{fs, mem, ptr, thread};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSButton, NSColorSpace, NSFloatingWindowLevel, NSPasteboard,
    NSPasteboardItem, NSPasteboardTypePNG, NSPasteboardTypeString, NSPasteboardWriting, NSRunningApplication, NSScreen, NSWindow,
    NSWindowStyleMask,
};
use objc2_core_foundation::{CFArray, CFData, CFDictionary, CFNumber, CFNumberType, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGEvent, CGEventField, CGEventFlags, CGEventSource,
    CGEventSourceStateID, CGEventTapLocation, CGEventType, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, CGMouseButton,
    CGPreflightPostEventAccess, CGPreflightScreenCaptureAccess, CGRectMakeWithDictionaryRepresentation, CGScrollEventUnit,
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGColorSpaceSRGB, kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer,
    kCGWindowOwnerPID,
};
use objc2_foundation::{NSArray, NSData, NSString, NSTimer};
use objc2_quartz_core::CATransaction;
use snaplite_core::app::hotkey::Modifiers;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Key;
use snaplite_core::pixels::Bitmap;

use super::{Button, Display, Usage};
use crate::feature::Feature;
use crate::picture;

type Element = CFRetained<CFType>;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateSystemWide() -> Option<NonNull<CFType>>;
    fn AXUIElementCreateApplication(process: i32) -> Option<NonNull<CFType>>;
    fn AXUIElementCopyAttributeValue(element: &CFType, name: &CFString, value: *mut *mut CFType) -> i32;
    fn AXValueGetValue(value: &CFType, kind: u32, to: *mut c_void) -> u8;
    fn AXIsProcessTrusted() -> u8;
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(object: u32, what: &[u32; 3], _: u32, _: *const c_void, size: &mut u32, to: *mut c_void) -> i32;
}

/// Any SnapLite, wherever it is.
const ANY_COPY: &str = "/SnapLite.app/Contents/MacOS/SnapLite";

// ---- before a run

fn says(program: &str, arguments: &[&str]) -> String {
    let output = Command::new(program).args(arguments).output();
    output.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// Whether some app listens to the microphone, as in a call.
pub fn is_microphone_used() -> bool {
    const SYSTEM: u32 = 1;
    let ask = |object, what: &[u8; 4]| {
        let (mut answer, mut size) = (0u32, 4u32);
        let address = [u32::from_be_bytes(*what), u32::from_be_bytes(*b"glob"), 0];
        // SAFETY: both properties are numbers of four bytes.
        let status = unsafe { AudioObjectGetPropertyData(object, &address, 0, ptr::null(), &mut size, (&raw mut answer).cast()) };
        (status == 0).then_some(answer)
    };
    // The microphone that is chosen, and whether it runs for anybody.
    ask(SYSTEM, b"dIn ").and_then(|device| ask(device, b"gone")).is_some_and(|runs| runs != 0)
}

pub fn quiet_seconds() -> f64 {
    const ANY_INPUT: CGEventType = CGEventType(u32::MAX);
    CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::HIDSystemState, ANY_INPUT)
}

pub fn problems() -> Vec<String> {
    let mut all = Vec::new();
    let mut unless = |is_fine: bool, problem: &str| {
        if !is_fine {
            all.push(problem.to_owned());
        }
    };
    // SAFETY: it only answers.
    let is_trusted = unsafe { AXIsProcessTrusted() } != 0 && CGPreflightPostEventAccess();
    let session = says("/usr/sbin/ioreg", &["-n", "Root", "-d1", "-a"]);
    let is_locked = session
        .split_once("CGSSessionScreenIsLocked")
        .is_some_and(|(_, rest)| rest.trim_start_matches("</key>").trim_start().starts_with("<true"));
    unless(!is_locked, "the screen is locked");
    unless(is_trusted, "allow the app that this runs in, such as Terminal, under Privacy & Security > Accessibility");
    unless(CGPreflightScreenCaptureAccess(), "allow the app that this runs in under Privacy & Security > Screen & System Audio Recording");
    unless(says("/usr/bin/pgrep", &["-f", ANY_COPY]).is_empty(), "SnapLite runs already; exit it from its menu first");
    all
}

pub fn missing(feature: Feature) -> Option<&'static str> {
    let displays = displays();
    match feature {
        Feature::SecondDisplay if displays.len() < 2 => Some("this Mac has only one display now"),
        Feature::SecondDisplay if displays.iter().any(|d| d.scale != displays[0].scale) => {
            Some("the displays differ in pixels per point, which the driver cannot count in")
        }
        Feature::Network => {
            let mut curl = Command::new("/usr/bin/curl");
            let reached =
                curl.args(["-q", "--silent", "--head", "--max-time", "10", "--output", "/dev/null", "https://api.github.com"]).status();
            (!reached.is_ok_and(|s| s.success())).then_some("GitHub cannot be reached from here")
        }
        _ => None,
    }
}

pub fn build() -> Result<PathBuf, String> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tools/macos/run.sh");
    let output = Command::new(script).arg("--no-open").output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("tools/macos/run.sh failed:\n{}", String::from_utf8_lossy(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().into())
}

// ---- the app

pub fn settings_file(folder: &Path) -> PathBuf {
    folder.join("Library/Application Support/SnapLite/settings.ini")
}

pub fn desktop_shortcut(folder: &Path) -> PathBuf {
    folder.join("Desktop/SnapLite")
}

/// Everything that SnapLite keeps is in the home of the user, so it gets another one.
pub fn start(app: &Path, folder: &Path, trace: &Path) -> Result<u32, String> {
    let variables = [format!("HOME={}", folder.display()), format!("SNAPLITE_TRACE={}", trace.display())];
    let status = Command::new("/usr/bin/open").args(["-n", "--env", &variables[0], "--env", &variables[1]]).arg(app).status();
    if !status.is_ok_and(|s| s.success()) {
        return Err("macOS does not open the app".into());
    }
    let program = format!("^{}/Contents/MacOS/SnapLite$", app.display().to_string().replace('.', "\\."));
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if let Ok(process) = says("/usr/bin/pgrep", &["-n", "-f", &program]).trim().parse() {
            return Ok(process);
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err("the app did not start".into())
}

/// Opens the app once more, as a user does who does not see that it runs.
pub fn start_again(app: &Path) {
    let _ = Command::new("/usr/bin/open").arg(app).status();
}

pub fn is_running(process: u32) -> bool {
    // SAFETY: this signal does nothing but ask.
    unsafe { libc::kill(process as i32, 0) == 0 }
}

pub fn ask_to_close(process: u32) {
    // As logging out does. A signal would end it before it can save anything.
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(process as i32) {
        app.terminate();
    }
}

pub fn kill(process: u32) {
    // SAFETY: the caller started it.
    unsafe { libc::kill(process as i32, libc::SIGKILL) };
}

pub fn recorder_of(process: u32) -> Option<u32> {
    says("/usr/bin/pgrep", &["-P", &process.to_string(), "-f", "--", "--recorder"]).trim().parse().ok()
}

#[expect(deprecated, reason = "libc wants another crate to be used for two numbers")]
pub fn usage(process: u32) -> Option<Usage> {
    // SAFETY: both are written before they are read.
    unsafe {
        let (mut used, mut base): (libc::rusage_info_v2, libc::mach_timebase_info) = (mem::zeroed(), mem::zeroed());
        if libc::proc_pid_rusage(process as i32, libc::RUSAGE_INFO_V2, (&raw mut used).cast()) != 0 {
            return None;
        }
        libc::mach_timebase_info(&mut base);
        let ticks = (used.ri_user_time + used.ri_system_time) as f64;
        Some(Usage { cpu_seconds: ticks * base.numer as f64 / base.denom as f64 / 1e9, memory: used.ri_phys_footprint })
    }
}

// ---- the screen

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("everything here runs on the main thread")
}

/// The main one first. Places on the others are counted with the pixels of the main one.
pub fn displays() -> Vec<Display> {
    let screens = NSScreen::screens(main_thread());
    let Some(main) = screens.firstObject() else { return Vec::new() };
    let (height, scale) = (main.frame().size.height, main.backingScaleFactor());
    let turned = |r: CGRect| pixels(CGRect::new(CGPoint::new(r.origin.x, height - r.origin.y - r.size.height), r.size), scale);
    let display =
        |s: Retained<NSScreen>| Display { bounds: turned(s.frame()), work: turned(s.visibleFrame()), scale: s.backingScaleFactor() as f32 };
    screens.iter().map(display).collect()
}

fn scale() -> f64 {
    NSScreen::screens(main_thread()).firstObject().map_or(1.0, |main| main.backingScaleFactor())
}

fn pixels(r: CGRect, scale: f64) -> Rect {
    let whole = |v: f64| (v * scale).round() as i32;
    let end = r.max();
    Rect::new(whole(r.origin.x), whole(r.origin.y), whole(end.x), whole(end.y))
}

type Window = CFRetained<CFDictionary<CFString, CFType>>;

fn all_windows() -> Vec<Window> {
    let which = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(all) = CGWindowListCopyWindowInfo(which, kCGNullWindowID) else { return Vec::new() };
    // SAFETY: it is a list of dictionaries with names.
    let all: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::cast_unchecked(all) };
    all.iter().collect()
}

fn number(window: &Window, name: &CFString) -> f64 {
    let mut value = 0f64;
    if let Some(number) = window.get(name).and_then(|n| n.downcast::<CFNumber>().ok()) {
        // SAFETY: there is room for a number of this kind.
        unsafe { number.value(CFNumberType::Float64Type, (&raw mut value).cast()) };
    }
    value
}

/// SAFETY of the names below: they are those of the system.
fn place_of(window: &Window) -> Option<Rect> {
    let place = window.get(unsafe { kCGWindowBounds })?.downcast::<CFDictionary>().ok()?;
    let mut r = CGRect::ZERO;
    // SAFETY: there is room for a rectangle.
    unsafe { CGRectMakeWithDictionaryRepresentation(Some(&place), &mut r) }.then(|| pixels(r, scale()))
}

pub fn windows(process: u32) -> Vec<Rect> {
    let of_process = |w: &Window| unsafe { number(w, kCGWindowOwnerPID) as u32 == process && number(w, kCGWindowAlpha) > 0.0 };
    // The icon in the menu bar is no window.
    let is_window = |w: &Window| unsafe { number(w, kCGWindowLayer) } != 25.0;
    all_windows().iter().filter(|w| of_process(w) && is_window(w)).filter_map(place_of).collect()
}

/// Asked of Accessibility: what NSWorkspace says never changes in a program without a loop for events.
pub fn front_title() -> String {
    // SAFETY: what comes back belongs to the caller.
    let all = unsafe { AXUIElementCreateSystemWide().map(|e| CFRetained::from_raw(e)) };
    let app = all.and_then(|all| attribute(&all, "AXFocusedApplication"));
    let window = app.and_then(|app| attribute(&app, "AXFocusedWindow"));
    let title = window.and_then(|w| attribute(&w, "AXTitle")?.downcast::<CFString>().ok());
    title.map(|t| t.to_string()).unwrap_or_default()
}

/// Closes the window whose title [`front_title`] gave.
pub fn close_front_window() {
    press_key(Key::Char('W'), Modifiers::WIN);
}

fn to_png(picture: &Bitmap) -> Result<Vec<u8>, String> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, picture.width() as u32, picture.height() as u32);
    encoder.set_color(png::ColorType::Rgb);
    let bytes: Vec<u8> = picture.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    encoder.write_header().and_then(|mut w| w.write_image_data(&bytes)).map_err(|e| e.to_string())?;
    Ok(file)
}

pub fn photograph(area: Rect, file: &Path) -> Result<(), String> {
    // `screencapture` counts in whole points, so it takes a little more, which is cut off again.
    let s = scale();
    let (down, up) = (|v: i32| (v as f64 / s).floor(), |v: i32| (v as f64 / s).ceil());
    let (l, t) = (down(area.l), down(area.t));
    let place = [l, t, up(area.r) - l, up(area.b) - t].map(|v| v.to_string()).join(",");
    let run =
        |program: &str, arguments: &[&str]| Command::new(program).args(arguments).arg(file).output().is_ok_and(|o| o.status.success());
    // In the colours of the display, so they are converted afterwards.
    let profile = "/System/Library/ColorSync/Profiles/sRGB Profile.icc";
    if run("/usr/sbin/screencapture", &["-x", "-t", "png", "-R", &place]) && run("/usr/bin/sips", &["--matchTo", profile]) {
        let picture = picture::from_png(&fs::read(file).map_err(|e| e.to_string())?)?;
        let part = area.offset(-(l * s) as i32, -(t * s) as i32);
        if part == picture.bounds() {
            return Ok(());
        }
        fs::write(file, to_png(&picture::crop(&picture, part))?).map_err(|e| e.to_string())
    } else {
        Err("macOS takes no picture of the screen".into())
    }
}

// ---- mouse and keyboard

fn source() -> Option<CFRetained<CGEventSource>> {
    CGEventSource::new(CGEventSourceStateID::HIDSystemState)
}

fn send(event: Option<CFRetained<CGEvent>>) {
    CGEvent::post(CGEventTapLocation::HIDEventTap, event.as_deref());
    thread::sleep(Duration::from_millis(8));
}

/// The button that is held down.
static HELD: Mutex<Option<Button>> = Mutex::new(None);

fn held() -> Option<Button> {
    *HELD.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn mouse() -> Point {
    let (at, s) = (CGEvent::location(CGEvent::new(None).as_deref()), scale());
    Point::new((at.x * s).floor() as i32, (at.y * s).floor() as i32)
}

/// The middle of the pixel, so that rounding does not lead to the next one.
fn point(p: Point) -> CGPoint {
    let s = scale();
    CGPoint::new((p.x as f64 + 0.5) / s, (p.y as f64 + 0.5) / s)
}

pub fn move_mouse(to: Point) {
    let (kind, button) = match held() {
        None => (CGEventType::MouseMoved, CGMouseButton::Left),
        Some(Button::Left) => (CGEventType::LeftMouseDragged, CGMouseButton::Left),
        Some(Button::Right) => (CGEventType::RightMouseDragged, CGMouseButton::Right),
    };
    send(CGEvent::new_mouse_event(source().as_deref(), kind, point(to), button));
}

pub fn press_mouse(button: Button, down: bool, clicks: i64) {
    let (kind, which) = match (button, down) {
        (Button::Left, true) => (CGEventType::LeftMouseDown, CGMouseButton::Left),
        (Button::Left, false) => (CGEventType::LeftMouseUp, CGMouseButton::Left),
        (Button::Right, true) => (CGEventType::RightMouseDown, CGMouseButton::Right),
        (Button::Right, false) => (CGEventType::RightMouseUp, CGMouseButton::Right),
    };
    *HELD.lock().unwrap_or_else(|e| e.into_inner()) = down.then_some(button);
    let at = CGEvent::location(CGEvent::new(None).as_deref());
    let event = CGEvent::new_mouse_event(source().as_deref(), kind, at, which);
    CGEvent::set_integer_value_field(event.as_deref(), CGEventField::MouseEventClickState, clicks);
    send(event);
}

pub fn turn_wheel(steps: i32, held: Modifiers) {
    for _ in 0..steps.abs() {
        let event = CGEvent::new_scroll_wheel_event2(source().as_deref(), CGScrollEventUnit::Line, 1, steps.signum(), 0, 0);
        CGEvent::set_flags(event.as_deref(), flags(held));
        send(event);
        thread::sleep(Duration::from_millis(30));
    }
}

fn flags(held: Modifiers) -> CGEventFlags {
    let of = |on: bool, flag: CGEventFlags| if on { flag } else { CGEventFlags::empty() };
    of(held.ctrl, CGEventFlags::MaskControl)
        | of(held.shift, CGEventFlags::MaskShift)
        | of(held.alt, CGEventFlags::MaskAlternate)
        | of(held.win, CGEventFlags::MaskCommand)
}

/// Where the keys are on an American keyboard.
fn code_of(key: Key) -> u16 {
    const LETTERS: [u16; 26] = [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
    const DIGITS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    match key {
        Key::Char(c @ 'A'..='Z') => LETTERS[c as usize - 'A' as usize],
        Key::Char(c @ '0'..='9') => DIGITS[c as usize - '0' as usize],
        Key::Escape => 53,
        Key::Enter => 36,
        Key::Space => 49,
        Key::Backspace => 51,
        Key::Delete => 117,
        Key::Left => 123,
        Key::Right => 124,
        Key::Down => 125,
        Key::Up => 126,
        Key::Home => 115,
        Key::End => 119,
        Key::PageUp => 116,
        Key::PageDown => 121,
        other => panic!("a Mac has no key for {other:?}, or nobody has written it down here"),
    }
}

pub fn press_key(key: Key, held: Modifiers) {
    let modifiers = [
        (held.ctrl, 59, Modifiers::CTRL),
        (held.alt, 58, Modifiers::ALT),
        (held.shift, 56, Modifiers::SHIFT),
        (held.win, 55, Modifiers::WIN),
    ];
    let key_event = |code: u16, down: bool, held: Modifiers| {
        let event = CGEvent::new_keyboard_event(source().as_deref(), code, down);
        CGEvent::set_flags(event.as_deref(), flags(held));
        send(event);
    };
    let mut now = Modifiers::NONE;
    for (_, code, modifier) in modifiers.iter().filter(|m| m.0) {
        now = now | *modifier;
        key_event(*code, true, now);
    }
    key_event(code_of(key), true, held);
    key_event(code_of(key), false, held);
    // Released in the other order: what is left is held until the last one.
    let used: Vec<_> = modifiers.iter().filter(|m| m.0).collect();
    for (i, (_, code, _)) in used.iter().enumerate().rev() {
        key_event(*code, false, used[..i].iter().fold(Modifiers::NONE, |all, m| all | m.2));
    }
}

/// As input methods do it: a key with a text of its own.
pub fn type_text(text: &str) {
    for c in text.chars() {
        let mut units = [0; 2];
        let units = c.encode_utf16(&mut units);
        for down in [true, false] {
            let event = CGEvent::new_keyboard_event(source().as_deref(), 49, down);
            // SAFETY: the text is as long as it says.
            unsafe { CGEvent::keyboard_set_unicode_string(event.as_deref(), units.len() as _, units.as_ptr()) };
            CGEvent::set_flags(event.as_deref(), CGEventFlags::empty());
            send(event);
        }
    }
}

// ---- the icon in the menu bar

fn attribute(of: &CFType, name: &'static str) -> Option<Element> {
    let mut value = std::ptr::null_mut();
    // SAFETY: what comes back belongs to the caller.
    unsafe {
        AXUIElementCopyAttributeValue(of, &CFString::from_static_str(name), &mut value);
        NonNull::new(value).map(|v| CFRetained::from_raw(v))
    }
}

fn value<T: Default>(of: &CFType, name: &'static str, kind: u32) -> Option<T> {
    let (found, mut value) = (attribute(of, name)?, T::default());
    // SAFETY: the kind says what it writes.
    (unsafe { AXValueGetValue(&found, kind, (&raw mut value).cast()) } != 0).then_some(value)
}

pub fn tray_icon(process: u32) -> Option<Point> {
    // SAFETY: what comes back belongs to the caller.
    let app = unsafe { CFRetained::from_raw(AXUIElementCreateApplication(process as i32)?) };
    let icons = attribute(&*attribute(&app, "AXExtrasMenuBar")?, "AXChildren")?.downcast::<CFArray>().ok()?;
    // SAFETY: a list of elements.
    let icons: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(icons) };
    let icon = icons.get(0)?;
    let (at, size): (CGPoint, CGSize) = (value(&icon, "AXPosition", 1)?, value(&icon, "AXSize", 2)?);
    let r = pixels(CGRect::new(at, size), scale());
    Some(Point::new((r.l + r.r) / 2, (r.t + r.b) / 2))
}

// ---- the clipboard

/// What was on it, in all its forms.
pub struct Clipboard(Vec<Vec<(Retained<NSString>, Retained<NSData>)>>);

impl Clipboard {
    pub fn keep() -> Self {
        let items = NSPasteboard::generalPasteboard().pasteboardItems();
        let forms =
            |item: Retained<NSPasteboardItem>| item.types().iter().filter_map(|t| Some((t.clone(), item.dataForType(&t)?))).collect();
        Self(items.map(|items| items.iter().map(forms).collect()).unwrap_or_default())
    }

    pub fn restore(self) {
        let items = self.0.iter().map(|forms| {
            let item = NSPasteboardItem::new();
            for (kind, data) in forms {
                item.setData_forType(data, kind);
            }
            ProtocolObject::<dyn NSPasteboardWriting>::from_retained(item)
        });
        let items: Vec<_> = items.collect();
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        board.writeObjects(&NSArray::from_retained_slice(&items));
    }
}

/// Puts a text on the clipboard.
pub fn fill_clipboard(text: &str) {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    // SAFETY: the name is one of the system.
    board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
}

pub fn text_on_clipboard() -> Option<String> {
    // SAFETY: the name is one of the system.
    NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString }).map(|t| t.to_string())
}

pub fn picture_on_clipboard() -> Option<Vec<u8>> {
    // SAFETY: the name is one of the system.
    NSPasteboard::generalPasteboard().dataForType(unsafe { NSPasteboardTypePNG }).map(|d| d.to_vec())
}

// ---- sound

pub fn play(file: &Path) -> Result<std::process::Child, String> {
    Command::new("/usr/bin/afplay").arg(file).spawn().map_err(|e| e.to_string())
}

/// Records the main display until it is killed, with the program that macOS has for that.
pub fn record_beside(file: &Path) -> Result<std::process::Child, String> {
    let mut recorder = Command::new("/usr/sbin/screencapture");
    recorder.args(["-v", "-x", "-V", "120", "-D", "1"]).arg(file).stdin(Stdio::null()).spawn().map_err(|e| e.to_string())
}

// ---- the scene

fn image_of(picture: &Bitmap) -> Option<CFRetained<CGImage>> {
    // SAFETY: the bytes are those of the pixels, and are copied.
    let data = unsafe { CFData::new(None, picture.as_ptr().cast(), (picture.len() * 4) as isize) }?;
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let layout = CGBitmapInfo(CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0);
    let (w, h) = (picture.width() as usize, picture.height() as usize);
    let intent = CGColorRenderingIntent::RenderingIntentDefault;
    // SAFETY: the provider has as many bytes as this says.
    unsafe { CGImage::new(w, h, 8, 32, w * 4, Some(&space), layout, Some(&provider), std::ptr::null(), false, intent) }
}

pub fn show_scene(area: Rect, part: Rect, paint: fn(&mut Bitmap, u32)) {
    let thread = main_thread();
    let app = NSApplication::sharedApplication(thread);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let s = scale();
    let height = NSScreen::screens(thread).firstObject().map_or(0.0, |main| main.frame().size.height);
    let points = |v: i32| v as f64 / s;
    let size = CGSize::new(points(area.width()), points(area.height()));
    let frame = CGRect::new(CGPoint::new(points(area.l), height - points(area.b)), size);
    // SAFETY: nobody closes it.
    let window = unsafe {
        let buffered = NSBackingStoreType::Buffered;
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(thread),
            frame,
            NSWindowStyleMask::Borderless,
            buffered,
            false,
        )
    };
    window.setColorSpace(Some(&NSColorSpace::sRGBColorSpace()));
    window.setLevel(NSFloatingWindowLevel);
    window.setTitle(&NSString::from_str("SnapLite scene"));
    let view = window.contentView().expect("a window has a view");
    view.setWantsLayer(true);
    let layer = view.layer().expect("it wants one");
    layer.setContentsScale(s);

    // Something that Accessibility tells about, and that cannot be seen.
    // A button says that it is one point larger on every side.
    let corner = CGPoint::new(points(part.l) + 1.0, size.height - points(part.b) + 1.0);
    let place = CGRect::new(corner, CGSize::new(points(part.width()) - 2.0, points(part.height()) - 2.0));
    let button = NSButton::initWithFrame(NSButton::alloc(thread), place);
    button.setTransparent(true);
    button.setTitle(&NSString::from_str("part"));
    view.addSubview(&button);

    let state = RefCell::new((Bitmap::new(area.width(), area.height()), 0u32));
    let step = move || {
        let (picture, frame) = &mut *state.borrow_mut();
        paint(picture, *frame);
        *frame += 1;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // SAFETY: a picture is what a layer can show.
        unsafe { layer.setContents(image_of(picture).as_deref().map(|i| i.as_ref())) };
        CATransaction::commit();
    };
    step();
    window.orderFrontRegardless();
    // SAFETY: it runs on the main thread, where everything here belongs.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(1.0 / 60.0, true, &RcBlock::new(move |_: NonNull<NSTimer>| step())) };
    app.run();
    exit(0);
}
