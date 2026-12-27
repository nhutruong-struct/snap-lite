//! The mouse and the keys on GNOME with Wayland. XTest reaches only the windows of Xwayland, and not the pointer of the desktop, its
//! top bar or the dialogs of other programs; the remote desktop of Mutter is what a person at the computer is to the desktop. The
//! session lasts as long as its connection to the bus, so it is kept open for the whole run.

use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::Duration;

use snaplite_core::geometry::{Point, Rect};

use super::bus::{Bus, Value};

const MUTTER: &str = "org.gnome.Mutter.";
const SHELL: &str = "org.gnome.Shell";

pub struct Remote {
    bus: Bus,
    session: String,
    /// Each monitor, in the coordinates of the desktop, and the stream for it: a place is told within a stream.
    streams: Vec<(Rect, String)>,
}

fn name(interface: &str) -> String {
    format!("{MUTTER}{interface}")
}

fn answer_text(answer: Result<Vec<Value>, String>) -> Result<String, String> {
    let answer = answer?;
    answer.first().and_then(Value::text).map(str::to_owned).ok_or_else(|| "Mutter gives no answer".into())
}

fn no_options() -> Value {
    Value::List("{sv}".into(), Vec::new())
}

impl Remote {
    /// `monitors`: the name of each monitor's connector and where it is.
    fn open(monitors: &[(String, Rect)]) -> Result<Self, String> {
        let mut bus = Bus::session().ok_or("there is no session bus")?;
        let (desktop, cast) = (name("RemoteDesktop"), name("ScreenCast"));
        let session = answer_text(bus.call(&desktop, "/org/gnome/Mutter/RemoteDesktop", &desktop, "CreateSession", vec![]))?;
        let asked = vec![format!("{desktop}.Session").as_str().into(), "SessionId".into()];
        let id = answer_text(bus.call(&desktop, &session, "org.freedesktop.DBus.Properties", "Get", asked))?;
        let link = Value::Pair(Box::new("remote-desktop-session-id".into()), Box::new(Value::Variant(Box::new(id.as_str().into()))));
        let options = Value::List("{sv}".into(), vec![link]);
        let screens = answer_text(bus.call(&cast, "/org/gnome/Mutter/ScreenCast", &cast, "CreateSession", vec![options]))?;
        let mut streams = Vec::new();
        for (connector, at) in monitors {
            let body = vec![connector.as_str().into(), no_options()];
            streams.push((*at, answer_text(bus.call(&cast, &screens, &format!("{cast}.Session"), "RecordMonitor", body))?));
        }
        bus.call(&desktop, &session, &format!("{desktop}.Session"), "Start", vec![])?;
        let mut remote = Self { bus, session, streams };
        // The first key of a session only makes a keyboard appear, and the pointer appears when it first moves.
        remote.key(0xFFE1, true);
        remote.key(0xFFE1, false);
        remote.tell("NotifyPointerMotionRelative", vec![Value::F64(1.0), Value::F64(0.0)]);
        thread::sleep(Duration::from_millis(250));
        Ok(remote)
    }

    fn tell(&mut self, member: &str, body: Vec<Value>) {
        let desktop = name("RemoteDesktop");
        if let Err(why) = self.bus.call(&desktop, &self.session, &format!("{desktop}.Session"), member, body) {
            eprintln!("Mutter does not do {member}: {why}");
        }
    }

    /// `at` in the coordinates of the desktop.
    pub fn move_to(&mut self, at: Point) {
        let Some((area, stream)) = self.streams.iter().find(|(r, _)| r.contains(at)).or(self.streams.first()).cloned() else { return };
        let (x, y) = ((at.x - area.l) as f64, (at.y - area.t) as f64);
        self.tell("NotifyPointerMotionAbsolute", vec![stream.as_str().into(), Value::F64(x), Value::F64(y)]);
    }

    /// 1, 2 and 3 as X11 numbers them: left, middle, right.
    pub fn button(&mut self, number: u8, down: bool) {
        let code: i32 = match number {
            2 => 274, // BTN_MIDDLE of Linux
            3 => 273, // BTN_RIGHT
            _ => 272, // BTN_LEFT
        };
        self.tell("NotifyPointerButton", vec![Value::I32(code), Value::Bool(down)]);
    }

    /// Steps away from the user are positive.
    pub fn wheel(&mut self, steps: i32) {
        for _ in 0..steps.abs() {
            self.tell("NotifyPointerAxisDiscrete", vec![0u32.into(), Value::I32(-steps.signum())]);
            thread::sleep(Duration::from_millis(30));
        }
    }

    /// Mutter finds the key for a character itself, with Shift where it needs it.
    pub fn key(&mut self, symbol: u32, down: bool) {
        self.tell("NotifyKeyboardKeysym", vec![symbol.into(), Value::Bool(down)]);
    }

    /// A key by its number as X11 counts it, whatever it means: Mutter drops characters that no key of its own has.
    pub fn key_code(&mut self, code: u8, down: bool) {
        const X_FROM_LINUX: u32 = 8;
        self.tell("NotifyKeyboardKeycode", vec![(u32::from(code) - X_FROM_LINUX).into(), Value::Bool(down)]);
    }

    /// What JavaScript in the shell gives as text; the shell runs it only in its unsafe mode, as a computer for tests has it.
    pub fn eval(&mut self, code: &str) -> Option<String> {
        let answer = self.bus.call(SHELL, "/org/gnome/Shell", SHELL, "Eval", vec![code.into()]).ok()?;
        let (Some(Value::Bool(true)), Some(said)) = (answer.first(), answer.get(1).and_then(Value::text)) else { return None };
        Some(from_json_text(said))
    }

    /// Where the pointer is, in the coordinates of the desktop, and the buttons held as X11 has them in its mask.
    pub fn pointer(&mut self) -> Option<(Point, u32)> {
        let said = self.eval("global.get_pointer().join(' ')")?;
        let numbers: Vec<i64> = said.split(' ').filter_map(|n| n.parse().ok()).collect();
        let [x, y, mask] = numbers[..] else { return None };
        Some((Point::new(x as i32, y as i32), mask as u32))
    }
}

/// The shell gives what JavaScript gave as JSON; text comes in quotes, with escapes.
fn from_json_text(json: &str) -> String {
    let Some(inner) = json.strip_prefix('"').and_then(|j| j.strip_suffix('"')) else { return json.to_owned() };
    let mut text = String::with_capacity(inner.len());
    let mut letters = inner.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            text.push(letter);
            continue;
        }
        match letters.next() {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some('u') => {
                let code: String = letters.by_ref().take(4).collect();
                text.extend(u32::from_str_radix(&code, 16).ok().and_then(char::from_u32));
            }
            Some(other) => text.push(other),
            None => {}
        }
    }
    text
}

/// The one session of the run, opened when the mouse or a key is first used.
pub fn remote(monitors: impl FnOnce() -> Vec<(String, Rect)>) -> MutexGuard<'static, Remote> {
    static REMOTE: OnceLock<Mutex<Remote>> = OnceLock::new();
    let it = REMOTE.get_or_init(|| {
        Mutex::new(Remote::open(&monitors()).unwrap_or_else(|why| {
            eprintln!("GNOME gives no remote desktop for the mouse and the keys: {why}");
            std::process::exit(2)
        }))
    });
    it.lock().unwrap_or_else(|e| e.into_inner())
}
