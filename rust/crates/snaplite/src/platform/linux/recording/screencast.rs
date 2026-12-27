//! Asks the desktop on Wayland for the pictures of its monitors. The user chooses which ones the first time; the desktop remembers that.

use std::fs;
use std::os::fd::OwnedFd;
use std::path::PathBuf;

use snaplite_core::geometry::Rect;

use super::super::bus::value::{Value, options};
use super::super::bus::{self, Listening};
use super::super::portal::{self, DESKTOP, PATH, Refusal};
use super::super::{crash, screen};
use crate::state;

const INTERFACE: &str = "org.freedesktop.portal.ScreenCast";
const SESSION: &str = "org.freedesktop.portal.Session";
const MONITORS: u32 = 1;
const POINTER_HIDDEN: u32 = 1;
const POINTER_SHOWN: u32 = 2;
const UNTIL_REVOKED: u32 = 2;

/// What the desktop allowed: where the pictures come from.
pub struct Permission {
    pub file: OwnedFd,
    /// The number of each stream, and the monitor that it shows.
    pub streams: Vec<(u32, Rect)>,
}

/// The pictures come for as long as this lives.
pub struct Session {
    path: String,
    _closed: Listening,
}

impl Drop for Session {
    fn drop(&mut self) {
        bus::tell(DESKTOP, &self.path, SESSION, "Close", vec![]);
    }
}

/// What the desktop wants to see to not ask the user again.
fn token_file() -> PathBuf {
    state::folder().join("screen-cast")
}

/// Waits for the user, who may have to allow it. `closed` is told when the recording was ended by the desktop, which shows a button
/// for that.
pub fn ask(area: Rect, with_pointer: bool, closed: fn()) -> Result<(Permission, Session), Refusal> {
    // Another monitor than the one with the area is of no use. Then the user is asked anew, once.
    for _ in 0..2 {
        let (permission, session) = ask_once(area, with_pointer, closed)?;
        if permission.streams.iter().any(|s| s.1.intersects(area)) {
            return Ok((permission, session));
        }
        let _ = fs::remove_file(token_file());
    }
    Err(Refusal::Failed("another monitor was chosen than the one with the area".into()))
}

fn ask_once(area: Rect, with_pointer: bool, closed: fn()) -> Result<(Permission, Session), Refusal> {
    let missing = |what: &str| Refusal::Failed(format!("the desktop did not say {what}"));
    let results = portal::request("ScreenCast", "CreateSession", vec![], vec![("session_handle_token", token())], 30)?;
    let path = results.get("session_handle").and_then(Value::text).ok_or_else(|| missing("which session"))?.to_owned();
    let session = Session { _closed: bus::listen(&path, SESSION, "Closed", move |_| closed()), path };
    let object = || Value::Path(session.path.clone());

    let monitors = screen::bounds();
    let several = monitors.iter().filter(|m| m.intersects(area)).count() > 1;
    let mut about = vec![("types", MONITORS.into()), ("multiple", several.into())];
    let known = bus::property(DESKTOP, PATH, INTERFACE, "AvailableCursorModes").and_then(|v| v.number()).unwrap_or(0);
    let pointer = if with_pointer { POINTER_SHOWN } else { POINTER_HIDDEN };
    if known & i64::from(pointer) != 0 {
        about.push(("cursor_mode", pointer.into()));
    }
    if portal::version("ScreenCast") >= 4 {
        about.push(("persist_mode", UNTIL_REVOKED.into()));
        if let Ok(before) = fs::read_to_string(token_file()) {
            about.push(("restore_token", before.as_str().into()));
        }
    }
    portal::request("ScreenCast", "SelectSources", vec![object()], about, 30)?;
    let results = portal::request("ScreenCast", "Start", vec![object(), "".into()], vec![], 0)?;
    if let Some(token) = results.get("restore_token").and_then(Value::text)
        && let Err(e) = fs::write(token_file(), token)
    {
        crash::log(&format!("the permission of the desktop: {e}"));
    }

    let numbers = |v: Option<&Value>| match v?.entries() {
        [a, b] => Some((a.number()? as i32, b.number()? as i32)),
        _ => None,
    };
    let mut streams = Vec::new();
    for stream in results.get("streams").map_or(&[][..], Value::entries) {
        let [node, about] = stream.entries() else { continue };
        let (at, size) = (numbers(about.get("position")), numbers(about.get("size")));
        streams.push((node.number().unwrap_or(0) as u32, monitor_of(&monitors, at, size)));
    }
    let answer = bus::call_for_files(DESKTOP, PATH, INTERFACE, "OpenPipeWireRemote", vec![object(), options(vec![])]);
    let file = answer.map_err(Refusal::Failed)?.files.pop().ok_or_else(|| missing("where the pictures are"))?;
    Ok((Permission { file, streams }, session))
}

fn token() -> Value {
    portal::new_token().as_str().into()
}

/// The monitor that a stream shows. The desktop may count in larger pixels than X11, the same for all monitors.
fn monitor_of(monitors: &[Rect], at: Option<(i32, i32)>, size: Option<(i32, i32)>) -> Rect {
    let off = |m: &Rect| {
        let Some((w, h)) = size.filter(|s| s.0 > 0) else { return 0 };
        let ratio = m.width() as f32 / w as f32;
        let differs = |ours: i32, theirs: i32| (ours as f32 - theirs as f32 * ratio).abs() as i32;
        let place = at.map_or(0, |(x, y)| differs(m.l, x) + differs(m.t, y));
        // One that would be of another size than all the others is not likely.
        differs(m.height(), h) + place + ((ratio - 1.0).abs() * 4.0) as i32
    };
    monitors.iter().copied().min_by_key(off).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_is_of_the_monitor_with_its_place_and_size() {
        let monitors = [Rect::new(0, 0, 1920, 1080), Rect::new(1920, 0, 4480, 1440), Rect::new(4480, 0, 6400, 1080)];
        assert_eq!(monitor_of(&monitors, Some((0, 0)), Some((1920, 1080))), monitors[0]);
        assert_eq!(monitor_of(&monitors, Some((1920, 0)), Some((2560, 1440))), monitors[1]);
        assert_eq!(monitor_of(&monitors, Some((4480, 0)), Some((1920, 1080))), monitors[2]);
        assert_eq!(monitor_of(&monitors, None, Some((2560, 1440))), monitors[1]);
        // At 200 %, where X11 has all pixels and the desktop says half of them.
        assert_eq!(monitor_of(&monitors, Some((2240, 0)), Some((960, 540))), monitors[2]);
        assert_eq!(monitor_of(&monitors[..1], None, None), monitors[0]);
    }
}
