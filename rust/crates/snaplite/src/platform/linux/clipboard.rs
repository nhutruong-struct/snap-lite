//! Pictures and texts on the clipboard. With X11 it holds nothing itself: whoever copied last hands the content to everyone who
//! pastes, for as long as nobody else copies. On Wayland the desktop asks for the content at once and hands it on.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use snaplite_core::app::settings::ImageFormat;
use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;
use x11rb::connection::RequestConnection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, PropMode, Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
    SelectionRequestEvent,
};
use x11rb::wrapper::ConnectionExt as _;

use super::event_loop::{self, Timer};
use super::x::{self, Kind, x};
use super::{bus, screen};
use crate::export::{self, Picture};

/// How much is handed over at once. Everything larger goes in pieces of that size.
const PIECE: usize = 1 << 18;

/// Something that is ready for the clipboard.
#[derive(Clone)]
pub struct Content {
    is_text: bool,
    bytes: Rc<Vec<u8>>,
}

/// What goes to another program in pieces, one whenever it has taken the last.
struct Transfer {
    window: u32,
    property: u32,
    kind: u32,
    bytes: Rc<Vec<u8>>,
    sent: usize,
}

thread_local! {
    static OWN: RefCell<Option<Content>> = const { RefCell::new(None) };
    static WINDOW: Cell<u32> = const { Cell::new(0) };
    static SINCE: Cell<u32> = const { Cell::new(0) };
    /// Whether somebody has asked what there is since it was copied.
    static WAS_SEEN: Cell<bool> = const { Cell::new(false) };
    static TRANSFERS: RefCell<Vec<Transfer>> = const { RefCell::new(Vec::new()) };
    /// What arrived for pasting: `Some(None)` when there is no text.
    static ARRIVED: RefCell<Option<Option<Vec<u8>>>> = const { RefCell::new(None) };
}

impl Content {
    pub fn picture(source: &Bitmap, area: Rect) -> Option<Self> {
        let mut bytes = Vec::new();
        export::encode(&Picture::new(source, area), &mut bytes, ImageFormat::Png, 100).ok()?;
        Some(Self { is_text: false, bytes: Rc::new(bytes) })
    }

    pub fn text(text: &str) -> Self {
        Self { is_text: true, bytes: Rc::new(text.as_bytes().to_vec()) }
    }

    /// Returns false when the clipboard could not be taken.
    pub fn hand_over(self) -> bool {
        let front = needs_front().then(come_to_front).flatten();
        let has_it = self.take_over();
        if let Some(front) = front {
            event_loop::run_briefly(500, || WAS_SEEN.get());
            x::destroy(front);
        }
        has_it
    }

    fn take_over(self) -> bool {
        let x = x();
        let Some(window) = window() else { return false };
        // The clipboard wants to know since when, on the clock of the screen.
        let time = event_loop::time_there(window);
        let _ = x.conn.set_selection_owner(window, x.atoms.CLIPBOARD, time);
        let owner = x.conn.get_selection_owner(x.atoms.CLIPBOARD).ok().and_then(|o| o.reply().ok());
        if owner.is_none_or(|o| o.owner != window) {
            return false;
        }
        SINCE.set(time);
        WAS_SEEN.set(false);
        OWN.set(Some(self));
        true
    }

    fn kinds(&self) -> Vec<u32> {
        let a = &x().atoms;
        if self.is_text { vec![a.UTF8_STRING, a.TEXT_PLAIN, AtomEnum::STRING.into()] } else { vec![a.IMAGE_PNG] }
    }
}

/// KDE on Wayland passes on what an X11 program copies only while one of them has the keyboard. That is so while the overlay is open, but
/// not when a shortcut saves the whole screen.
fn needs_front() -> bool {
    thread_local!(static IS_KDE: Cell<Option<bool>> = const { Cell::new(None) });
    let is_kde = IS_KDE.get().unwrap_or_else(|| screen::is_wayland() && bus::is_there(bus::KWIN));
    IS_KDE.set(Some(is_kde));
    is_kde && !with_keyboard().is_some_and(event_loop::knows)
}

/// The window that has the keyboard, if X11 knows it.
fn with_keyboard() -> Option<u32> {
    x().conn.get_input_focus().ok()?.reply().ok().map(|f| f.focus)
}

/// A window that nobody sees gets the keyboard. Once it is gone the window before has it again.
fn come_to_front() -> Option<u32> {
    let x = x();
    let window = x::create_window(Kind::Floating, "SnapLite", Rect::from_size(0, 0, 1, 1)).ok()?;
    x.set_numbers(window, x.atoms._NET_WM_WINDOW_OPACITY, AtomEnum::CARDINAL, &[0]);
    x::show(window);
    x::activate(window);
    event_loop::run_briefly(500, || with_keyboard() == Some(window));
    Some(window)
}

/// The hidden window that owns the clipboard.
fn window() -> Option<u32> {
    if WINDOW.get() == 0 {
        WINDOW.set(x::create_window(Kind::Free, "SnapLite clipboard", Rect::from_size(-10, -10, 1, 1)).ok()?);
    }
    Some(WINDOW.get())
}

