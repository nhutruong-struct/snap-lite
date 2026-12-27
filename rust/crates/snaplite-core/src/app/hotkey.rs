//! Global shortcuts and their text in the settings.

use std::fmt;
use std::ops::BitOr;

use crate::input::Key;
use crate::strings;

/// What is held down with the key of a shortcut. `win` is the key with the logo of the system, ⌘ on a Mac.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

impl Modifiers {
    pub const NONE: Self = Self { ctrl: false, shift: false, alt: false, win: false };
    pub const CTRL: Self = Self { ctrl: true, ..Self::NONE };
    pub const SHIFT: Self = Self { shift: true, ..Self::NONE };
    pub const ALT: Self = Self { alt: true, ..Self::NONE };
    pub const WIN: Self = Self { win: true, ..Self::NONE };

    /// Whether the key for commands is held down, such as copying.
    pub fn is_command(self) -> bool {
        if cfg!(target_os = "macos") { self.win } else { self.ctrl }
    }

    /// Each by its name and by the number that may stand for it in a file, in the order of the numbers.
    const NAMED: [(&str, u32, Self); 4] =
        [("Alt", 1, Self::ALT), ("Ctrl", 2, Self::CTRL), ("Shift", 4, Self::SHIFT), ("Win", 8, Self::WIN)];

    /// One part of a shortcut's text: a name, several separated by commas, or a number for them.
    fn parse(part: &str) -> Option<Self> {
        let part = part.trim();
        let bits = match part.parse::<u32>() {
            Ok(number) => (number <= 15).then_some(number)?,
            Err(_) => part.split(',').try_fold(0, |bits, name| {
                let name = name.trim();
                if name.eq_ignore_ascii_case("None") {
                    return Some(bits);
                }
                Self::NAMED.iter().find(|m| name.eq_ignore_ascii_case(m.0)).map(|m| bits | m.1)
            })?,
        };
        let found = Self::NAMED.iter().filter(|m| bits & m.1 != 0).fold(Self::NONE, |all, m| all | m.2);
        (bits != 0).then_some(found)
    }
}

impl BitOr for Modifiers {
    type Output = Self;

    fn bitor(self, o: Self) -> Self {
        Self { ctrl: self.ctrl || o.ctrl, shift: self.shift || o.shift, alt: self.alt || o.alt, win: self.win || o.win }
    }
}

/// Keys that can be part of a shortcut, apart from letters, digits and function keys.
const NAMED_KEYS: [(Key, &str); 10] = [
    (Key::PrintScreen, "PrtSc"),
    (Key::Insert, "Insert"),
    (Key::Delete, "Delete"),
    (Key::Home, "Home"),
    (Key::End, "End"),
    (Key::PageUp, "PageUp"),
    (Key::PageDown, "PageDown"),
    (Key::Pause, "Pause"),
    (Key::ScrollLock, "ScrollLock"),
    (Key::Space, "Space"),
];

fn has_name(key: Key) -> bool {
    match key {
        Key::Char(c) => c.is_ascii_uppercase() || c.is_ascii_digit(),
        Key::F(n) => (1..=24).contains(&n),
        _ => NAMED_KEYS.iter().any(|k| k.0 == key),
    }
}

fn key_named(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return c.is_ascii_alphanumeric().then(|| Key::Char(c.to_ascii_uppercase()));
    }
    if let Some(number) = name.strip_prefix(['F', 'f'])
        && let Ok(n) = number.parse::<u8>()
        && (1..=24).contains(&n)
        && n.to_string() == number
    {
        return Some(Key::F(n));
    }
    NAMED_KEYS.iter().find(|k| name.eq_ignore_ascii_case(k.1)).map(|k| k.0)
}

/// A global shortcut. Without a key it means "not set".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub modifiers: Modifiers,
    pub key: Option<Key>,
}

impl Hotkey {
    pub const fn new(modifiers: Modifiers, key: Key) -> Self {
        Self { modifiers, key: Some(key) }
    }

    pub fn is_set(self) -> bool {
        self.key.is_some()
    }

    /// PrtSc on its own, which Windows keeps to itself unless the keyboard is watched.
    pub fn is_plain_print_screen(self) -> bool {
        self.key == Some(Key::PrintScreen) && self.modifiers == Modifiers::NONE
    }

    /// Whether the combination is safe to take over globally: plain letters would make typing impossible.
    pub fn is_usable(self) -> bool {
        self.key.is_some_and(|key| {
            has_name(key)
                && (matches!(key, Key::PrintScreen | Key::Pause | Key::ScrollLock | Key::F(_))
                    || self.modifiers.ctrl
                    || self.modifiers.alt
                    || self.modifiers.win)
        })
    }

