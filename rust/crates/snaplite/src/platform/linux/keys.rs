//! What the keys of the keyboard mean. X11 has a number for every key and says which characters are printed on it.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use snaplite_core::app::hotkey::Modifiers;
use snaplite_core::input::{Held, Key};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, KeyButMask, KeyPressEvent, KeyReleaseEvent};

use super::library::library;
use super::{event_loop, x};

library!(Characters, [c"libxkbcommon.so.0"], {
    fn xkb_keysym_to_utf32(u32) -> u32;
    fn xkb_context_new(i32) -> *mut c_void;
    fn xkb_compose_table_new_from_locale(*mut c_void, *const std::ffi::c_char, i32) -> *mut c_void;
    fn xkb_compose_state_new(*mut c_void, i32) -> *mut c_void;
    fn xkb_compose_state_feed(*mut c_void, u32) -> i32;
    fn xkb_compose_state_get_status(*mut c_void) -> i32;
    fn xkb_compose_state_get_one_sym(*mut c_void) -> u32;
    fn xkb_compose_state_reset(*mut c_void);
});

const NAMED: [(Key, u32); 26] = [
    (Key::Escape, 0xFF1B),
    (Key::Enter, 0xFF0D),
    (Key::Space, 0x20),
    (Key::Backspace, 0xFF08),
    (Key::Delete, 0xFFFF),
    (Key::Insert, 0xFF63),
    (Key::Left, 0xFF51),
    (Key::Right, 0xFF53),
    (Key::Up, 0xFF52),
    (Key::Down, 0xFF54),
    (Key::Home, 0xFF50),
    (Key::End, 0xFF57),
    (Key::PageUp, 0xFF55),
    (Key::PageDown, 0xFF56),
    (Key::PrintScreen, 0xFF61),
    (Key::Pause, 0xFF13),
    (Key::ScrollLock, 0xFF14),
    // Of the number pad. Those with a second meaning are only found while Num Lock is off.
    (Key::Enter, 0xFF8D),
    (Key::Delete, 0xFF9F),
    (Key::Insert, 0xFF9E),
    (Key::Left, 0xFF96),
    (Key::Right, 0xFF98),
    (Key::Up, 0xFF97),
    (Key::Down, 0xFF99),
    (Key::Home, 0xFF95),
    (Key::End, 0xFF9C),
];
/// Print with Alt, which some keyboards have as a key of its own.
const SYS_REQ: u32 = 0xFF15;
pub const TAB: u32 = 0xFF09;
pub const TAB_BACK: u32 = 0xFE20;

/// `None` for keys that mean nothing to SnapLite.
fn from_symbol(symbol: u32) -> Option<Key> {
    match symbol {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(symbol).map(Key::Char),
        0x61..=0x7A => char::from_u32(symbol - 0x20).map(Key::Char),
        0xFFB0..=0xFFB9 => char::from_u32(symbol - 0xFFB0 + 0x30).map(Key::Char),
        0xFFBE..=0xFFD5 => Some(Key::F((symbol - 0xFFBD) as u8)),
        SYS_REQ => Some(Key::PrintScreen),
        _ => NAMED.iter().find(|n| n.1 == symbol).map(|n| n.0),
    }
}

fn to_symbol(key: Key) -> u32 {
    match key {
        Key::Char(c) => c.to_ascii_lowercase() as u32,
        Key::F(n) => 0xFFBD + n as u32,
        _ => NAMED.iter().find(|n| n.0 == key).map_or(0, |n| n.1),
    }
}

/// The name that the desktop has for a key, in descriptions of shortcuts.
pub fn name_of(key: Key) -> String {
    match key {
        Key::Char(c) => c.to_ascii_lowercase().to_string(),
        Key::F(n) => format!("F{n}"),
        Key::Space => "space".into(),
        Key::PrintScreen => "Print".into(),
        Key::PageUp => "Page_Up".into(),
        Key::PageDown => "Page_Down".into(),
        Key::ScrollLock => "Scroll_Lock".into(),
        other => format!("{other:?}"),
    }
}

/// Which characters are on which key.
struct Layout {
    first: u8,
    per_key: usize,
    symbols: Vec<u32>,
    num_lock: u16,
}

