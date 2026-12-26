//! Messages of the desktop that come and go by themselves.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use snaplite_core::strings;

use super::bus::value::{Value, options, texts};
use super::{APP_ID, app, bus, dialog, event_loop, files};
use crate::settings_layout::Page;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// What a click on the last notification does.
#[derive(Default)]
pub enum Opens {
    #[default]
    Nothing,
    File(PathBuf),
    Shortcuts,
}

thread_local! {
    static LAST: Cell<u32> = const { Cell::new(0) };
    static OPENS: RefCell<Opens> = const { RefCell::new(Opens::Nothing) };
    static HAS_MARKUP: Cell<bool> = const { Cell::new(false) };
}

/// Has to be called once, to hear about clicks.
pub fn listen() {
    let listening = bus::listen(PATH, SERVICE, "ActionInvoked", |m| {
        if m.body.first().and_then(Value::number) == Some(LAST.get().into()) {
            match OPENS.take() {
                Opens::Shortcuts => app::open_settings(Page::Shortcuts),
                Opens::File(file) if file.exists() => files::show(&file),
                _ => {}
            }
        }
    });
    std::mem::forget(listening); // for as long as the program runs
    bus::ask(SERVICE, PATH, SERVICE, "GetCapabilities", vec![], |answer| {
        let can = answer.unwrap_or_default();
        HAS_MARKUP.set(can.first().is_some_and(|all| all.entries().iter().any(|c| c.text() == Some("body-markup"))));
    });
}

/// Does not wait for the desktop, which may have to start something for it. Where nothing shows notifications, warnings get a window.
pub fn show(title: &str, text: &str, is_warning: bool, opens: Opens) {
    let instead = is_warning.then(|| format!("{title}\n\n{text}"));
    let text = if HAS_MARKUP.get() { text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") } else { text.to_owned() };
    // A click anywhere on it is called "default".
    let actions = match opens {
        Opens::Nothing => texts(&[]),
        Opens::File(_) => texts(&["default", strings::show_file()]),
        Opens::Shortcuts => texts(&["default", strings::change_shortcut()]),
    };
    // Of the usual urgency, also warnings: urgent ones stay until they are clicked, in the way of the next picture.
    let hints = options(vec![("desktop-entry", APP_ID.into()), ("suppress-sound", true.into())]);
    // The last one goes away. KDE would not show it again with another text once its time was over.
    if LAST.get() != 0 {
        bus::tell(SERVICE, PATH, SERVICE, "CloseNotification", vec![LAST.take().into()]);
    }
    let body = vec!["SnapLite".into(), 0u32.into(), APP_ID.into(), title.into(), text.as_str().into(), actions, hints, 8000.into()];
    OPENS.set(opens);
    bus::ask(SERVICE, PATH, SERVICE, "Notify", body, |answer| match (answer, instead) {
        (Ok(answer), _) => LAST.set(answer.first().and_then(Value::number).unwrap_or(0) as u32),
        (Err(_), Some(warning)) => event_loop::soon(move || dialog::message(0, &warning)),
        _ => {}
    });
}
