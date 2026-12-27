//! The icon in the menu bar. A click opens its menu; while recording it stops, and a right click opens the menu.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject};
use objc2::{MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSEventMask, NSEventModifierFlags, NSEventType, NSMenu, NSMenuDelegate, NSMenuItem, NSSquareStatusItemLength,
    NSStatusBar, NSStatusItem,
};
use objc2_foundation::{NSObjectProtocol, NSString};
use snaplite_core::icons::Glyph;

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
            menu::fill(menu, &app::menu(), self, sel!(choose:));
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

thread_local!(static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) });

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
