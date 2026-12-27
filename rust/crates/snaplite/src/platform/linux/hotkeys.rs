//! Shortcuts that work in every app. X11 gives a key to the first program that asks for it, and so does KDE. On other desktops with
//! Wayland only the desktop itself sees all keys; it passes some on if the user agrees, but not every one of them can do that.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use snaplite_core::app::hotkey::Hotkey;
use snaplite_core::strings;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, ModMask};

use super::bus::value::{Value, options};
use super::bus::{self, Listening};
use super::x::x;
use super::{event_loop, kde_keys, keys, portal, screen};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shortcut {
    Region,
    Screen,
    Record,
    Pause,
}

impl Shortcut {
    const ALL: [Self; 4] = [Self::Region, Self::Screen, Self::Record, Self::Pause];

    /// What the desktop calls it, and SnapLite on its command line.
    pub fn name(self) -> &'static str {
        match self {
            Self::Region => "capture",
            Self::Screen => "screen",
            Self::Record => "record",
            Self::Pause => "pause",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Region => strings::capture_region(),
            Self::Screen => strings::capture_screen(),
            Self::Record => strings::record_screen(),
            Self::Pause => strings::pause_or_resume(),
        }
    }
}

type Combination = (u8, u16);

/// Who has the keys.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keeper {
    X11,
    Kde,
    /// The desktop, which lets the user decide.
    Portal,
    Nobody,
}

thread_local! {
    static HANDLER: Cell<fn(Shortcut)> = const { Cell::new(|_| ()) };
    static TAKEN: RefCell<HashMap<Combination, Shortcut>> = RefCell::default();
    static KEEPER: Cell<Option<Keeper>> = const { Cell::new(None) };
    static SESSION: RefCell<Option<(String, Listening)>> = const { RefCell::new(None) };
}

fn keeper() -> Keeper {
    KEEPER.get().unwrap_or_else(|| {
        let found = match () {
            _ if !screen::is_wayland() => Keeper::X11,
            _ if kde_keys::is_there() => Keeper::Kde,
            _ if portal::version("GlobalShortcuts") > 0 => Keeper::Portal,
            _ => Keeper::Nobody,
        };
        KEEPER.set(Some(found));
        found
    })
}

/// Whether apps can have global shortcuts on this desktop.
pub fn are_possible() -> bool {
    keeper() != Keeper::Nobody
}

/// Whether SnapLite can [`take`] them. Else it can only [`offer`] them to the desktop.
pub fn can_be_taken() -> bool {
    matches!(keeper(), Keeper::X11 | Keeper::Kde)
}

/// `handler` gets every shortcut that is pressed.
pub fn listen(handler: fn(Shortcut)) {
    HANDLER.set(handler);
    if keeper() == Keeper::Kde {
        std::mem::forget(kde_keys::listen(pressed)); // for as long as the program runs
    }
    event_loop::listen(x().root, |event| match event {
        Event::KeyPress(e) => {
            let press = keys::press(e);
            let held = u16::from(ModMask::SHIFT | ModMask::CONTROL | ModMask::M1 | ModMask::M4);
            let found =
                TAKEN.with_borrow(|all| all.iter().find(|(c, _)| c.0 == press.code && c.1 & held == press.state & held).map(|t| *t.1));
            if let Some(shortcut) = found.filter(|_| !press.is_repeated) {
                HANDLER.get()(shortcut);
            }
        }
        Event::KeyRelease(e) => keys::release(e),
        _ => {}
    });
}

/// Returns false when another app has it. A shortcut that is not set is fine.
pub fn take(shortcut: Shortcut, hotkey: Hotkey) -> bool {
    let Some(key) = hotkey.key else { return true };
    if keeper() == Keeper::Kde {
        return kde_keys::take(shortcut, hotkey);
    }
    let x = x();
    let combinations = keys::combinations(key, hotkey.modifiers);
    let asked: Vec<_> = combinations
        .iter()
        .map(|&(code, held)| x.conn.grab_key(true, x.root, ModMask::from(held), code, GrabMode::ASYNC, GrabMode::ASYNC))
        .collect();
    let all_free = !combinations.is_empty() && asked.into_iter().all(|a| a.is_ok_and(|a| a.check().is_ok()));
    if all_free {
        TAKEN.with_borrow_mut(|all| all.extend(combinations.into_iter().map(|c| (c, shortcut))));
    } else {
        combinations.into_iter().for_each(give_back);
    }
    all_free
}

