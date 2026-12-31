//! What apps tell about the parts of their windows, through what macOS has for screen readers and the like. The user has to allow
//! it; until then only whole windows can be picked.

use std::ffi::{CStr, c_void};
use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null_mut};

use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFIndex, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use snaplite_core::geometry::Rect;
use snaplite_core::overlay::AppWindow;

use super::screen::{self, Displays};
use crate::regions::{MAX_CHILDREN, PATIENCE, Parts};

/// Something that an app tells about: an `AXUIElement`. It can be used on every thread.
type Element = CFRetained<CFType>;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: &'static CFString;
    fn AXIsProcessTrustedWithOptions(options: Option<&CFDictionary>) -> u8;
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateSystemWide() -> Option<NonNull<CFType>>;
    fn AXUIElementCreateApplication(process: i32) -> Option<NonNull<CFType>>;
    fn AXUIElementSetMessagingTimeout(element: &CFType, seconds: f32) -> i32;
    fn AXUIElementSetAttributeValue(element: &CFType, name: &CFString, value: &CFType) -> i32;
    fn AXUIElementGetAttributeValueCount(element: &CFType, name: &CFString, count: *mut CFIndex) -> i32;
    fn AXUIElementCopyAttributeValue(element: &CFType, name: &CFString, value: *mut *mut CFType) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(element: &CFType, names: &CFArray, options: u32, values: *mut *mut CFType) -> i32;
    fn AXValueGetValue(value: &CFType, kind: u32, to: *mut c_void) -> u8;
}

// Kinds of an `AXValue`.
const POINT: u32 = 1;
const SIZE: u32 = 2;

/// Whether SnapLite may ask every app about its windows. With `ask`, macOS can ask the user to allow it.
///
/// Since macOS 27.3 the user may allow some apps only, and the plain answer is yes as soon as one of them is allowed. So this asks
/// about all apps where macOS knows the question; asking that way is also the only one that still brings up its dialog.
pub fn are_allowed(ask: bool) -> bool {
    // SAFETY: the names are those of the system, and each value is of the kind that belongs to it.
    unsafe {
        let ask = CFBoolean::new(ask);
        let options = match all_apps() {
            Some((key, all)) => {
                CFDictionary::<CFString, CFType>::from_slices(&[kAXTrustedCheckOptionPrompt, key], &[ask.as_ref(), all.as_ref()])
            }
            None => CFDictionary::<CFString, CFType>::from_slices(&[kAXTrustedCheckOptionPrompt], &[ask.as_ref()]),
        };
        AXIsProcessTrustedWithOptions(Some(options.as_opaque())) != 0
    }
}

/// Whether the user can allow some apps only on this macOS.
pub fn are_allowed_by_app() -> bool {
    all_apps().is_some()
}

/// Whether at least one app may be asked. Each app then decides for itself, and refuses with `kAXErrorAPIDisabled`.
fn are_some_allowed() -> bool {
    // SAFETY: a call without arguments.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// `kAXTrustedCheckOptionTargetBundleIdentifier` and `kAXTrustedCheckTargetAllApplications`, which only macOS 27.3 and later have.
fn all_apps() -> Option<(&'static CFString, &'static CFString)> {
    let find = |name: &CStr| {
        // SAFETY: the name ends with a zero. What is found is a constant `CFStringRef` that lives as long as the process.
        unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()).cast::<*const CFString>().as_ref()?.as_ref() }
    };
    Some((find(c"kAXTrustedCheckOptionTargetBundleIdentifier")?, find(c"kAXTrustedCheckTargetAllApplications")?))
}

/// SAFETY: `ask` has to write an object that the caller owns, or nothing.
unsafe fn answer(ask: impl FnOnce(*mut *mut CFType) -> i32) -> Option<CFRetained<CFType>> {
    let mut value = null_mut();
    let result = ask(&mut value);
    // SAFETY: as the caller promises.
    let value = NonNull::new(value).map(|v| unsafe { CFRetained::from_raw(v) });
    value.filter(|_| result == 0)
}

fn list(value: CFRetained<CFType>) -> Option<CFRetained<CFArray<CFType>>> {
    let list = value.downcast::<CFArray>().ok()?;
    // SAFETY: everything in lists of this interface is an object.
    Some(unsafe { CFRetained::cast_unchecked(list) })
}

