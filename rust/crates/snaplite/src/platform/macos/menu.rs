//! Menus of the system, with the icons of SnapLite.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{AnyThread, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSControlStateValueOff, NSControlStateValueOn, NSEvent, NSEventModifierFlags, NSImage, NSMenu, NSMenuItem};
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSObjectProtocol, NSString};
use snaplite_core::app::hotkey::{Hotkey, Modifiers};
use snaplite_core::icons::{self, Glyph};
use snaplite_core::input::Key;
use snaplite_core::pixels::Bitmap;

use super::{main_thread, picture};

/// The size of an icon beside an entry, in points.
const ICON: i32 = 18;

pub struct Entry {
    /// 0 for a line between others.
    pub id: isize,
    text: String,
    icon: Option<Glyph>,
    key: Hotkey,
    is_checked: bool,
}

impl Entry {
    pub fn new(id: isize, text: &str, icon: Option<Glyph>) -> Self {
        Self { id, text: text.to_owned(), icon, key: Hotkey::default(), is_checked: false }
    }

    pub fn line() -> Self {
        Self::new(0, "", None)
    }

    pub fn key(self, key: Hotkey) -> Self {
        Self { key, ..self }
    }

    pub fn checked(self, is_checked: bool) -> Self {
        Self { is_checked, ..self }
    }
}

/// Black on nothing: macOS gives it the colour that fits.
pub fn image(glyph: Glyph, size: i32) -> Option<Retained<NSImage>> {
    let pixels = 2 * size;
    let mut picture = Bitmap::new(pixels, pixels);
    picture.copy_from_slice(&icons::picture(glyph, pixels, 0xFF00_0000));
    let image = picture::image_of(picture, true)?;
    let image = NSImage::initWithCGImage_size(NSImage::alloc(), &image, CGSize::new(size as f64, size as f64));
    image.setTemplate(true);
    Some(image)
}

/// The key as menus want it: the character that it types.
fn character(key: Key) -> Option<char> {
    match key {
        Key::Char(c) => Some(c.to_ascii_lowercase()),
        Key::F(n) => char::from_u32(0xF704 + n as u32 - 1),
        Key::Space => Some(' '),
        Key::Escape => Some('\u{1b}'),
        _ => None,
    }
}

fn held(m: Modifiers) -> NSEventModifierFlags {
    let all = [
        (m.ctrl, NSEventModifierFlags::Control),
        (m.shift, NSEventModifierFlags::Shift),
        (m.alt, NSEventModifierFlags::Option),
        (m.win, NSEventModifierFlags::Command),
    ];
    all.iter().filter(|h| h.0).fold(NSEventModifierFlags::empty(), |all, h| all | h.1)
}

/// Puts the entries in a menu, in place of those that are there. A click on one calls `action` of the target.
pub fn fill(menu: &NSMenu, entries: &[Entry], target: &AnyObject, action: Sel) {
    let thread = main_thread();
    menu.removeAllItems();
    for entry in entries {
        if entry.id == 0 {
            menu.addItem(&NSMenuItem::separatorItem(thread));
            continue;
        }
        let key = entry.key.key.and_then(character).map_or(String::new(), String::from);
        // SAFETY: the target has this method, and lives as long as the menu.
        let item = unsafe {
            let item =
                menu.addItemWithTitle_action_keyEquivalent(&NSString::from_str(&entry.text), Some(action), &NSString::from_str(&key));
            item.setTarget(Some(target));
            item
        };
        item.setTag(entry.id);
        item.setKeyEquivalentModifierMask(held(entry.key.modifiers));
        item.setImage(entry.icon.and_then(|glyph| image(glyph, ICON)).as_deref());
        item.setState(if entry.is_checked { NSControlStateValueOn } else { NSControlStateValueOff });
    }
}

define_class!(
    /// Remembers what was clicked.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<isize>]
    #[name = "SnapLiteChooser"]
    struct Chooser;

    unsafe impl NSObjectProtocol for Chooser {}

    impl Chooser {
        #[unsafe(method(choose:))]
        fn choose(&self, item: &NSMenuItem) {
            self.ivars().set(item.tag());
        }
    }
);

use objc2::DefinedClass;

/// Shows a menu at the mouse and waits. Returns the entry that was chosen, or 0.
pub fn show(entries: &[Entry]) -> isize {
    let thread = main_thread();
    let chooser = Chooser::alloc(thread).set_ivars(Cell::new(0));
    // SAFETY: that is how an object is made.
    let chooser: Retained<Chooser> = unsafe { msg_send![super(chooser), init] };
    let menu = NSMenu::new(thread);
    fill(&menu, entries, &chooser, sel!(choose:));
    menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
    chooser.ivars().get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_what_menus_want() {
        assert_eq!(character(Key::Char('S')), Some('s'));
        assert_eq!(character(Key::F(1)), Some('\u{F704}'));
        assert_eq!(character(Key::F(12)), Some('\u{F70F}'));
        assert_eq!(character(Key::Insert), None);
        assert_eq!(held(Modifiers::SHIFT | Modifiers::WIN), NSEventModifierFlags::Shift | NSEventModifierFlags::Command);
    }
}
