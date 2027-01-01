//! The clipboard of X11, as ICCCM wants it: what this process offers is served by a thread with a connection of its own.

use std::process::exit;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, Property, SELECTION_NOTIFY_EVENT,
    SelectionNotifyEvent, SelectionRequestEvent, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

use super::{X, x};

/// Larger data goes in parts, as ICCCM wants.
const PART: usize = 256 * 1024;

/// What this process offers on the clipboard, served by a thread with a connection of its own.
struct Owner {
    conn: RustConnection,
    window: u32,
    offer: Mutex<Vec<(u32, Vec<u8>)>>,
}

/// A connection of its own and a window on it that nobody sees, which hears when its properties change.
fn hidden_window() -> Result<(RustConnection, u32), String> {
    let (conn, screen) = x11rb::connect(None).map_err(|e| format!("there is no X11 display: {e}"))?;
    let root = conn.setup().roots[screen].root;
    let window = conn.generate_id().map_err(|e| e.to_string())?;
    let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    conn.create_window(0, window, root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).map_err(|e| e.to_string())?;
    conn.flush().map_err(|e| e.to_string())?;
    Ok((conn, window))
}

fn owner() -> &'static Owner {
    static OWNER: OnceLock<Owner> = OnceLock::new();
    OWNER.get_or_init(|| {
        let (conn, window) = hidden_window().unwrap_or_else(|why| {
            eprintln!("the clipboard: {why}");
            exit(2)
        });
        thread::spawn(serve_clipboard);
        Owner { conn, window, offer: Mutex::default() }
    })
}

/// A part of a large answer that is still to be sent.
struct Sending {
    requestor: u32,
    property: u32,
    kind: u32,
    data: Vec<u8>,
    at: usize,
}

fn serve_clipboard() {
    let (o, x) = (owner(), x());
    let mut sending: Vec<Sending> = Vec::new();
    while let Ok(event) = o.conn.wait_for_event() {
        match event {
            Event::SelectionRequest(e) => {
                let property = answer_request(o, x, &e, &mut sending);
                let notify = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: e.time,
                    requestor: e.requestor,
                    selection: e.selection,
                    target: e.target,
                    property,
                };
                let _ = o.conn.send_event(false, e.requestor, EventMask::NO_EVENT, notify);
            }
            Event::SelectionClear(_) => o.offer.lock().unwrap_or_else(|e| e.into_inner()).clear(),
            Event::PropertyNotify(e) if e.state == Property::DELETE => {
                if let Some(at) = sending.iter().position(|s| s.requestor == e.window && s.property == e.atom) {
                    let s = &mut sending[at];
                    let part = &s.data[s.at..(s.at + PART).min(s.data.len())];
                    let _ = o.conn.change_property8(PropMode::REPLACE, s.requestor, s.property, s.kind, part);
                    s.at += part.len();
                    if part.is_empty() {
                        sending.remove(at);
                    }
                }
            }
            _ => {}
        }
        let _ = o.conn.flush();
    }
}

/// Returns the property that has the answer, or none.
fn answer_request(o: &Owner, x: &X, e: &SelectionRequestEvent, sending: &mut Vec<Sending>) -> u32 {
    let property = if e.property == NONE { e.target } else { e.property };
    let offer = o.offer.lock().unwrap_or_else(|e| e.into_inner());
    if e.target == x.atom("TARGETS") {
        let mut all = vec![x.atom("TARGETS"), x.atom("TIMESTAMP")];
        all.extend(offer.iter().map(|o| o.0));
        let _ = o.conn.change_property32(PropMode::REPLACE, e.requestor, property, AtomEnum::ATOM, &all);
        return property;
    }
    if e.target == x.atom("TIMESTAMP") {
        let _ = o.conn.change_property32(PropMode::REPLACE, e.requestor, property, AtomEnum::INTEGER, &[CURRENT_TIME]);
        return property;
    }
    let Some((kind, data)) = offer.iter().find(|o| o.0 == e.target) else { return NONE };
    if data.len() <= PART {
        let _ = o.conn.change_property8(PropMode::REPLACE, e.requestor, property, *kind, data);
        return property;
    }
    let aux = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    let _ = o.conn.change_window_attributes(e.requestor, &aux);
    let _ = o.conn.change_property32(PropMode::REPLACE, e.requestor, property, x.atom("INCR"), &[data.len() as u32]);
    sending.push(Sending { requestor: e.requestor, property, kind: *kind, data: data.clone(), at: 0 });
    property
}