/// The number of the corner or the size in an `AXValue`. Whoever does not have one, says so by a value of another kind.
fn read<T: Default>(value: &CFType, kind: u32) -> Option<T> {
    let mut read = T::default();
    // SAFETY: `kind` belongs to `T`, and it is only written if the value is of that kind.
    (unsafe { AXValueGetValue(value, kind, (&raw mut read).cast()) } != 0).then_some(read)
}

/// Apps can say anything.
fn is_sound(r: CGRect) -> bool {
    let all = [r.origin.x, r.origin.y, r.size.width, r.size.height];
    all.iter().all(|v| v.abs() < 1e6) && r.size.width > 1.0 && r.size.height > 1.0
}

struct Names {
    windows: CFRetained<CFString>,
    children: CFRetained<CFString>,
    place: CFRetained<CFArray<CFString>>,
}

pub struct Accessibility {
    displays: Displays,
    names: Names,
    /// Browsers that were told that someone reads their pages, and which have to be told when that is over.
    told: Vec<(i32, Element)>,
}

impl Accessibility {
    /// On the thread of the search. `displays` are those in the picture.
    pub fn new(displays: Displays) -> Option<Self> {
        if !are_some_allowed() {
            return None;
        }
        // SAFETY: asked of what stands for all apps, this holds for each of them.
        unsafe {
            let all = CFRetained::from_raw(AXUIElementCreateSystemWide()?);
            AXUIElementSetMessagingTimeout(&all, PATIENCE.as_secs_f32());
        }
        let place = CFArray::from_retained_objects(&[CFString::from_static_str("AXPosition"), CFString::from_static_str("AXSize")]);
        let (windows, children) = (CFString::from_static_str("AXWindows"), CFString::from_static_str("AXChildren"));
        Some(Self { displays, names: Names { windows, children, place }, told: Vec::new() })
    }

    /// Some apps tell about their parts only after they were asked to: those made with Electron, which others do not understand, and
    /// browsers made from Chromium. Those take two seconds, and are slower as long as it lasts.
    fn ask_to_tell(&mut self, process: i32, app: &Element) {
        set(app, "AXManualAccessibility", true);
        let is_told = self.told.iter().any(|t| t.0 == process);
        // Someone else may have asked already, such as VoiceOver, and still needs it afterwards.
        if !is_told && is_chromium(process) && !is_set(app, READER) {
            set(app, READER, true);
            self.told.push((process, app.clone()));
        }
    }

    fn elements(&self, of: &Element, name: &CFString) -> Vec<(Element, CGRect)> {
        let mut count = 0;
        // Only making a long list would keep the app busy.
        // SAFETY: there is room for the number.
        let is_known = unsafe { AXUIElementGetAttributeValueCount(of, name, &mut count) } == 0;
        if !is_known || !(1..=MAX_CHILDREN as CFIndex).contains(&count) {
            return Vec::new();
        }
        // SAFETY: what comes back belongs to the caller.
        let all = unsafe { answer(|to| AXUIElementCopyAttributeValue(of, name, to)) }.and_then(list);
        let all = all.iter().flat_map(|all| all.iter());
        all.filter_map(|element| Some((element.clone(), self.place_of(&element)?))).collect()
    }

    /// In points on the whole screen.
    fn place_of(&self, element: &Element) -> Option<CGRect> {
        // SAFETY: what comes back belongs to the caller.
        let both = unsafe { answer(|to| AXUIElementCopyMultipleAttributeValues(element, self.names.place.as_opaque(), 0, to)) };
        let both = list(both?)?;
        let (at, size) = (read::<CGPoint>(&*both.get(0)?, POINT)?, read::<CGSize>(&*both.get(1)?, SIZE)?);
        Some(CGRect::new(at, size)).filter(|&r| is_sound(r))
    }
}

impl Drop for Accessibility {
    fn drop(&mut self) {
        self.told.iter().for_each(|(_, app)| set(app, READER, false));
    }
}

/// Says that a program for people who cannot see the screen is in use.
const READER: &str = "AXEnhancedUserInterface";

