//! The icon in the menu bar. A click opens its menu; while recording it stops, and a right click opens the menu.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{MainThreadOnly, Message, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSMenu, NSMenuDelegate, NSMenuItem, NSSquareStatusItemLength,
    NSStatusBar, NSStatusItem,
};
use objc2_foundation::{NSObjectProtocol, NSString};
use snaplite_core::icons::Glyph;

use super::event_loop::Timer;
use super::{app, main_thread, menu};

/// The height of an icon in the menu bar with the space around it, in points. What is drawn takes about 16 of them, as much as
/// the icons of other apps.
const SIZE: i32 = 22;

define_class!(
    /// Has the entries, and hears about clicks.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnapLiteMenuTarget"]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    unsafe impl NSMenuDelegate for Target {
        /// The menu is about to open.
        #[unsafe(method(menuNeedsUpdate:))]
        fn fill(&self, menu: &NSMenu) {
            app::on_menu_opening();
            menu::fill(menu, &app::menu(), self, sel!(choose:));
        }

        #[unsafe(method(menu:willHighlightItem:))]
        fn highlight(&self, _: &NSMenu, entry: Option<&NSMenuItem>) {
            app::on_menu_highlight(entry.filter(|e| e.isEnabled()).map_or(0, |e| e.tag()));
        }

        /// macOS sends a choice only once the menu has faded out, a quarter of a second after the click, and the menu keeps the
        /// events to itself meanwhile. So the mouse button is looked at while the menu is open.
        #[unsafe(method(menuWillOpen:))]
        fn opened(&self, menu: &NSMenu) {
            OPEN.set(Some(menu.retain()));
            WAS_DOWN.set(NSEvent::pressedMouseButtons() & 1 != 0);
            PRESSED_ON.set(0);
            watch_clicks();
        }

        #[unsafe(method(menuDidClose:))]
        fn closed(&self, _: &NSMenu) {
            OPEN.take();
            WATCH.with(Timer::stop);
        }
    }

    impl Target {
        #[unsafe(method(choose:))]
        fn choose(&self, entry: &NSMenuItem) {
            app::choose(entry.tag());
        }

        /// Only while recording: else the menu opens by itself.
        #[unsafe(method(click:))]
        fn click(&self, _: Option<&AnyObject>) {
            let event = NSApplication::sharedApplication(main_thread()).currentEvent();
            let wants_menu = event.is_some_and(|e| {
                e.r#type() == NSEventType::RightMouseUp || e.modifierFlags().contains(NSEventModifierFlags::Control)
            });
            if wants_menu { open_menu() } else { app::on_stop_click() }
        }
    }
);

struct Tray {
    item: Retained<NSStatusItem>,
    menu: Retained<NSMenu>,
    /// Neither the menu nor its entries keep it alive.
    _target: Retained<Target>,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
    /// The menu while it is open.
    static OPEN: RefCell<Option<Retained<NSMenu>>> = const { RefCell::new(None) };
    static WATCH: Timer = const { Timer::new() };
    static WAS_DOWN: Cell<bool> = const { Cell::new(false) };
    /// The entry under the mouse when the button was last seen down.
    static PRESSED_ON: Cell<isize> = const { Cell::new(0) };
}

/// How often the mouse button is looked at while the menu is open, in milliseconds.
const LOOK_MS: u32 = 10;

/// Once the button goes up on an entry that captures, the menu is closed without fading, and the capture begins.
fn watch_clicks() {
    WATCH.with(|t| {
        t.start(LOOK_MS, || {
            let Some(menu) = OPEN.with_borrow(Clone::clone) else { return };
            let is_down = NSEvent::pressedMouseButtons() & 1 != 0;
            let is_up_now = WAS_DOWN.replace(is_down) && !is_down;
            // What is under the mouse while the button is held: once it goes up, the menu lets go of the entry by itself.
            let entry = menu.highlightedItem().filter(|e| e.isEnabled()).map_or(0, |e| e.tag());
            let held = if is_down { PRESSED_ON.replace(entry) } else { PRESSED_ON.get() };
            if is_up_now && app::on_menu_click(if held != 0 { held } else { entry }) {
                menu.cancelTrackingWithoutAnimation();
                return;
            }
            watch_clicks();
        });
    });
}

fn create() -> Tray {
    let thread = main_thread();
    // SAFETY: that is how an object is made.
    let target: Retained<Target> = unsafe { msg_send![Target::alloc(thread), init] };
    let menu = NSMenu::new(thread);
    menu.setDelegate(Some(ProtocolObject::from_ref(&*target)));
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
    if let Some(button) = item.button(thread) {
        // SAFETY: the target has this method, and lives as long as the program.
        unsafe {
            button.setTarget(Some(&target));
            button.setAction(Some(sel!(click:)));
        }
        button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
    }
    Tray { item, menu, _target: target }
}

/// Shows the icon, or changes it.
pub fn show(tip: &str, is_recording: bool) {
    TRAY.with_borrow_mut(|tray| {
        let Tray { item, menu, .. } = tray.get_or_insert_with(create);
        // With a menu, a click opens that and nothing else.
        item.setMenu(if is_recording { None } else { Some(menu) });
        if let Some(button) = item.button(main_thread()) {
            button.setImage(menu::image(if is_recording { Glyph::Stop } else { Glyph::Region }, SIZE).as_deref());
            button.setToolTip(Some(&NSString::from_str(&format!("SnapLite: {tip}"))));
        }
    });
}

fn open_menu() {
    let Some((item, menu)) = TRAY.with_borrow(|t| t.as_ref().map(|t| (t.item.clone(), t.menu.clone()))) else { return };
    item.setMenu(Some(&menu));
    if let Some(button) = item.button(main_thread()) {
        // SAFETY: nobody has to be named as the one who clicks. It comes back once the menu is closed.
        unsafe { button.performClick(None) };
    }
    item.setMenu(None);
}