/// Puts this on the clipboard, or empties it.
fn offer(all: Vec<(u32, Vec<u8>)>) {
    let (o, x) = (owner(), x());
    let clipboard = x.atom("CLIPBOARD");
    let is_empty = all.is_empty();
    *o.offer.lock().unwrap_or_else(|e| e.into_inner()) = all;
    let _ = o.conn.set_selection_owner(if is_empty { NONE } else { o.window }, clipboard, CURRENT_TIME);
    let _ = o.conn.flush();
    let _ = o.conn.get_input_focus().ok().and_then(|c| c.reply().ok());
}

/// What the owner of the clipboard gives in that form, by a window of its own.
fn read_clipboard(target: u32) -> Option<Vec<u8>> {
    let x = x();
    let (conn, window) = hidden_window().ok()?;
    let property = x.atom("SNAPLITE_E2E_PASTE");
    conn.convert_selection(window, x.atom("CLIPBOARD"), target, property, CURRENT_TIME).ok()?;
    conn.flush().ok()?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let next = |conn: &RustConnection| {
        while Instant::now() < deadline {
            match conn.poll_for_event() {
                Ok(Some(event)) => return Some(event),
                Ok(None) => thread::sleep(Duration::from_millis(5)),
                Err(_) => return None,
            }
        }
        None
    };
    loop {
        match next(&conn)? {
            Event::SelectionNotify(e) if e.property == NONE => return None,
            Event::SelectionNotify(_) => break,
            _ => {}
        }
    }
    let read = |conn: &RustConnection| conn.get_property(true, window, property, AtomEnum::ANY, 0, u32::MAX / 4).ok()?.reply().ok();
    let first = read(&conn)?;
    if first.type_ != x.atom("INCR") {
        return Some(first.value);
    }
    let mut all = Vec::new();
    loop {
        match next(&conn)? {
            Event::PropertyNotify(e) if e.atom == property && e.state == Property::NEW_VALUE => {
                let part = read(&conn)?;
                if part.value.is_empty() {
                    return Some(all);
                }
                all.extend(part.value);
            }
            _ => {}
        }
    }
}

/// What the user had on it, in all its forms.
pub struct Clipboard(Vec<(u32, Vec<u8>)>);

impl Clipboard {
    pub fn keep() -> Self {
        let x = x();
        let Some(targets) = read_clipboard(x.atom("TARGETS")) else { return Self(Vec::new()) };
        let not_data =
            ["TARGETS", "TIMESTAMP", "MULTIPLE", "SAVE_TARGETS", "DELETE", "INSERT_SELECTION", "INSERT_PROPERTY"].map(|n| x.atom(n));
        let all = targets.as_chunks::<4>().0.iter().map(|n| u32::from_ne_bytes(*n)).filter(|t| !not_data.contains(t));
        Self(all.filter_map(|t| Some((t, read_clipboard(t)?))).collect())
    }

    /// Kept by the clipboard manager once this ends, if the desktop has one.
    pub fn restore(self) {
        offer(self.0);
        let (o, x) = (owner(), x());
        let manager = x.atom("CLIPBOARD_MANAGER");
        let has_manager = o.conn.get_selection_owner(manager).ok().and_then(|c| c.reply().ok()).is_some_and(|r| r.owner != NONE);
        if has_manager {
            let _ = o.conn.convert_selection(o.window, manager, x.atom("SAVE_TARGETS"), x.atom("SNAPLITE_E2E_SAVED"), CURRENT_TIME);
            let _ = o.conn.flush();
            thread::sleep(Duration::from_secs(2));
        }
    }
}

pub fn fill_clipboard(text: &str) {
    let x = x();
    let kinds = [x.atom("UTF8_STRING"), x.atom("text/plain;charset=utf-8"), x.atom("TEXT")];
    let mut all: Vec<(u32, Vec<u8>)> = kinds.iter().map(|&k| (k, text.as_bytes().to_vec())).collect();
    if text.is_ascii() {
        all.push((AtomEnum::STRING.into(), text.as_bytes().to_vec()));
    }
    offer(all);
}

pub fn text_on_clipboard() -> Option<String> {
    read_clipboard(x().atom("UTF8_STRING")).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// The same as other programs get it that ask for a picture that may be transparent.
pub fn png_on_clipboard() -> Option<Vec<u8>> {
    picture_on_clipboard()
}

pub fn picture_on_clipboard() -> Option<Vec<u8>> {
    read_clipboard(x().atom("image/png")).filter(|png| png.starts_with(b"\x89PNG"))
}
