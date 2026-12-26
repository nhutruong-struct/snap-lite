//! What only the desktop can do, and does for every app that asks in the same way: dialogs for files, pictures of the screen on
//! Wayland, and whether the user likes it dark.

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use snaplite_core::pixels::Bitmap;
use snaplite_core::strings;

use super::bus::value::{Value, options};
use super::event_loop::{self, Timer};
use super::{bus, crash, now};

pub const DESKTOP: &str = "org.freedesktop.portal.Desktop";
pub const PATH: &str = "/org/freedesktop/portal/desktop";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SECOND: i64 = 10_000_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    /// By the user.
    Cancelled,
    /// The desktop cannot do it, or does not allow it.
    Failed(String),
}

thread_local!(static GIVEN_UP: Cell<bool> = const { Cell::new(false) });

/// Stops waiting for what is asked now, as if the user had cancelled it; what the desktop shows for it goes away.
pub fn give_up() {
    GIVEN_UP.set(true);
}

/// A name for something that is asked for; no two are the same.
pub fn new_token() -> String {
    thread_local!(static COUNT: Cell<u32> = const { Cell::new(0) });
    COUNT.set(COUNT.get() + 1);
    format!("snaplite{}", COUNT.get())
}

/// Asks for something that takes a while, such as a choice of the user, and waits for the result; everything else goes on meanwhile.
/// `patience` is in seconds, zero for as long as it takes.
pub fn request(
    interface: &str,
    member: &str,
    mut body: Vec<Value>,
    mut about: Vec<(&str, Value)>,
    patience: i64,
) -> Result<Value, Refusal> {
    let token = new_token();
    let sender = bus::own_name().trim_start_matches(':').replace('.', "_");
    let path = format!("{PATH}/request/{sender}/{token}");
    let answer = Rc::new(RefCell::new(None));
    // Before asking, or the answer could come first.
    let listening = {
        let answer = answer.clone();
        bus::listen(&path, REQUEST, "Response", move |m| {
            if let [code, results] = &m.body[..] {
                *answer.borrow_mut() = Some((code.number().unwrap_or(2), results.clone()));
            }
        })
    };
    about.push(("handle_token", token.as_str().into()));
    body.push(options(about));
    let interface = format!("org.freedesktop.portal.{interface}");
    // Its dialog is a window of the desktop, which GNOME leaves without the keyboard behind a window that stays in front, such as a pin.
    let shows_dialog = interface.ends_with(".FileChooser") && !super::screen::is_wayland();
    if shows_dialog {
        super::x::bring_forward_next(|w| super::x::process_of(w).is_some_and(is_desktop_program));
    }
    let asked = bus::call(DESKTOP, PATH, &interface, member, body);
    if asked.is_err() && shows_dialog {
        super::x::stop_looking();
    }
    asked.map_err(Refusal::Failed)?;
    let until = now() + patience * SECOND;
    let timer = Timer::new();
    if patience > 0 {
        timer.start(patience as u32 * 1000, || ()); // only to wake up
    }
    GIVEN_UP.set(false);
    event_loop::run_until(|| answer.borrow().is_some() || GIVEN_UP.get() || (patience > 0 && now() > until));
    timer.stop();
    if shows_dialog {
        super::x::stop_looking();
    }
    drop(listening);
    if answer.borrow().is_none() {
        // Nobody waits any more: what the desktop asks the user goes away.
        bus::tell(DESKTOP, &path, REQUEST, "Close", vec![]);
    }
    if GIVEN_UP.replace(false) && answer.borrow().is_none() {
        return Err(Refusal::Cancelled);
    }
    match answer.take() {
        Some((0, results)) => Ok(results),
        Some((1, _)) => Err(Refusal::Cancelled),
        // A dialog for files that is closed with Escape or its button has ended in another way to GNOME, but the user wanted nothing.
        Some((2, _)) if interface.ends_with(".FileChooser") => Err(Refusal::Cancelled),
        Some((code, _)) => Err(Refusal::Failed(format!("{member}: the desktop answered {code}"))),
        None => Err(Refusal::Failed(format!("{member}: no answer"))),
    }
}

/// Which version of an interface the desktop has; 0 when it has none.
pub fn version(interface: &str) -> i64 {
    let found = bus::property(DESKTOP, PATH, &format!("org.freedesktop.portal.{interface}"), "version");
    found.and_then(|v| v.number()).unwrap_or(0)
}

/// Tells the desktop which app this is, so that it can remember what the user allowed it. Only newer ones ask for it, and only apps
/// that are installed have a name.
pub fn introduce() {
    let _ = bus::call(DESKTOP, PATH, "org.freedesktop.host.portal.Registry", "Register", vec![super::APP_ID.into(), options(vec![])]);
}

