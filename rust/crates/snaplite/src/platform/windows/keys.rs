//! The numbers that Windows has for keys.

use snaplite_core::app::hotkey::Modifiers;
use snaplite_core::input::Key;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const NAMED: [(Key, VIRTUAL_KEY); 17] = [
    (Key::Escape, VK_ESCAPE),
    (Key::Enter, VK_RETURN),
    (Key::Space, VK_SPACE),
    (Key::Backspace, VK_BACK),
    (Key::Delete, VK_DELETE),
    (Key::Insert, VK_INSERT),
    (Key::Left, VK_LEFT),
    (Key::Right, VK_RIGHT),
    (Key::Up, VK_UP),
    (Key::Down, VK_DOWN),
    (Key::Home, VK_HOME),
    (Key::End, VK_END),
    (Key::PageUp, VK_PRIOR),
    (Key::PageDown, VK_NEXT),
    (Key::PrintScreen, VK_SNAPSHOT),
    (Key::Pause, VK_PAUSE),
    (Key::ScrollLock, VK_SCROLL),
];

/// `None` for keys that mean nothing to SnapLite.
pub fn from_windows(code: u32) -> Option<Key> {
    let code = u16::try_from(code).ok()?;
    match code {
        0x30..=0x39 | 0x41..=0x5A => Some(Key::Char(code as u8 as char)),
        0x70..=0x87 => Some(Key::F((code - 0x6F) as u8)),
        _ => NAMED.iter().find(|n| n.1.0 == code).map(|n| n.0),
    }
}

pub fn to_windows(key: Key) -> u32 {
    match key {
        Key::Char(c) => c as u32,
        Key::F(n) => 0x6F + n as u32,
        _ => NAMED.iter().find(|n| n.0 == key).map_or(0, |n| n.1.0 as u32),
    }
}

pub fn modifiers_to_windows(m: Modifiers) -> u32 {
    let bit = |on: bool, bit: HOT_KEY_MODIFIERS| if on { bit.0 } else { 0 };
    bit(m.alt, MOD_ALT) | bit(m.ctrl, MOD_CONTROL) | bit(m.shift, MOD_SHIFT) | bit(m.win, MOD_WIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_its_number() {
        assert_eq!(from_windows(b'A' as u32), Some(Key::Char('A')));
        assert_eq!(from_windows(b'0' as u32), Some(Key::Char('0')));
        assert_eq!(from_windows(VK_F12.0 as u32), Some(Key::F(12)));
        assert_eq!(from_windows(VK_F24.0 as u32), Some(Key::F(24)));
        for (key, code) in NAMED {
            assert_eq!(from_windows(code.0 as u32), Some(key));
        }
        for code in 0..=255 {
            assert!(from_windows(code).is_none_or(|key| to_windows(key) == code));
        }
        assert_eq!(from_windows(VK_CONTROL.0 as u32), None);
    }
}
