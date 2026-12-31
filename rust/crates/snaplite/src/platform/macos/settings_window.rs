//! The window for the settings, and the one that says that SnapLite runs. What is in them is shared with other systems; here is the
//! window around it.

use std::cell::{Cell, RefCell};
use std::ops::Range;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSBackingStoreType, NSColorSpace, NSWindow, NSWindowDelegate, NSWindowStyleMask};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSNotification, NSObjectProtocol, NSString};
use snaplite_core::geometry::Rect;
use snaplite_core::input::{Cursor, Key};
use snaplite_core::pixels::Bitmap;
use snaplite_core::strings;

use super::clipboard::{self, Content};
use super::event_loop::{self, Timer};
use super::keys::Press;
use super::screen::{self, Displays};
use super::view::{self as views, At, Mouse, Owner, Typing};
use super::{app, appearance, autostart, desktop_shortcut, dialog, files, main_thread, permission, trim_memory};
use crate::app_icon::app_icon;
use crate::settings_layout::{Desktop, Page};
use crate::settings_view::{Pressed, Request, View};
use crate::state::{self, settings};
use crate::{error_log, update};

const CARET_MS: u32 = 530;

struct Window {
    window: Retained<NSWindow>,
    shown: Retained<views::View>,
    /// The window does not keep it alive.
    _delegate: Retained<Delegate>,
    view: View,
    desktop: Desktop,
    /// Whether the keyboard belongs to it.
    is_active: bool,
    /// Whether it had taken over all shortcuts when it was looked at last.
    records: bool,
}

thread_local! {
    static CURRENT: RefCell<Option<Window>> = const { RefCell::new(None) };
    static CARET: Timer = const { Timer::new() };
    /// Whether it is the input method itself that changes the text.
    static IS_WRITING: Cell<bool> = const { Cell::new(false) };
    /// The whole window as it is painted: it comes in parts, and is thrown away afterwards.
    static PAINTED: RefCell<Option<Bitmap>> = const { RefCell::new(None) };
}

define_class!(
    /// Hears what happens to the window.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnapLiteWindowDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowShouldClose:))]
        fn should_close(&self, _: &NSWindow) -> bool {
            close();
            false
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn became_key(&self, _: &NSNotification) {
            set_active(true);
        }

        #[unsafe(method(windowDidResignKey:))]
        fn resigned_key(&self, _: &NSNotification) {
            set_active(false);
        }
    }
);

/// `None` when there is no window.
fn with<R>(use_it: impl FnOnce(&mut Window) -> R) -> Option<R> {
    CURRENT.with(|current| current.try_borrow_mut().ok()?.as_mut().map(use_it))
}

fn window() -> Option<Retained<NSWindow>> {
    with(|w| w.window.clone())
}

/// Whether the settings are open, not the start window.
pub fn is_open() -> bool {
    with(|w| !w.view.is_start()).unwrap_or(false)
}

fn to_front() {
    // Without a place in the Dock, SnapLite would stay behind the app that is in use.
    super::be_the_active_app();
    if let Some(window) = window() {
        window.makeKeyAndOrderFront(None);
        window.orderFrontRegardless();
    }
}

pub fn open(page: Page, desktop: Desktop) {
    if is_open() {
        if page != Page::Pictures {
            act(|view| view.show_page(page));
        }
        return to_front();
    }
    close_start();
    create(strings::settings_title(), desktop.clone(), |scale| View::settings(page, scale, autostart::is_on(), desktop));
}

/// Tells that SnapLite runs, what to press and where to find it. Settings that are open come to the front instead.
pub fn open_start(desktop: Desktop) {
    if window().is_some() {
        show_desktop(desktop);
        return to_front();
    }
    create("SnapLite", desktop.clone(), |scale| View::start(scale, autostart::is_on(), desktop, &autostart::program()));
}

/// Returns the number of the window, which macOS may still show for a moment.
pub fn close_start() -> Option<u32> {
    let window = window().filter(|_| !is_open())?;
    close();
    Some(window.windowNumber() as u32)
}

/// In points.
fn size_of(view: &View, scale: f64) -> CGSize {
    let (width, height) = view.size();
    CGSize::new(width as f64 / scale, height as f64 / scale)
}