thread_local! {
    static LAYOUT: RefCell<Option<Rc<Layout>>> = const { RefCell::new(None) };
    /// The key that was let go last, and when.
    static LET_GO: Cell<(u8, u32)> = const { Cell::new((0, 0)) };
    static IS_HELD: Cell<u8> = const { Cell::new(0) };
    /// What puts an accent and the letter after it together.
    static COMPOSER: Cell<Option<*mut c_void>> = const { Cell::new(None) };
}

/// The user chose another one.
pub fn forget_layout() {
    LAYOUT.set(None);
}

fn layout() -> Rc<Layout> {
    LAYOUT.with_borrow_mut(|kept| kept.get_or_insert_with(|| Rc::new(Layout::read())).clone())
}

impl Layout {
    fn read() -> Self {
        let x = x();
        let (first, last) = (x.conn.setup().min_keycode, x.conn.setup().max_keycode);
        let keys = x.conn.get_keyboard_mapping(first, last - first + 1).ok().and_then(|m| m.reply().ok());
        let (per_key, symbols) = keys.map_or((1, Vec::new()), |k| (k.keysyms_per_keycode.max(1) as usize, k.keysyms));
        let mut new = Self { first, per_key, symbols, num_lock: 0 };
        // Which of the eight modifiers Num Lock is, differs.
        if let Some(modifiers) = x.conn.get_modifier_mapping().ok().and_then(|m| m.reply().ok()) {
            let each = (modifiers.keycodes.len() / 8).max(1);
            let is_num_lock = |code: &u8| *code != 0 && new.of(*code).contains(&0xFF7F);
            if let Some(at) = modifiers.keycodes.chunks(each).position(|codes| codes.iter().any(is_num_lock)) {
                new.num_lock = 1 << at;
            }
        }
        new
    }

    fn of(&self, code: u8) -> &[u32] {
        let start = code.saturating_sub(self.first) as usize * self.per_key;
        self.symbols.get(start..start + self.per_key).unwrap_or_default()
    }

    /// The character for a key with what is held down.
    fn symbol(&self, code: u8, state: u16) -> u32 {
        let all = self.of(code);
        let at = |i: usize| all.get(i).copied().unwrap_or(0);
        let has = |mask: KeyButMask| state & u16::from(mask) != 0;
        let (shift, lock) = (has(KeyButMask::SHIFT), has(KeyButMask::LOCK));
        // Two groups with two characters each, then those with AltGr.
        let second_group = state >> 13 & 3 == 1;
        let base = if has(KeyButMask::MOD5) && at(4) != 0 {
            4
        } else if second_group && at(2) != 0 {
            2
        } else {
            0
        };
        let (plain, shifted) = (at(base), if at(base + 1) != 0 { at(base + 1) } else { at(base) });
        if self.num_lock != 0 && state & self.num_lock != 0 && (0xFF80..=0xFFBD).contains(&shifted) {
            return if shift { plain } else { shifted };
        }
        let is_letter = character(plain).is_some_and(char::is_alphabetic);
        if shift != (lock && is_letter) { capital(shifted) } else { plain }
    }

    /// The key as SnapLite names it: what is printed on it, whatever is held down, and in Latin letters if it has any.
    fn key(&self, code: u8, state: u16) -> Option<Key> {
        let all = self.of(code);
        let is_on_pad = all.iter().any(|s| (0xFF80..=0xFFBD).contains(s));
        if is_on_pad {
            return from_symbol(self.symbol(code, state));
        }
        let preferred = if state >> 13 & 3 == 1 { 2 } else { 0 };
        let order = [preferred, 0, 2, preferred + 1, 1, 3];
        order.iter().filter_map(|&i| all.get(i)).find_map(|&s| from_symbol(s))
    }

    /// The keys that a shortcut is on.
    fn codes(&self, key: Key) -> Vec<u8> {
        let wanted = to_symbol(key);
        let codes = self.symbols.chunks(self.per_key).enumerate().filter(|(_, s)| {
            // Digits are typed with Shift on some keyboards.
            s.iter().take(if matches!(key, Key::Char(_)) { 4 } else { 1 }).any(|&s| s == wanted)
        });
        codes.map(|(i, _)| self.first + i as u8).collect()
    }
}

