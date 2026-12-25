//! Global shortcuts, by the only part of Carbon that has no successor. It needs no permission, unlike watching the keyboard.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::{NonNull, null, null_mut};

use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use snaplite_core::app::hotkey::Hotkey;

use super::{event_loop, keys};

type Ref = *mut c_void;

#[repr(C)]
struct EventKind {
    class: u32,
    kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

type Handler = extern "C" fn(Ref, Ref, Ref) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Ref;
    fn InstallEventHandler(target: Ref, handler: Handler, count: usize, kinds: *const EventKind, data: Ref, installed: *mut Ref) -> i32;
    fn GetEventParameter(event: Ref, name: u32, kind: u32, found: *mut u32, size: usize, written: *mut usize, to: *mut c_void) -> i32;
    fn RegisterEventHotKey(code: u32, modifiers: u32, id: HotKeyId, target: Ref, options: u32, registered: *mut Ref) -> i32;
    fn UnregisterEventHotKey(registered: Ref) -> i32;
    fn CopySymbolicHotKeys(all: *mut *const CFArray) -> i32;
}

const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const PRESSED: u32 = 5;
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const HOT_KEY_ID: u32 = u32::from_be_bytes(*b"hkid");
const SIGNATURE: u32 = u32::from_be_bytes(*b"Snap");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Region,
    Screen,
    Record,
    /// Only held while something is recorded.
    Pause,
}

const ALL: [Shortcut; 4] = [Shortcut::Region, Shortcut::Screen, Shortcut::Record, Shortcut::Pause];

thread_local! {
    static TAKEN: RefCell<Vec<(Shortcut, Ref)>> = const { RefCell::new(Vec::new()) };
    static LISTENER: Cell<Option<fn(Shortcut)>> = const { Cell::new(None) };
}

/// Has to be called once, before any shortcut is taken.
pub fn listen(listener: fn(Shortcut)) {
    LISTENER.set(Some(listener));
    let kinds = [EventKind { class: KEYBOARD, kind: PRESSED }];
    // SAFETY: the handler stays as long as the program.
    unsafe { InstallEventHandler(GetApplicationEventTarget(), on_event, kinds.len(), kinds.as_ptr(), null_mut(), null_mut()) };
}

extern "C" fn on_event(_: Ref, event: Ref, _: Ref) -> i32 {
    let mut id = HotKeyId::default();
    // SAFETY: there is room for what is asked for.
    let result = unsafe {
        let to = (&raw mut id).cast();
        GetEventParameter(event, DIRECT_OBJECT, HOT_KEY_ID, null_mut(), size_of::<HotKeyId>(), null_mut(), to)
    };
    if result == 0
        && id.signature == SIGNATURE
        && let Some(&shortcut) = ALL.get(id.id as usize)
    {
        // Afterwards: what it does may wait for a dialog, and no other shortcut would come meanwhile.
        event_loop::post(move || {
            if let Some(listener) = LISTENER.get() {
                listener(shortcut);
            }
        });
    }
    0
}

/// Whether macOS does something of its own with it, such as a picture of the screen: that one comes first. macOS says nothing of
/// what other apps have.
fn is_of_system(code: u16, modifiers: u32) -> bool {
    let mut list: *const CFArray = null();
    // SAFETY: there is room for the answer, which has to be given back.
    let list = unsafe {
        CopySymbolicHotKeys(&mut list);
        let Some(list) = NonNull::new(list.cast_mut()) else { return false };
        CFRetained::<CFArray<CFDictionary<CFString, CFType>>>::from_raw(list.cast())
    };
    list.iter().any(|key| {
        let about = |name| key.get(&CFString::from_static_str(name));
        let number = |name| about(name).and_then(|n| n.downcast::<CFNumber>().ok()).and_then(|n| n.as_i64());
        let is_on = about("enabled").and_then(|b| b.downcast::<CFBoolean>().ok()).is_some_and(|b| b.as_bool());
        is_on && number("code") == Some(code.into()) && number("modifiers") == Some(modifiers.into())
    })
}

/// Returns false when it cannot be had.
pub fn take(shortcut: Shortcut, hotkey: Hotkey) -> bool {
    let Some(code) = hotkey.key.and_then(keys::code_of) else { return !hotkey.is_set() };
    let m = hotkey.modifiers;
    let held = [(m.win, 0x100), (m.shift, 0x200), (m.alt, 0x800), (m.ctrl, 0x1000)];
    let modifiers = held.iter().filter(|h| h.0).map(|h| h.1).sum();
    if is_of_system(code, modifiers) {
        return false;
    }
    let mut registered = null_mut();
    // SAFETY: there is room for what comes back.
    let result = unsafe {
        let id = HotKeyId { signature: SIGNATURE, id: shortcut as u32 };
        RegisterEventHotKey(code.into(), modifiers, id, GetApplicationEventTarget(), 0, &mut registered)
    };
    if result == 0 {
        TAKEN.with_borrow_mut(|all| all.push((shortcut, registered)));
    }
    result == 0
}

pub fn drop(shortcut: Shortcut) {
    give_back(|taken| taken == shortcut);
}

pub fn drop_all() {
    give_back(|_| true);
}

fn give_back(which: impl Fn(Shortcut) -> bool) {
    let gone: Vec<_> = TAKEN.with_borrow_mut(|all| all.extract_if(.., |taken| which(taken.0)).collect());
    // SAFETY: each comes from `take` and is given back once.
    gone.into_iter().for_each(|(_, registered)| _ = unsafe { UnregisterEventHotKey(registered) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_of_the_system_are_known() {
        const COMMAND: u32 = 0x100;
        // ⌘Tab, which nobody can change, is not in the list; a key without a meaning never is.
        assert!(!is_of_system(0x50, COMMAND | 0x200 | 0x800 | 0x1000));
    }

    #[test]
    fn every_shortcut_is_found_by_its_number() {
        assert!(ALL.iter().enumerate().all(|(i, &s)| s as usize == i));
    }
}