fn set(app: &Element, name: &'static str, value: bool) {
    // SAFETY: the value is of the kind that belongs to these names. Whoever does not know them, does nothing.
    unsafe { AXUIElementSetAttributeValue(app, &CFString::from_static_str(name), CFBoolean::new(value).as_ref()) };
}

fn is_set(app: &Element, name: &'static str) -> bool {
    // SAFETY: what comes back belongs to the caller.
    let value = unsafe { answer(|to| AXUIElementCopyAttributeValue(app, &CFString::from_static_str(name), to)) };
    value.and_then(|v| v.downcast::<CFBoolean>().ok()).is_some_and(|v| v.as_bool())
}

/// Browsers made from Chromium, whatever they are called, have the program that shows their pages inside their framework.
fn is_chromium(process: i32) -> bool {
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(process);
    let folder = app.and_then(|a| a.bundleURL()).and_then(|url| url.to_file_path());
    folder.is_some_and(|folder| has_renderer(&folder.join("Contents/Frameworks")))
}

fn has_renderer(frameworks: &Path) -> bool {
    let inside = |folder: &Path| fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect::<Vec<_>>();
    let is_renderer = |path: &PathBuf| path.to_string_lossy().ends_with(" Helper (Renderer).app");
    inside(frameworks).iter().any(|framework| inside(&framework.join("Versions/Current/Helpers")).iter().any(is_renderer))
}

/// How far two places are from each other, all edges together.
fn distance(a: CGRect, b: CGRect) -> f64 {
    let (a_end, b_end) = (a.max(), b.max());
    (a.origin.x - b.origin.x).abs() + (a.origin.y - b.origin.y).abs() + (a_end.x - b_end.x).abs() + (a_end.y - b_end.y).abs()
}

impl Parts for Accessibility {
    type Part = Element;

    /// Apps do not say which number a window of theirs has, but where it is. If several are in the same place, the first one is it,
    /// because the others are behind it.
    fn of_window(&mut self, window: AppWindow) -> Option<Element> {
        /// In points. Some apps leave out a frame.
        const CLOSE: f64 = 8.0;
        let (process, wanted) = screen::owner_of(window)?;
        // SAFETY: a process that is gone does not answer.
        let app = unsafe { CFRetained::from_raw(AXUIElementCreateApplication(process)?) };
        self.ask_to_tell(process, &app);
        let windows = self.elements(&app, &self.names.windows).into_iter().map(|(w, at)| (w, distance(at, wanted)));
        windows.filter(|w| w.1 <= CLOSE).min_by(|a, b| a.1.total_cmp(&b.1)).map(|w| w.0)
    }

    fn inside(&mut self, part: &Element) -> Vec<(Element, Rect)> {
        let area = self.displays.bounds();
        let parts = self.elements(part, &self.names.children).into_iter();
        parts.map(|(part, at)| (part, self.displays.pixels_of(at).offset(-area.l, -area.t))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_is_known_by_what_is_inside_it() {
        let folder = std::env::temp_dir().join(format!("snaplite-test-{}-frameworks", std::process::id()));
        let make = |path: &str| fs::create_dir_all(folder.join(path)).unwrap();
        make("browser/Some Framework.framework/Versions/Current/Helpers/Some Helper (Renderer).app");
        make("electron/Electron Framework.framework/Versions/Current/Helpers/chrome_crashpad_handler");
        make("electron/Some Helper (Renderer).app");
        let known = ["browser", "electron", "nothing"].map(|app| has_renderer(&folder.join(app)));
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(known, [true, false, false]);
    }

    #[test]
    fn apps_cannot_say_nonsense() {
        let at = |x, y, w, h| CGRect::new(CGPoint::new(x, y), CGSize::new(w, h));
        assert!(is_sound(at(-1512.0, 0.0, 100.0, 20.0)));
        assert!(!is_sound(at(0.0, 0.0, 0.0, 20.0)));
        assert!(!is_sound(at(f64::NAN, 0.0, 10.0, 20.0)));
        assert!(!is_sound(at(0.0, 0.0, f64::INFINITY, 20.0)));
        assert_eq!(distance(at(0.0, 0.0, 10.0, 10.0), at(1.0, 0.0, 10.0, 12.0)), 4.0);
    }
}