/// Of keys that have only one letter, which stands for both.
fn capital(symbol: u32) -> u32 {
    if (0x61..=0x7A).contains(&symbol) { symbol - 0x20 } else { symbol }
}

/// What a key types.
pub fn character(symbol: u32) -> Option<char> {
    let found = match symbol {
        0x20..=0x7E | 0xA0..=0xFF => symbol,
        0x0100_0100..=0x0110_FFFF => symbol - 0x0100_0000,
        // SAFETY: this only looks into a table.
        _ => unsafe { (Characters::get()?.xkb_keysym_to_utf32)(symbol) },
    };
    char::from_u32(found).filter(|c| !c.is_control())
}

/// A key that was pressed.
#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub key: Option<Key>,
    pub held: Held,
    pub modifiers: Modifiers,
    /// Whether it comes again because it is held down.
    pub is_repeated: bool,
    /// What X11 calls the character.
    pub symbol: u32,
    pub code: u8,
    pub state: u16,
}

pub fn press(event: &KeyPressEvent) -> Press {
    x().time.set(event.time);
    let is_repeated = LET_GO.get() == (event.detail, event.time) || IS_HELD.get() == event.detail;
    IS_HELD.set(event.detail);
    Press { is_repeated, ..look_at(event) }
}

/// What a key is, whether it is pressed or released.
pub fn look_at(event: &KeyPressEvent) -> Press {
    let (code, state) = (event.detail, u16::from(event.state));
    let has = |mask: KeyButMask| state & u16::from(mask) != 0;
    let layout = layout();
    let modifiers =
        Modifiers { ctrl: has(KeyButMask::CONTROL), shift: has(KeyButMask::SHIFT), alt: has(KeyButMask::MOD1), win: has(KeyButMask::MOD4) };
    Press {
        key: layout.key(code, state),
        held: Held { command: modifiers.ctrl, shift: modifiers.shift },
        modifiers,
        is_repeated: false,
        symbol: layout.symbol(code, state),
        code,
        state,
    }
}

pub fn release(event: &KeyReleaseEvent) {
    LET_GO.set((event.detail, event.time));
    if !event_loop::is_pressed_again(event.detail, event.time) {
        IS_HELD.set(0);
    }
}

/// The window that had the keyboard is gone, and does not hear that a key is let go: such as the one that closed it.
pub fn forget_held() {
    IS_HELD.set(0);
}

impl Press {
    /// What it types. Accents wait for the letter that they go on.
    pub fn text(&self) -> Option<char> {
        if self.modifiers.ctrl || self.modifiers.alt || self.modifiers.win {
            return None;
        }
        const COMPOSING: i32 = 1;
        const COMPOSED: i32 = 2;
        const CANCELLED: i32 = 3;
        if let (Some(c), Some(state)) = (Characters::get(), composer()) {
            // SAFETY: the state lives as long as the program.
            unsafe {
                if (c.xkb_compose_state_feed)(state, self.symbol) == 1 {
                    match (c.xkb_compose_state_get_status)(state) {
                        COMPOSING => return None,
                        COMPOSED => {
                            let symbol = (c.xkb_compose_state_get_one_sym)(state);
                            (c.xkb_compose_state_reset)(state);
                            return character(symbol);
                        }
                        CANCELLED => {
                            (c.xkb_compose_state_reset)(state);
                            return None;
                        }
                        _ => {}
                    }
                }
            }
        }
        character(self.symbol)
    }
}

fn composer() -> Option<*mut c_void> {
    let state = COMPOSER.get().unwrap_or_else(|| {
        let new = || {
            let c = Characters::get()?;
            let named = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
            let locale = named("LC_ALL").or_else(|| named("LC_CTYPE")).or_else(|| named("LANG")).unwrap_or("C".into());
            let locale = std::ffi::CString::new(locale).ok()?;
            // SAFETY: what one call returns is what the next one wants; nothing is given back, as it stays until the end.
            unsafe {
                let context = (c.xkb_context_new)(0);
                let table = (!context.is_null()).then(|| (c.xkb_compose_table_new_from_locale)(context, locale.as_ptr(), 0))?;
                (!table.is_null()).then(|| (c.xkb_compose_state_new)(table, 0))
            }
        };
        new().unwrap_or(std::ptr::null_mut())
    });
    COMPOSER.set(Some(state));
    (!state.is_null()).then_some(state)
}

