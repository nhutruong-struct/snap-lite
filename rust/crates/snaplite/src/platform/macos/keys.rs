//! What the keys of the keyboard mean. A Mac has a number for every place on the keyboard; which letter is there is up to the layout.

use objc2_app_kit::{NSEvent, NSEventModifierFlags};
use objc2_core_graphics::CGEvent;
use snaplite_core::app::hotkey::Modifiers;
use snaplite_core::input::{Held, Key};
use snaplite_core::vietnamese::Composed;

const NAMED: [(u16, Key); 34] = [
    (0x35, Key::Escape),
    (0x24, Key::Enter),
    (0x4C, Key::Enter), // of the number pad
    (0x31, Key::Space),
    (0x33, Key::Backspace),
    (0x75, Key::Delete),
    (0x72, Key::Insert),
    (0x7B, Key::Left),
    (0x7C, Key::Right),
    (0x7E, Key::Up),
    (0x7D, Key::Down),
    (0x73, Key::Home),
    (0x77, Key::End),
    (0x74, Key::PageUp),
    (0x79, Key::PageDown),
    (0x7A, Key::F(1)),
    (0x78, Key::F(2)),
    (0x63, Key::F(3)),
    (0x76, Key::F(4)),
    (0x60, Key::F(5)),
    (0x61, Key::F(6)),
    (0x62, Key::F(7)),
    (0x64, Key::F(8)),
    (0x65, Key::F(9)),
    (0x6D, Key::F(10)),
    (0x67, Key::F(11)),
    (0x6F, Key::F(12)),
    (0x69, Key::F(13)),
    (0x6B, Key::F(14)),
    (0x71, Key::F(15)),
    (0x6A, Key::F(16)),
    (0x40, Key::F(17)),
    (0x4F, Key::F(18)),
    (0x50, Key::F(19)),
];

const TAB: u16 = 0x30;

/// Which letters and digits an American keyboard has on the keys from 0 on.
const AMERICAN: &[u8] = b"ASDFHGZXCV\0BQWERYT123465\x3D97\x2D80\x5DOU\x5BIP\0LJ\x27K\x3B\x5C\x2C\x2FNM";

/// A key that was pressed.
#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub key: Option<Key>,
    pub held: Held,
    /// All that is held down, for shortcuts.
    pub modifiers: Modifiers,
    pub is_tab: bool,
    /// The character that it types.
    pub typed: Option<char>,
    /// Whether Control or Option is held down: those combinations belong to the system and to other apps.
    pub is_other: bool,
    /// Whether it comes again because it is held down.
    pub is_repeated: bool,
}

pub fn press(event: &NSEvent) -> Press {
    let has = |flag| event.modifierFlags().contains(flag);
    Press {
        key: key_of(event),
        held: Held { command: has(NSEventModifierFlags::Command), shift: has(NSEventModifierFlags::Shift) },
        modifiers: Modifiers {
            ctrl: has(NSEventModifierFlags::Control),
            shift: has(NSEventModifierFlags::Shift),
            alt: has(NSEventModifierFlags::Option),
            win: has(NSEventModifierFlags::Command),
        },
        is_tab: event.keyCode() == TAB,
        typed: event.characters().and_then(|c| c.to_string().chars().next()),
        is_other: has(NSEventModifierFlags::Control) || has(NSEventModifierFlags::Option),
        is_repeated: event.isARepeat(),
    }
}

/// The same where a key is a key and not a letter of a text. Programs for typing Vietnamese do not know that: they send a letter that was
/// made of several keys as an event of the key with the number 0, which cannot type it.
pub fn press_behind(event: &NSEvent, composed: &mut Composed) -> Press {
    let press = press(event);
    let text = event.characters().map(|c| c.to_string()).unwrap_or_default();
    if event.keyCode() != 0 || press.is_other || press.held.command || is_typed_by_layout(event, &text) {
        return press;
    }
    Press { key: composed.key(&text).map(Key::Char), ..press }
}

/// Whether the key itself types this, alone or with Shift.
fn is_typed_by_layout(event: &NSEvent, text: &str) -> bool {
    let with = |held| event.charactersByApplyingModifiers(held).is_some_and(|c| c.to_string() == text);
    text.is_empty() || with(NSEventModifierFlags::empty()) || with(NSEventModifierFlags::Shift)
}