fn give_back((code, held): Combination) {
    let x = x();
    let _ = x.conn.ungrab_key(code, x.root, ModMask::from(held));
}

pub fn drop(shortcut: Shortcut) {
    if keeper() == Keeper::Kde {
        return kde_keys::drop(shortcut);
    }
    let gone: Vec<Combination> = TAKEN.with_borrow_mut(|all| all.extract_if(|_, s| *s == shortcut).map(|t| t.0).collect());
    gone.into_iter().for_each(give_back);
    x().flush();
}

pub fn drop_all() {
    Shortcut::ALL.into_iter().for_each(drop);
}

fn pressed(name: &str) {
    if let Some(shortcut) = Shortcut::ALL.into_iter().find(|s| s.name() == name) {
        HANDLER.get()(shortcut);
    }
}

// ---- where the user decides

/// Tells the desktop about all of them. It shows them to the user, who can choose other keys for them there. `are_new` when the user has
/// just chosen them in SnapLite: else the desktop is left alone if it knows them, as some show their settings every time.
pub fn offer(wanted: &[(Shortcut, Hotkey)], are_new: bool) {
    if keeper() != Keeper::Portal {
        return;
    }
    let wanted: Vec<(Shortcut, Hotkey)> = wanted.iter().copied().filter(|w| w.1.is_set()).collect();
    // The user may take their time; nothing waits for that.
    event_loop::soon(move || {
        let Some(session) = open_session() else { return };
        let known = portal::request("GlobalShortcuts", "ListShortcuts", vec![Value::Path(session.clone())], vec![], 5);
        let knows =
            |s: Shortcut| known.as_ref().is_ok_and(|k| k.get("shortcuts").is_some_and(|all| all.entries().iter().any(|e| is_about(e, s))));
        if !are_new && wanted.iter().all(|w| knows(w.0)) {
            return;
        }
        let list = Value::List("(sa{sv})".into(), wanted.iter().map(|&(shortcut, hotkey)| describe(shortcut, hotkey)).collect());
        if portal::request("GlobalShortcuts", "BindShortcuts", vec![Value::Path(session), list, "".into()], vec![], 0).is_err() {
            KEEPER.set(Some(Keeper::Nobody)); // the user does not want it, and is told of another way
        }
    });
}

fn is_about(entry: &Value, shortcut: Shortcut) -> bool {
    entry.entries().first().and_then(Value::text) == Some(shortcut.name())
}

fn describe(shortcut: Shortcut, hotkey: Hotkey) -> Value {
    let m = hotkey.modifiers;
    let held = [(m.ctrl, "CTRL+"), (m.shift, "SHIFT+"), (m.alt, "ALT+"), (m.win, "LOGO+")];
    let mut trigger: String = held.into_iter().filter(|h| h.0).map(|h| h.1).collect();
    trigger.extend(hotkey.key.map(keys::name_of));
    let about = options(vec![("description", shortcut.about().into()), ("preferred_trigger", trigger.as_str().into())]);
    Value::Struct(vec![shortcut.name().into(), about])
}

/// Shortcuts can be told only once in each.
fn open_session() -> Option<String> {
    if let Some((before, _)) = SESSION.take() {
        let _ = bus::call(portal::DESKTOP, &before, "org.freedesktop.portal.Session", "Close", vec![]);
    }
    // Always the same name: some desktops know the app by it.
    let results = portal::request("GlobalShortcuts", "CreateSession", vec![], vec![("session_handle_token", "snaplite".into())], 5);
    let session = results.ok()?.get("session_handle")?.text()?.to_owned();
    let listening = bus::listen(portal::PATH, "org.freedesktop.portal.GlobalShortcuts", "Activated", |m| {
        if let Some(name) = m.body.get(1).and_then(Value::text) {
            pressed(name);
        }
    });
    SESSION.set(Some((session.clone(), listening)));
    Some(session)
}
