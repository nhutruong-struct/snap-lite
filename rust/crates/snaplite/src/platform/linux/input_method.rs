//! Typing languages that need more than one key per letter, such as Vietnamese with Telex or Japanese. IBus and Fcitx both speak the
//! language of IBus on the bus. They are only asked while something is typed: else they would swallow the shortcuts.

use std::cell::{Cell, RefCell};

use snaplite_core::geometry::Rect;

use super::bus::{self, Listening, Message, value::Value};
use super::keys::Press;

const SERVICE: &str = "org.freedesktop.portal.IBus";
const PATH: &str = "/org/freedesktop/IBus";
const FACTORY: &str = "org.freedesktop.IBus.Portal";
const CONTEXT: &str = "org.freedesktop.IBus.InputContext";
/// What runs when the user has set up one.
const RUNNING: [&str; 3] = ["org.freedesktop.IBus", SERVICE, "org.fcitx.Fcitx5"];
/// SnapLite shows what is being typed as part of the text.
const SHOWS_DRAFTS: u32 = 1 << 0;
const CAN_FOCUS: u32 = 1 << 3;
const RELEASED: u32 = 1 << 30;

struct Context {
    path: String,
    _listening: [Listening; 4],
}

/// Who gets what the user writes.
#[derive(Clone, Copy)]
pub struct Writer {
    pub write: fn(&str),
    /// What the keys have made so far. It takes the place of the draft before, and is empty when there is none any more.
    pub draft: fn(&str),
}

/// What the input method is still working on.
#[derive(Default)]
struct Draft {
    text: String,
    is_shown: bool,
    /// What it was working on when the user went elsewhere, until it has heard of that. It may still write it.
    left: Option<String>,
}

thread_local! {
    static OPEN: RefCell<Option<Context>> = const { RefCell::new(None) };
    /// Nobody while nothing is typed.
    static WRITER: Cell<Option<Writer>> = const { Cell::new(None) };
    static DRAFT: RefCell<Draft> = RefCell::default();
}

fn tell(member: &str, body: Vec<Value>) {
    let path = OPEN.with_borrow(|c| c.as_ref().map(|c| c.path.clone()));
    if let Some(path) = path {
        bus::tell(SERVICE, &path, CONTEXT, member, body);
    }
}

/// The text of a message: its name, what is attached, the text itself, and how it looks.
fn text_in(message: &Message) -> Option<&str> {
    message.body.first()?.entries().get(2)?.text()
}

/// Changes the draft, and tells the writer when that is seen.
fn redraft(change: impl FnOnce(&mut Draft)) {
    let now = DRAFT.with_borrow_mut(|d| {
        let seen = |d: &Draft| if d.is_shown { d.text.clone() } else { String::new() };
        let before = seen(d);
        change(d);
        Some(seen(d)).filter(|now| *now != before)
    });
    if let (Some(now), Some(writer)) = (now, WRITER.get()) {
        (writer.draft)(&now);
    }
}

fn listen(path: &str) -> [Listening; 4] {
    let hear = |member, handler: fn(&Message)| bus::listen(path, CONTEXT, member, handler);
    [
        hear("CommitText", |m| {
            let (Some(text), Some(writer)) = (text_in(m), WRITER.get()) else { return };
            // Already there: the draft stayed when the user went elsewhere.
            let is_known = DRAFT.with_borrow_mut(|d| d.left.take_if(|left| left == text).is_some());
            if !is_known {
                DRAFT.with_borrow_mut(|d| d.is_shown = false); // it takes the place of the draft
                (writer.write)(text);
            }
        }),
        hear("UpdatePreeditText", |m| {
            let is_shown = m.body.get(2).and_then(Value::number) == Some(1);
            redraft(|d| (d.text, d.is_shown) = (text_in(m).unwrap_or_default().to_owned(), is_shown));
        }),
        hear("ShowPreeditText", |_| redraft(|d| d.is_shown = true)),
        hear("HidePreeditText", |_| redraft(|d| d.is_shown = false)),
    ]
}

/// The draft is a part of the text now, because the user went elsewhere: the input method has to forget it.
pub fn leave_draft() {
    let has_left = DRAFT.with_borrow_mut(|d| {
        let has_left = std::mem::take(&mut d.is_shown) && !d.text.is_empty();
        if has_left {
            d.left = Some(std::mem::take(&mut d.text));
        }
        has_left
    });
    if has_left {
        tell("Reset", vec![]);
    }
}

/// The user begins to type.
pub fn start(writer: Writer) {
    WRITER.set(Some(writer));
    if OPEN.with_borrow(Option::is_none) {
        if !RUNNING.iter().any(|name| bus::is_there(name)) {
            return;
        }
        let created = bus::call(SERVICE, PATH, FACTORY, "CreateInputContext", vec!["snaplite".into()]);
        let Some(path) = created.ok().and_then(|a| Some(a.first()?.text()?.to_owned())) else { return };
        let listening = listen(&path);
        OPEN.set(Some(Context { path, _listening: listening }));
        tell("SetCapabilities", vec![(SHOWS_DRAFTS | CAN_FOCUS).into()]);
    }
    tell("FocusIn", vec![]);
}

pub fn stop() {
    if WRITER.take().is_some() {
        leave_draft();
        tell("Reset", vec![]);
        tell("FocusOut", vec![]);
    }
}

/// The overlay is gone.
pub fn close() {
    stop();
    if let Some(context) = OPEN.take() {
        bus::tell(SERVICE, &context.path, "org.freedesktop.IBus.Service", "Destroy", vec![]);
    }
}

/// Where the next letter goes, on the screen.
pub fn place(caret: Rect) {
    if WRITER.get().is_some() {
        tell("SetCursorLocation", vec![caret.l.into(), caret.t.into(), caret.width().into(), caret.height().into()]);
    }
}

/// Returns whether the input method took the key.
pub fn takes(press: &Press, is_released: bool) -> bool {
    let path = OPEN.with_borrow(|c| c.as_ref().map(|c| c.path.clone())).filter(|_| WRITER.get().is_some());
    let Some(path) = path else { return false };
    let state = u32::from(press.state) | if is_released { RELEASED } else { 0 };
    let code = u32::from(press.code).saturating_sub(8); // as Linux counts them
    let answer = bus::call(SERVICE, &path, CONTEXT, "ProcessKeyEvent", vec![press.symbol.into(), code.into(), state.into()]);
    // What it wrote comes before the answer, and has to be there before the next key.
    while bus::dispatch() {}
    DRAFT.with_borrow_mut(|d| d.left = None);
    match answer {
        Ok(answer) => answer.first().and_then(Value::number) == Some(1),
        Err(_) => {
            WRITER.set(None); // it hangs or is gone: keys must not wait for it again
            false
        }
    }
}