    /// As people know it: on a Mac with the signs that are printed on its keys. [`Display`](fmt::Display) is for the file.
    pub fn shown(self) -> String {
        if strings::MAC { self.in_signs() } else { self.to_string() }
    }

    /// In the order that every menu of a Mac has.
    fn in_signs(self) -> String {
        let m = self.modifiers;
        let held = [(m.ctrl, '⌃'), (m.alt, '⌥'), (m.shift, '⇧'), (m.win, '⌘')];
        let key = Self { modifiers: Modifiers::NONE, ..self };
        held.iter().filter(|h| h.0 && self.is_set()).map(|h| h.1).chain(key.to_string().chars()).collect()
    }

    /// Reads what [`Display`](fmt::Display) writes, only what is usable. An empty string is a valid "not set".
    pub fn parse(text: &str) -> Option<Self> {
        if text.is_empty() {
            return Some(Self::default());
        }
        let (held, key) = match text.rsplit_once('+') {
            Some((held, key)) => (Some(held), key),
            None => (None, text),
        };
        let mut modifiers = Modifiers::NONE;
        for part in held.into_iter().flat_map(|h| h.split('+')) {
            modifiers = modifiers | Modifiers::parse(part)?;
        }
        Some(Self::new(modifiers, key_named(key)?)).filter(|h| h.is_usable())
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(key) = self.key else { return Ok(()) };
        let m = self.modifiers;
        for (held, name) in [(m.ctrl, "Ctrl+"), (m.shift, "Shift+"), (m.alt, "Alt+"), (m.win, "Win+")] {
            if held {
                f.write_str(name)?;
            }
        }
        match key {
            Key::Char(c) if has_name(key) => write!(f, "{c}"),
            Key::Char(c) => write!(f, "#{}", c as u32),
            Key::F(n) => write!(f, "F{n}"),
            // Keys without a name are written with the number that Windows has for them.
            Key::Backspace => f.write_str("#8"),
            Key::Enter => f.write_str("#13"),
            Key::Escape => f.write_str("#27"),
            Key::Left => f.write_str("#37"),
            Key::Up => f.write_str("#38"),
            Key::Right => f.write_str("#39"),
            Key::Down => f.write_str("#40"),
            _ => f.write_str(NAMED_KEYS.iter().find(|k| k.0 == key).map_or("", |k| k.1)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_parse_only_when_safe_to_register() {
        for (text, ok) in [
            ("PrtSc", true),
            ("Ctrl+Shift+PrtSc", true),
            ("F9", true),
            ("Ctrl+Alt+S", true),
            ("", true),
            ("S", false),
            ("Shift+S", false),
            ("Ctrl+Nope", false),
        ] {
            let parsed = Hotkey::parse(text);
            assert_eq!(parsed.is_some(), ok, "{text}");
            if let Some(key) = parsed {
                assert_eq!(key.to_string(), text);
            }
        }
    }

    #[test]
    fn a_mac_shows_the_signs_on_its_keys() {
        for (text, signs) in [("Shift+Win+2", "⇧⌘2"), ("Ctrl+Shift+Alt+Win+F5", "⌃⌥⇧⌘F5"), ("Alt+Space", "⌥Space"), ("", "")]
        {
            assert_eq!(Hotkey::parse(text).unwrap().in_signs(), signs);
        }
    }

    #[test]
    fn every_named_key_reads_back_and_case_does_not_matter() {
        let keys = NAMED_KEYS.iter().map(|k| k.0).chain((1..=24).map(Key::F)).chain(('A'..='Z').chain('0'..='9').map(Key::Char));
        for key in keys {
            let hotkey = Hotkey::new(Modifiers::CTRL | Modifiers::SHIFT | Modifiers::ALT | Modifiers::WIN, key);
            assert_eq!(Hotkey::parse(&hotkey.to_string()), Some(hotkey), "{hotkey}");
            assert_eq!(Hotkey::parse(&hotkey.to_string().to_lowercase()), Some(hotkey), "{hotkey}");
        }
        assert_eq!(Hotkey::parse(" ctrl +PageUp"), Some(Hotkey::new(Modifiers::CTRL, Key::PageUp)));
        for bad in ["Ctrl+ X", "Ctrl++X", "None+PrtSc", "F25", "F09", "+PrtSc", "Ctrl+"] {
            assert_eq!(Hotkey::parse(bad), None, "{bad}");
        }
    }
}