fn create(title: &str, desktop: Desktop, view: impl FnOnce(f32) -> View) {
    let displays = Displays::now();
    let mouse = screen::mouse(&displays);
    let Some(display) = displays.with_most_of(Rect::at(mouse)) else { return };
    let view = view(display.scale as f32);
    let inside = CGRect::new(CGPoint::ZERO, size_of(&view, display.scale));
    let shown = views::View::new(Box::new(Shown), inside);
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
    // SAFETY: whoever has the window, not AppKit, gives it back.
    let window = unsafe {
        let buffered = NSBackingStoreType::Buffered;
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(main_thread()), inside, style, buffered, false);
        window.setReleasedWhenClosed(false);
        window
    };
    window.setTitle(&NSString::from_str(title));
    window.setColorSpace(Some(&NSColorSpace::sRGBColorSpace()));
    window.setContentView(Some(&shown));
    window.makeFirstResponder(Some(&shown));
    // SAFETY: that is how an object is made.
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(main_thread()), init] };
    window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    let (place, frame) = (displays.to_app_kit(display.work_pixels()), window.frame());
    let middle = |start: f64, room: f64, length: f64| (start + (room - length) / 2.0).round();
    window.setFrameOrigin(CGPoint::new(
        middle(place.origin.x, place.size.width, frame.size.width),
        middle(place.origin.y, place.size.height, frame.size.height),
    ));
    CURRENT.set(Some(Window { window, shown, _delegate: delegate, view, desktop, is_active: false, records: false }));
    to_front();
    blink();
}

fn close() {
    let Some(window) = CURRENT.take() else { return };
    CARET.with(Timer::stop);
    if window.records {
        app::resume_hotkeys();
    }
    // What was only tried out is taken back.
    let (theme, language) = settings(|s| (s.theme, s.language));
    appearance::choose(theme);
    strings::set_language(language);
    views::set_cursor(Cursor::Arrow);
    window.window.orderOut(None);
    window.window.close();
    // It may be in the middle of telling about the click that closed it.
    let gone = Gone(window);
    GONE.set(Some(gone));
    event_loop::post(|| {
        drop(GONE.take());
        trim_memory();
    });
}