/// All that has to be watched for a shortcut: its keys, and what is held down with them, whether Caps Lock and Num Lock are on or not.
pub fn combinations(key: Key, modifiers: Modifiers) -> Vec<(u8, u16)> {
    let layout = layout();
    let bit = |on: bool, mask: KeyButMask| if on { u16::from(mask) } else { 0 };
    let held = bit(modifiers.ctrl, KeyButMask::CONTROL)
        | bit(modifiers.shift, KeyButMask::SHIFT)
        | bit(modifiers.alt, KeyButMask::MOD1)
        | bit(modifiers.win, KeyButMask::MOD4);
    let mut locks = vec![0, u16::from(KeyButMask::LOCK), layout.num_lock, u16::from(KeyButMask::LOCK) | layout.num_lock];
    locks.sort_unstable();
    locks.dedup();
    let mut codes = layout.codes(key);
    if key == Key::PrintScreen && modifiers.alt {
        codes.extend(
            layout.symbols.chunks(layout.per_key).enumerate().filter(|(_, s)| s[0] == SYS_REQ).map(|(i, _)| layout.first + i as u8),
        );
    }
    codes.iter().flat_map(|&code| locks.iter().map(move |&lock| (code, held | lock))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_its_symbol() {
        for key in ('A'..='Z').chain('0'..='9').map(Key::Char).chain((1..=24).map(Key::F)).chain(NAMED.map(|n| n.0)) {
            assert_eq!(from_symbol(to_symbol(key)), Some(key), "{key:?}");
        }
        assert_eq!(from_symbol(0xFFE3), None); // Ctrl
    }

    fn layout_of(keys: &[[u32; 4]]) -> Layout {
        Layout { first: 8, per_key: 4, symbols: keys.concat(), num_lock: 16 }
    }

    #[test]
    fn keys_are_named_by_what_is_printed_on_them() {
        // A French keyboard types & and 1 with the same key; a Russian one has Latin letters in its second group.
        let french = layout_of(&[[0x26, 0x31, 0, 0], [0x61, 0x41, 0, 0]]);
        assert_eq!(french.key(8, 0), Some(Key::Char('1')));
        assert_eq!(french.symbol(8, 0), '&' as u32);
        assert_eq!(french.symbol(8, 1), '1' as u32);
        let russian = layout_of(&[[0x6C6, 0x6E6, 0x61, 0x41]]);
        assert_eq!(russian.key(8, 0), Some(Key::Char('A')));
        assert_eq!(french.codes(Key::Char('1')), [8]);
        assert_eq!(french.codes(Key::Char('A')), [9]);
    }

    #[test]
    fn caps_lock_changes_letters_only_and_num_lock_the_number_pad() {
        let keys = layout_of(&[[0x61, 0x41, 0, 0], [0x31, 0x21, 0, 0], [0xFF95, 0xFFB7, 0, 0]]);
        let (shift, lock) = (1, 2);
        assert_eq!(keys.symbol(8, lock), 'A' as u32);
        assert_eq!(keys.symbol(8, lock | shift), 'a' as u32);
        assert_eq!(keys.symbol(9, lock), '1' as u32);
        assert_eq!(keys.key(10, 0), Some(Key::Home));
        assert_eq!(keys.key(10, 16), Some(Key::Char('7')));
    }

    #[test]
    fn characters_of_other_scripts_are_known() {
        for (symbol, letter) in [(0x61, 'a'), (0xE9, 'é'), (0x0100_1EA5, 'ấ'), (0x6C6, 'ф'), (0x1F0, 'đ')] {
            assert_eq!(character(symbol), Some(letter));
        }
        assert_eq!(character(0xFF0D), None);
    }
}