/// Every event comes by here, because those about pieces belong to windows of other programs.
pub fn see(event: &Event) {
    match event {
        Event::SelectionRequest(e) if e.owner == WINDOW.get() => answer(e),
        Event::SelectionClear(e) if e.owner == WINDOW.get() => OWN.set(None), // another program copied something
        Event::PropertyNotify(e) if e.state == Property::DELETE => send_next_piece(e.window, e.atom),
        Event::SelectionNotify(e) if e.requestor == WINDOW.get() => receive(e.property),
        _ => {}
    }
}

/// Another program pastes.
fn answer(e: &SelectionRequestEvent) {
    let x = x();
    let a = &x.atoms;
    let property = if e.property == x11rb::NONE { e.target } else { e.property }; // older programs leave it to us
    let content = OWN.with_borrow(Clone::clone).filter(|_| e.selection == a.CLIPBOARD);
    let done = content.is_some_and(|content| {
        if e.target == a.TARGETS {
            let mut all = vec![a.TARGETS, a.TIMESTAMP];
            all.extend(content.kinds());
            x.set_numbers(e.requestor, property, AtomEnum::ATOM, &all);
            WAS_SEEN.set(true);
        } else if e.target == a.TIMESTAMP {
            x.set_numbers(e.requestor, property, AtomEnum::INTEGER, &[SINCE.get()]);
        } else if content.kinds().contains(&e.target) {
            if content.bytes.len() <= PIECE.min(x.conn.maximum_request_bytes() / 2) {
                let _ = x.conn.change_property8(PropMode::REPLACE, e.requestor, property, e.target, &content.bytes);
            } else {
                let watch = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
                let _ = x.conn.change_window_attributes(e.requestor, &watch);
                x.set_numbers(e.requestor, property, a.INCR, &[content.bytes.len() as u32]);
                let transfer = Transfer { window: e.requestor, property, kind: e.target, bytes: content.bytes, sent: 0 };
                TRANSFERS.with_borrow_mut(|all| {
                    all.retain(|t| (t.window, t.property) != (e.requestor, property));
                    all.push(transfer);
                });
            }
        } else {
            return false;
        }
        true
    });
    let reply = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: e.time,
        requestor: e.requestor,
        selection: e.selection,
        target: e.target,
        property: if done { property } else { x11rb::NONE },
    };
    let _ = x.conn.send_event(false, e.requestor, EventMask::NO_EVENT, reply);
    x.flush();
}

fn send_next_piece(window: u32, property: u32) {
    TRANSFERS.with_borrow_mut(|all| {
        let Some(at) = all.iter().position(|t| (t.window, t.property) == (window, property)) else { return };
        let t = &mut all[at];
        let piece = &t.bytes[t.sent..t.bytes.len().min(t.sent + PIECE)];
        let _ = x().conn.change_property8(PropMode::REPLACE, window, property, t.kind, piece);
        t.sent += piece.len();
        // An empty one says that it is complete.
        if piece.is_empty() {
            all.remove(at);
        }
        x().flush();
    });
}

/// The answer to a request of this program.
fn receive(property: u32) {
    let (x, window) = (x(), WINDOW.get());
    let reply = (property != x11rb::NONE)
        .then(|| x.conn.get_property(true, window, property, AtomEnum::ANY, 0, 1 << 20).ok()?.reply().ok())
        .flatten()
        .filter(|r| r.type_ != x.atoms.INCR); // nobody pastes that much into a picture
    ARRIVED.set(Some(reply.map(|r| r.value)));
}

/// The text on the clipboard, if there is one.
pub fn read_text() -> Option<String> {
    if let Some(own) = OWN.with_borrow(Clone::clone) {
        return own.is_text.then(|| String::from_utf8_lossy(&own.bytes).into_owned());
    }
    let (x, window) = (x(), window()?);
    ARRIVED.set(None);
    let _ = x.conn.convert_selection(window, x.atoms.CLIPBOARD, x.atoms.UTF8_STRING, x.atoms.SNAPLITE_PASTE, x11rb::CURRENT_TIME);
    let (timer, is_late) = (Timer::new(), Rc::new(Cell::new(false)));
    let late = is_late.clone();
    timer.start(1000, move || late.set(true));
    event_loop::run_until(|| ARRIVED.with_borrow(Option::is_some) || is_late.get());
    timer.stop();
    let bytes = ARRIVED.take()??;
    Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"))
}

/// Before the program ends: lets the desktop keep what was copied, if it has something for that.
pub fn leave() {
    let (x, window) = (x(), WINDOW.get());
    let atom = |name: &[u8]| x.conn.intern_atom(false, name).ok()?.reply().ok().map(|a| a.atom);
    if window == 0 || OWN.with_borrow(Option::is_none) {
        return;
    }
    let (Some(manager), Some(save)) = (atom(b"CLIPBOARD_MANAGER"), atom(b"SAVE_TARGETS")) else { return };
    let owner = x.conn.get_selection_owner(manager).ok().and_then(|o| o.reply().ok()).map_or(0, |o| o.owner);
    if owner == x11rb::NONE {
        return;
    }
    ARRIVED.set(None);
    x.set_numbers(window, x.atoms.SNAPLITE_PASTE, AtomEnum::ATOM, &OWN.with_borrow(|c| c.as_ref().map(Content::kinds)).unwrap_or_default());
    let _ = x.conn.convert_selection(window, manager, save, x.atoms.SNAPLITE_PASTE, SINCE.get());
    event_loop::run_briefly(1000, || ARRIVED.with_borrow(Option::is_some));
}