struct Gone(#[expect(dead_code, reason = "only there to be dropped later")] Window);
thread_local!(static GONE: RefCell<Option<Gone>> = const { RefCell::new(None) });

/// Something else is missing now, or works by now.
fn show_desktop(desktop: Desktop) {
    if with(|w| w.view.is_start()) == Some(true) {
        refresh(desktop);
    }
}

pub fn refresh(desktop: Desktop) {
    if with(|w| w.desktop != desktop) == Some(true) {
        with(|w| w.desktop = desktop.clone());
        act(|view| view.show_desktop(desktop));
    }
}

/// The size may be another one too: its top edge stays where it is.
fn repaint() {
    let Some((window, shown, size)) = with(|w| {
        w.view.take_dirty();
        (w.window.clone(), w.shown.clone(), size_of(&w.view, w.shown.scale()))
    }) else {
        return;
    };
    if window.contentLayoutRect().size != size {
        let before = window.frame();
        let mut frame = window.frameRectForContentRect(CGRect::new(before.origin, size));
        frame.origin = CGPoint::new(before.origin.x, before.max().y - frame.size.height);
        window.setFrame_display(frame, false);
    }
    shown.repaint_all();
}

fn blink() {
    CARET.with(|t| {
        t.start(CARET_MS, || {
            if with(|w| w.is_active && w.view.is_typing()) == Some(true) {
                act(View::blink_caret);
            }
            if window().is_some() {
                blink();
            }
        });
    });
}

/// Tells the view something, then shows what changed and does what it asks for.
fn act(tell: impl FnOnce(&mut View)) {
    let Some((requests, left)) = with(|w| {
        let was_composing = w.view.is_composing();
        tell(&mut w.view);
        // The user went elsewhere in the middle of a word.
        let left = was_composing && !w.view.is_composing() && !IS_WRITING.get();
        (w.view.take_requests(), left.then(|| w.shown.clone()))
    }) else {
        return;
    };
    if let Some(shown) = left {
        shown.leave_draft();
    }
    follow_keyboard();
    requests.into_iter().for_each(perform);
    if with(|w| w.view.take_dirty()) == Some(true) {
        repaint();
    }
}

/// Every key goes to a box that waits for a shortcut, also those that SnapLite has now.
fn follow_keyboard() {
    let changed = with(|w| {
        let records = w.is_active && w.view.is_recording_shortcut();
        (std::mem::replace(&mut w.records, records) != records).then_some(records)
    });
    match changed.flatten() {
        Some(true) => app::suspend_hotkeys(),
        Some(false) => app::resume_hotkeys(),
        None => {}
    }
}

fn perform(request: Request) {
    match request {
        Request::Close => close(),
        Request::Save(starts_alone) => save(starts_alone),
        Request::SaveNow => {
            app::save_settings();
            app::on_settings_saved();
        }
        Request::Autostart(on) => autostart::set(on),
        Request::Shortcut(on) => desktop_shortcut::set(on),
        Request::Allow(what) => permission::ask(what),
        Request::ListKeys(_) => {} // every app can have shortcuts
        Request::Theme(theme) => {
            appearance::choose(theme);
            repaint();
        }
        Request::Language => {
            if let Some((window, false)) = with(|w| (w.window.clone(), w.view.is_start())) {
                window.setTitle(&NSString::from_str(strings::settings_title()));
            }
            repaint();
        }
        Request::Browse(id, start) => {
            if let Some(folder) = files::pick_folder(&start) {
                act(|view| view.folder_chosen(id, &folder));
            }
            to_front();
        }
        Request::OpenWeb(page) => files::open_page(&page),
        Request::Update => update::press(),
        Request::Warn(text) => {
            repaint();
            dialog::message(&text);
            to_front();
        }
        Request::RecordShortcut(_) => {} // seen by `follow_keyboard`, which also knows whether the window is in use
        Request::TryCapture => app::try_capture(),
        Request::OpenSettings(page) => app::open_settings(page),
        Request::ShowProgram => files::show(&autostart::program()),
        Request::Paste => {
            if let Some(text) = clipboard::read_text() {
                act(|view| view.insert(&text));
            }
        }
        Request::Copy(text) => _ = Content::Text(text).hand_over(),
    }
}

fn save(starts_alone: Option<bool>) {
    if let Some(on) = starts_alone {
        autostart::set(on);
    }
    if let Err(e) = state::save() {
        error_log::log(&format!("settings: {e}"));
        return dialog::message(&e.to_string());
    }
    // A click on the button has left the box for a shortcut, and that took the old shortcuts again.
    let has_old_ones = with(|w| !w.records) == Some(true);
    close();
    if has_old_ones {
        app::resume_hotkeys();
    }
    app::on_settings_saved();
}

fn set_active(on: bool) {
    if with(|w| std::mem::replace(&mut w.is_active, on) != on) == Some(true) {
        follow_keyboard();
        if on {
            show_desktop(app::desktop()); // the user may come from System Settings
        }
        repaint();
    }
}

/// What the view in the window shows, and whom it tells.
struct Shown;

impl Owner for Shown {
    fn paint(&self, area: Rect, to: &mut Bitmap) {
        PAINTED.with_borrow_mut(|painted| {
            let painted = painted.get_or_insert_with(|| {
                let whole = with(|w| {
                    let (width, height) = w.view.size();
                    let mut picture = Bitmap::new(width, height);
                    w.view.paint(&mut picture.surface(), appearance::colors(), app_icon);
                    picture
                });
                whole.unwrap_or_else(|| Bitmap::new(1, 1))
            });
            let seen = area.intersect(painted.bounds());
            for y in seen.t..seen.b {
                let row = painted.row(seen.l, y, seen.width());
                to.surface_for(area).row(seen.l, y, seen.width()).copy_from_slice(row);
            }
        });
    }

    fn painted(&self) {
        PAINTED.set(None);
    }

    fn mouse(&self, what: Mouse, at: At) {
        match what {
            Mouse::Move => act(|view| view.mouse_move(at.view)),
            Mouse::Down => act(|view| view.mouse_down(at.view)),
            Mouse::Up => act(|view| view.mouse_up(at.view)),
            Mouse::Left => act(View::mouse_left),
            Mouse::RightUp | Mouse::Wheel(_) => {}
        }
        // It may be closed by now.
        let cursor = with(|w| w.view.cursor()).filter(|_| what != Mouse::Left);
        views::set_cursor(cursor.unwrap_or(Cursor::Arrow));
    }

    fn key(&self, press: Press) -> bool {
        let Press { key, modifiers, is_tab, is_repeated, .. } = press;
        let Some((records, types)) = with(|w| (w.records, w.view.is_typing())) else { return false };
        if modifiers.is_command() && !records {
            match key {
                Some(Key::Char('W')) => {
                    close();
                    return true;
                }
                Some(Key::Char('A' | 'C' | 'V' | 'X')) if types => {}
                _ => return false,
            }
        }
        act(|view| view.key_down(Pressed { key, modifiers, is_tab, is_repeated, text: None }));
        true
    }

    fn typing(&self) -> Option<Typing> {
        with(|w| w.view.typed().map(|(text, caret, draft)| Typing { text: text.to_owned(), caret, draft })).flatten()
    }

    fn write(&self, part: Range<usize>, text: &str, is_draft: bool) {
        IS_WRITING.set(true);
        act(|view| view.replace_typed(part, text, is_draft));
        IS_WRITING.set(false);
    }

    fn caret(&self) -> CGRect {
        with(|w| (w.shown.clone(), w.view.caret_place())).map_or(CGRect::ZERO, |(shown, at)| shown.on_screen(at))
    }

    fn looks_changed(&self) {
        let is_shown = with(|w| {
            let scale = w.shown.scale() as f32;
            w.view.set_scale(scale);
        });
        if is_shown.is_some() {
            repaint();
        }
    }
}