/// Whether a process is the one of the desktop that shows the dialogs of portals for apps.
fn is_desktop_program(process: u32) -> bool {
    let command = fs::read(format!("/proc/{process}/cmdline")).unwrap_or_default();
    let program = command.split(|&b| b == 0).next().unwrap_or_default();
    let name = program.rsplit(|&b| b == b'/').next().unwrap_or_default();
    name.starts_with(b"xdg-desktop-portal")
}

// ---- files

/// The name of a window for the desktop, so that its dialog comes in front of it.
pub fn name_of(window: u32) -> Value {
    Value::Text(if window == 0 { String::new() } else { format!("x11:{window:x}") })
}

/// A path as the desktop wants it: bytes that end with a zero.
pub fn path_value(path: &Path) -> Value {
    let mut bytes = path.as_os_str().to_owned().into_vec();
    bytes.push(0);
    Value::Bytes(bytes)
}

pub fn path_in(uri: &str) -> Option<PathBuf> {
    Some(OsString::from_vec(bus::unescape(uri.strip_prefix("file://")?)).into())
}

pub fn uri_of(path: &Path) -> String {
    let bytes = path.as_os_str().to_owned().into_vec();
    let escaped = bytes.iter().map(|&b| match b {
        b'/' | b'-' | b'_' | b'.' | b'~' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    });
    format!("file://{}", escaped.collect::<String>())
}

/// The first file or folder that the user has chosen.
pub fn chosen_path(results: &Value) -> Option<PathBuf> {
    path_in(results.get("uris")?.entries().first()?.text()?)
}

// ---- the look

/// Whether the desktop is dark.
pub fn is_dark() -> bool {
    let what = vec!["org.freedesktop.appearance".into(), "color-scheme".into()];
    let answer = bus::call(DESKTOP, PATH, "org.freedesktop.portal.Settings", "Read", what);
    answer.is_ok_and(|a| a.first().and_then(Value::number) == Some(1))
}

// ---- the screen

/// A picture of all monitors. The desktop may ask the user whether SnapLite may do that, once.
pub fn screenshot() -> Result<Bitmap, String> {
    let results = request("Screenshot", "Screenshot", vec!["".into()], vec![("interactive", false.into())], 60).map_err(|refusal| {
        if let Refusal::Failed(why) = refusal {
            crash::log(&why);
        }
        strings::screen_unreadable().to_owned()
    })?;
    let path = results.get("uri").and_then(Value::text).and_then(path_in).ok_or_else(|| strings::screen_unreadable().to_owned())?;
    let picture = File::open(&path).map_err(|e| e.to_string());
    let picture = picture.and_then(|file| decode_png(BufReader::with_capacity(1 << 16, file)).map_err(|e| e.to_string()));
    let _ = fs::remove_file(&path); // made for this only
    picture.map_err(|e| format!("{}: {e}", path.display()))
}

fn decode_png(from: impl BufRead + Seek) -> Result<Bitmap, png::DecodingError> {
    let mut decoder = png::Decoder::new(from);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let (width, height) = (reader.info().width as i32, reader.info().height as i32);
    let (kind, _) = reader.output_color_type();
    let mut image = Bitmap::new(width, height);
    let mut rows = image.chunks_exact_mut(width.max(1) as usize);
    while let (Some(from), Some(to)) = (reader.next_row()?, rows.next()) {
        let from = from.data();
        let rgb = |r: u8, g: u8, b: u8| u32::from_be_bytes([0, r, g, b]);
        match kind {
            png::ColorType::Rgb => to.iter_mut().zip(from.as_chunks().0).for_each(|(t, &[r, g, b])| *t = rgb(r, g, b)),
            png::ColorType::Rgba => to.iter_mut().zip(from.as_chunks().0).for_each(|(t, &[r, g, b, _])| *t = rgb(r, g, b)),
            png::ColorType::GrayscaleAlpha => to.iter_mut().zip(from.as_chunks().0).for_each(|(t, &[g, _])| *t = rgb(g, g, g)),
            _ => to.iter_mut().zip(from).for_each(|(t, &g)| *t = rgb(g, g, g)),
        }
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_survive_as_uris() {
        for path in ["/home/a b/Ảnh.png", "/tmp/100%/x#1", "/"] {
            assert_eq!(path_in(&uri_of(Path::new(path))), Some(path.into()));
        }
        assert_eq!(uri_of(Path::new("/a b")), "file:///a%20b");
        assert_eq!(path_in("https://example.org"), None);
    }
}