/// What a command that AppKit makes of the keys means, while something is typed.
pub fn press_of(command: &str) -> Option<Press> {
    let is_tab = matches!(command, "insertTab:" | "insertBacktab:");
    let key = of_command(command);
    let modifiers = if command == "insertBacktab:" { Modifiers::SHIFT } else { Modifiers::NONE };
    (is_tab || key.is_some()).then(|| Press {
        key,
        held: Held::default(),
        modifiers,
        is_tab,
        typed: None,
        is_other: false,
        is_repeated: false,
    })
}

/// The key as SnapLite names it: what is printed on it, whatever is held down, and in Latin letters even if it has none.
fn key_of(event: &NSEvent) -> Option<Key> {
    let code = event.keyCode();
    named(code).or_else(|| typed(event, code))
}

fn named(code: u16) -> Option<Key> {
    NAMED.iter().find(|k| k.0 == code).map(|k| k.1)
}

fn typed(event: &NSEvent, code: u16) -> Option<Key> {
    let with = |held| {
        let text = event.charactersByApplyingModifiers(held)?.to_string();
        let mut letters = text.chars();
        letters.next().filter(|_| letters.next().is_none())
    };
    // French keyboards type digits with Shift.
    choose(with(NSEventModifierFlags::empty()), with(NSEventModifierFlags::Shift), code)
}

/// From what a key types alone and with Shift, or else from its place.
fn choose(plain: Option<char>, shifted: Option<char>, code: u16) -> Option<Key> {
    let letter = plain.filter(char::is_ascii_alphanumeric).or(shifted.filter(char::is_ascii_digit));
    letter.or_else(|| american(code)).map(|c| Key::Char(c.to_ascii_uppercase()))
}

fn american(code: u16) -> Option<char> {
    AMERICAN.get(code as usize).map(|&c| c as char).filter(char::is_ascii_alphanumeric)
}

/// The number of a key, for a shortcut that works everywhere.
pub fn code_of(key: Key) -> Option<u16> {
    let Key::Char(letter) = key else { return NAMED.iter().find(|k| k.1 == key).map(|k| k.0) };
    let by_layout = |code: &u16| {
        let event = CGEvent::new_keyboard_event(None, *code, true).and_then(|e| NSEvent::eventWithCGEvent(&e));
        event.and_then(|e| typed(&e, *code)) == Some(key)
    };
    let codes = 0..AMERICAN.len() as u16;
    codes.clone().find(by_layout).or_else(|| codes.clone().find(|&code| american(code) == Some(letter)))
}

fn of_command(name: &str) -> Option<Key> {
    Some(match name {
        "insertNewline:" | "insertNewlineIgnoringFieldEditor:" | "insertLineBreak:" => Key::Enter,
        "deleteBackward:" | "deleteBackwardByDecomposingPreviousCharacter:" | "deleteWordBackward:" => Key::Backspace,
        "deleteForward:" | "deleteWordForward:" => Key::Delete,
        "moveLeft:" | "moveWordLeft:" | "moveBackward:" => Key::Left,
        "moveRight:" | "moveWordRight:" | "moveForward:" => Key::Right,
        "moveToBeginningOfLine:" | "moveToLeftEndOfLine:" | "moveToBeginningOfParagraph:" | "scrollToBeginningOfDocument:" => Key::Home,
        "moveToEndOfLine:" | "moveToRightEndOfLine:" | "moveToEndOfParagraph:" | "scrollToEndOfDocument:" => Key::End,
        "cancelOperation:" => Key::Escape,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_named_by_what_is_printed_on_them() {
        let char = |c| Some(Key::Char(c));
        assert_eq!(choose(Some('a'), Some('A'), 0x00), char('A'));
        assert_eq!(choose(Some('&'), Some('1'), 0x12), char('1')); // French
        assert_eq!(choose(Some('a'), Some('A'), 0x0C), char('A')); // French too: where Q is elsewhere
        assert_eq!(choose(Some('ф'), Some('Ф'), 0x00), char('A')); // Russian
        assert_eq!(choose(Some('ち'), None, 0x00), char('A'));
        assert_eq!(choose(Some('/'), Some('?'), 0x2C), None);
    }

    #[test]
    fn an_american_keyboard_has_every_letter_and_digit_once() {
        for c in ('A'..='Z').chain('0'..='9') {
            assert_eq!((0..128).filter(|&code| american(code) == Some(c)).count(), 1, "{c}");
        }
        for (code, c) in [(0x00, 'A'), (0x0B, 'B'), (0x12, '1'), (0x13, '2'), (0x1D, '0'), (0x23, 'P'), (0x2D, 'N'), (0x2E, 'M')] {
            assert_eq!(american(code), Some(c));
        }
    }
}
