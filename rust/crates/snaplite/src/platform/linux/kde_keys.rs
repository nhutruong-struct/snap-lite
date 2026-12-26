//! Shortcuts that work in every app on KDE. A service of the desktop has all keys there and gives each to the first program that asks
//! for it, without asking the user: they are in the system settings with those of all other apps.

use snaplite_core::app::hotkey::Hotkey;
use snaplite_core::input::Key;

use super::bus::value::{Value, texts};
use super::bus::{self, Listening};
use super::hotkeys::Shortcut;

const SERVICE: &str = "org.kde.kglobalaccel";
const PATH: &str = "/kglobalaccel";
const INTERFACE: &str = "org.kde.KGlobalAccel";
const APP: &str = "snaplite";

/// SnapLite is running, and wants just these keys, whatever they were before.
const IS_PRESENT: u32 = 2;
const DO_NOT_LOAD: u32 = 4;

pub fn is_there() -> bool {
    bus::is_there(SERVICE)
}

pub fn listen(handler: impl Fn(&str) + 'static) -> Listening {
    bus::listen(&format!("/component/{APP}"), "org.kde.kglobalaccel.Component", "globalShortcutPressed", move |m| {
        if let Some(name) = m.body.get(1).and_then(Value::text) {
            handler(name);
        }
    })
}

/// Returns false when another app has the keys.
pub fn take(shortcut: Shortcut, hotkey: Hotkey) -> bool {
    let codes = codes(hotkey);
    let Some(&wanted) = codes.first() else { return true };
    let id = texts(&[APP, shortcut.name(), "SnapLite", shortcut.about()]);
    // A shortcut may be up to four keys pressed one after the other.
    let sequences = codes.iter().map(|&code| Value::Struct(vec![Value::List("i".into(), vec![code.into(), 0.into(), 0.into(), 0.into()])]));
    let sequences = Value::List("(ai)".into(), sequences.collect());
    let given = bus::call(SERVICE, PATH, INTERFACE, "doRegister", vec![id.clone()])
        .and_then(|_| bus::call(SERVICE, PATH, INTERFACE, "setShortcutKeys", vec![id, sequences, (IS_PRESENT | DO_NOT_LOAD).into()]));
    let first = |sequence: &Value| sequence.entries().first()?.entries().first()?.number();
    let has_it = given.is_ok_and(|g| g.iter().flat_map(Value::entries).any(|s| first(s) == Some(wanted.into())));
    if !has_it {
        drop(shortcut);
    }
    has_it
}

/// Also takes it out of the system settings: nothing of SnapLite stays there when it does not run.
pub fn drop(shortcut: Shortcut) {
    bus::tell(SERVICE, PATH, INTERFACE, "unregister", vec![APP.into(), shortcut.name().into()]);
}

/// The numbers that KDE has for a shortcut. Nearly always it is one.
fn codes(hotkey: Hotkey) -> Vec<i32> {
    const SYS_REQ: i32 = 0x0100_000A;
    let Some(key) = hotkey.key else { return Vec::new() };
    let code = match key {
        Key::Char(c) => c.to_ascii_uppercase() as i32,
        Key::F(n) => 0x0100_002F + i32::from(n),
        Key::Space => 0x20,
        Key::Escape => 0x0100_0000,
        Key::Backspace => 0x0100_0003,
        Key::Enter => 0x0100_0004,
        Key::Insert => 0x0100_0006,
        Key::Delete => 0x0100_0007,
        Key::Pause => 0x0100_0008,
        Key::PrintScreen => 0x0100_0009,
        Key::Home => 0x0100_0010,
        Key::End => 0x0100_0011,
        Key::Left => 0x0100_0012,
        Key::Up => 0x0100_0013,
        Key::Right => 0x0100_0014,
        Key::Down => 0x0100_0015,
        Key::PageUp => 0x0100_0016,
        Key::PageDown => 0x0100_0017,
        Key::ScrollLock => 0x0100_0026,
    };
    let m = hotkey.modifiers;
    let held = [(m.shift, 0x0200_0000), (m.ctrl, 0x0400_0000), (m.alt, 0x0800_0000), (m.win, 0x1000_0000)];
    let held: i32 = held.into_iter().filter(|h| h.0).map(|h| h.1).sum();
    let mut all = vec![code | held];
    if key == Key::PrintScreen && m.alt {
        all.push(SYS_REQ | held); // what the key becomes with Alt on many keyboards
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_have_the_numbers_of_kde() {
        let codes = |text| codes(Hotkey::parse(text).unwrap());
        assert_eq!(codes("PrtSc"), [0x0100_0009]);
        assert_eq!(codes("Ctrl+Shift+PrtSc"), [0x0700_0009]);
        assert_eq!(codes("Alt+PrtSc"), [0x0900_0009, 0x0900_000A]);
        assert_eq!(codes("Ctrl+Alt+S"), [0x0C00_0053]);
        assert_eq!(codes("F12"), [0x0100_003B]);
        assert_eq!(codes(""), []);
    }
}
