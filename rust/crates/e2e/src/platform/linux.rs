//! Linux with X11: XTest for the mouse and the keys, `GetImage` for the photographs, the tree of windows with `_NET_WM_PID`, and what
//! GNOME tells screen readers for the icon in its top bar. The scene tells them about its part as an app does.
//!
//! Only GNOME on Ubuntu LTS is tried. Everything that SnapLite keeps is in the home folder, so each scenario gives it another one.

#[path = "linux/bus.rs"]
mod bus;
#[path = "linux/remote.rs"]
mod remote;

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio, exit};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use std::{env, thread};

use bus::{Bus, Value};
use snaplite_core::app::hotkey::Modifiers;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Key;
use snaplite_core::pixels::Bitmap;
use x11rb::connection::{Connection, RequestConnection as _};
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::protocol::xproto::{
    AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ChangeWindowAttributesAux, ClientMessageEvent, ConfigureWindowAux,
    ConnectionExt as _, CreateGCAux, CreateWindowAux, EventMask, ImageFormat, ImageOrder, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, KeyButMask,
    MOTION_NOTIFY_EVENT, MapState, PropMode, Property, QueryPointerReply, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
    SelectionRequestEvent, StackMode, WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

use super::{Button, Display, Usage};
use crate::feature::Feature;

/// What the program is called, and what its processes are called.
const PROGRAM: &str = "snaplite";
/// Where the desktop shortcut is, as the app names it.
const SHORTCUT: &str = "io.github.nhutruong_struct.SnapLite.desktop";
/// Desktops that show files on the desktop, as SnapLite knows them.
const DESKTOPS_WITH_ICONS: [&str; 9] = ["KDE", "XFCE", "X-Cinnamon", "MATE", "LXQt", "LXDE", "Unity", "ubuntu", "Deepin"];

// ---- the connection to X11

struct X {
    conn: RustConnection,
    root: u32,
    depth: u8,
    visual: u32,
    size: (i32, i32),
    /// Where the main display begins, which is 0,0 for the scenarios.
    origin: Point,
    atoms: Mutex<HashMap<&'static str, u32>>,
}

fn x() -> &'static X {
    static X: OnceLock<X> = OnceLock::new();
    X.get_or_init(|| {
        X::open().unwrap_or_else(|why| {
            eprintln!("{why}");
            exit(2)
        })
    })
}

impl X {
    fn open() -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(None).map_err(|e| format!("there is no X11 display: {e}"))?;
        let s = &conn.setup().roots[screen];
        let (root, depth, visual, size) = (s.root, s.root_depth, s.root_visual, (s.width_in_pixels as i32, s.height_in_pixels as i32));
        let mut x = Self { conn, root, depth, visual, size, origin: Point::default(), atoms: Mutex::default() };
        x.origin = x.monitors().first().map_or(Point::default(), |m| Point::new(m.l, m.t));
        Ok(x)
    }

    fn atom(&self, name: &'static str) -> u32 {
        let mut known = self.atoms.lock().unwrap_or_else(|e| e.into_inner());
        *known
            .entry(name)
            .or_insert_with(|| self.conn.intern_atom(false, name.as_bytes()).ok().and_then(|c| c.reply().ok()).map_or(NONE, |r| r.atom))
    }

    fn property(&self, window: u32, name: &'static str) -> Option<x11rb::protocol::xproto::GetPropertyReply> {
        self.conn.get_property(false, window, self.atom(name), AtomEnum::ANY, 0, 1 << 16).ok()?.reply().ok()
    }

    fn numbers(&self, window: u32, name: &'static str) -> Vec<u32> {
        self.property(window, name).and_then(|r| Some(r.value32()?.collect())).unwrap_or_default()
    }

    fn text(&self, window: u32, name: &'static str) -> String {
        self.property(window, name).map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default()
    }

    /// Waits until the server has done everything that was asked.
    fn sync(&self) {
        let _ = self.conn.get_input_focus().ok().and_then(|c| c.reply().ok());
    }

    /// In the pixels of the server, the main one first.
    fn monitors(&self) -> Vec<Rect> {
        let all = self.conn.randr_get_monitors(self.root, true).ok().and_then(|c| c.reply().ok()).map(|r| r.monitors);
        let mut all = all.unwrap_or_default();
        all.sort_by_key(|m| !m.primary);
        let found: Vec<Rect> = all
            .iter()
            .map(|m| Rect::from_size(m.x as i32, m.y as i32, m.width as i32, m.height as i32))
            .filter(|r| !r.is_empty())
            .collect();
        if found.is_empty() { vec![Rect::new(0, 0, self.size.0, self.size.1)] } else { found }
    }

    /// From the coordinates of the server to those of the scenarios, and back.
    fn ours(&self, r: Rect) -> Rect {
        r.offset(-self.origin.x, -self.origin.y)
    }

    fn theirs(&self, r: Rect) -> Rect {
        r.offset(self.origin.x, self.origin.y)
    }
}

fn says(program: &str, arguments: &[&str]) -> Option<String> {
    let output = Command::new(program).args(arguments).stderr(Stdio::null()).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn is_wayland() -> bool {
    env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland") || env::var_os("WAYLAND_DISPLAY").is_some()
}

// ---- before a run

/// The processes of the system: number, parent and name.
fn processes() -> Vec<(u32, u32, String)> {
    let all = fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter_map(|entry| {
        let process: u32 = entry.file_name().to_str()?.parse().ok()?;
        let stat = fs::read_to_string(entry.path().join("stat")).ok()?;
        let (name, rest) = stat.split_once(" (")?.1.rsplit_once(") ")?;
        let parent = rest.split(' ').nth(1)?.parse().ok()?;
        Some((process, parent, name.to_owned()))
    })
    .collect()
}

pub fn problems() -> Vec<String> {
    let mut all = Vec::new();
    if let Err(why) = x11rb::connect(None) {
        return vec![format!("there is no X11 display: {why}")];
    }
    if is_wayland() && photograph_by_shell(Rect::from_size(0, 0, 1, 1), &env::temp_dir().join("snaplite-e2e-probe.png")).is_err() {
        all.push("GNOME on Wayland gives the driver no pictures of the screen: start gnome-shell with --unsafe-mode".into());
    }
    let locked = Bus::session().and_then(|mut bus| {
        let answer = bus.call("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver", "org.gnome.ScreenSaver", "GetActive", vec![]);
        answer.ok()?.first()?.number()
    });
    if locked.is_some_and(|on| on != 0) {
        all.push("the screen is locked".into());
    }
    if processes().iter().any(|(_, _, name)| name == PROGRAM) {
        all.push("SnapLite runs already; exit it from the menu of its icon first".into());
    }
    all
}

/// Programs that record sound have a client; what the sound server does by itself has none.
pub fn is_microphone_used() -> bool {
    let listening = says("pactl", &["list", "short", "source-outputs"]).unwrap_or_default();
    listening.lines().any(|line| line.split('\t').nth(2).is_some_and(|client| client != "-"))
}

pub fn quiet_seconds() -> f64 {
    // Xwayland knows only what is done to its own windows; the window manager of GNOME knows all.
    if is_wayland() {
        const IDLE: &str = "org.gnome.Mutter.IdleMonitor";
        let answer =
            Bus::session().and_then(|mut bus| bus.call(IDLE, "/org/gnome/Mutter/IdleMonitor/Core", IDLE, "GetIdletime", vec![]).ok());
        return answer.and_then(|a| a.first()?.number()).map_or(0.0, |ms| ms as f64 / 1000.0);
    }
    let x = x();
    let info = x.conn.screensaver_query_info(x.root).ok().and_then(|c| c.reply().ok());
    info.map_or(0.0, |i| i.ms_since_user_input as f64 / 1000.0)
}

fn shows_desktop_icons() -> bool {
    let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    desktop.split(':').any(|d| DESKTOPS_WITH_ICONS.contains(&d))
}

pub fn missing(feature: Feature) -> Option<&'static str> {
    match feature {
        Feature::PickWindows | Feature::PickParts | Feature::Clicks if is_wayland() => {
            Some("GNOME on Wayland tells no app where windows are, nor of clicks elsewhere")
        }
        Feature::LongPictures if is_wayland() => Some("GNOME on Wayland asks or flashes for each picture of the screen"),
        Feature::PointerInPictures if is_wayland() => Some("GNOME on Wayland gives apps pictures of the screen without the pointer"),
        Feature::OwnShortcuts if is_wayland() => {
            Some("GNOME on Wayland lets no app have shortcuts; the user gives them to SnapLite in its settings")
        }
        Feature::BarLeftOut => Some("no window can be left out of the pictures of the screen here: the bar goes beside, or hides"),
        Feature::OtherRecorder => Some("no program that every Linux desktop has records the screen by a command; GNOME's is for its shell"),
        Feature::Mp4 => {
            let has = |encoder: &&str| says("gst-inspect-1.0", &["--exists", encoder]).is_some();
            let encoders = ["x264enc", "openh264enc", "nvh264enc", "vah264enc", "vaapih264enc"];
            (!encoders.iter().any(has)).then_some("GStreamer has no encoder for H.264 here; on Ubuntu gstreamer1.0-plugins-ugly has one")
        }
        Feature::Microphone => {
            let sources = says("pactl", &["list", "short", "sources"]).unwrap_or_default();
            let has = sources.lines().any(|line| line.split('\t').nth(1).is_some_and(|name| !name.ends_with(".monitor")));
            (!has).then_some("this computer has no microphone")
        }
        Feature::TrayIcon => {
            let has = Bus::session().is_some_and(|mut bus| bus.has_owner("org.kde.StatusNotifierWatcher"));
            (!has).then_some("this desktop shows no icons of apps; GNOME needs the extension for AppIndicators")
        }
        Feature::DesktopShortcut if !shows_desktop_icons() => Some("this desktop shows no files on the desktop"),
        Feature::SecondDisplay if x().monitors().len() < 2 => Some("this computer has only one display now"),
        Feature::Network => {
            let mut curl = Command::new("curl");
            let reached = curl.args(["-q", "--silent", "--head", "--max-time", "10", "--output", "/dev/null", "https://api.github.com"]);
            (!reached.status().is_ok_and(|s| s.success())).then_some("GitHub cannot be reached from here")
        }
        Feature::WarningWindow => {
            let shows = Bus::session().is_some_and(|mut bus| bus.has_owner("org.freedesktop.Notifications"));
            shows.then_some("the desktop shows notifications, and SnapLite warns in one")
        }
        _ => None,
    }
}

/// As users get it, without the tests.
pub fn build() -> Result<PathBuf, String> {
    let rust = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).map_err(|e| e.to_string())?;
    let output = Command::new("cargo")
        .args(["build", "--release", "--locked", "-p", "snaplite"])
        .current_dir(&rust)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("cargo build failed:\n{}", String::from_utf8_lossy(&output.stderr)));
    }
    let target = env::var_os("CARGO_TARGET_DIR").map_or_else(|| rust.join("target"), PathBuf::from);
    Ok(target.join("release").join(PROGRAM))
}

// ---- the app

pub fn settings_file(folder: &Path) -> PathBuf {
    folder.join(".config/SnapLite/settings.ini")
}

pub fn desktop_shortcut(folder: &Path) -> PathBuf {
    folder.join("Desktop").join(SHORTCUT)
}

/// What the last start was: the program and the folder of the scenario, and the file for SNAPLITE_TRACE.
static STARTED: Mutex<Option<(PathBuf, PathBuf, PathBuf)>> = Mutex::new(None);
/// The processes that this started, so that they are not left as zombies once they end.
static CHILDREN: Mutex<Vec<Child>> = Mutex::new(Vec::new());

fn launch(program: &Path, folder: &Path, trace: &Path, arguments: &[&str]) -> Result<u32, String> {
    let output = File::options().create(true).append(true).open(folder.join("output.txt")).map_err(|e| e.to_string())?;
    let errors = output.try_clone().map_err(|e| e.to_string())?;
    let mut command = Command::new(program);
    command
        .args(arguments)
        .env("HOME", folder)
        .env("XDG_CONFIG_HOME", folder.join(".config"))
        .env("XDG_DATA_HOME", folder.join(".local/share"))
        .env("XDG_CACHE_HOME", folder.join(".cache"))
        .env("XDG_STATE_HOME", folder.join(".local/state"))
        .env("SNAPLITE_TRACE", trace);
    for named in ["XDG_DESKTOP_DIR", "XDG_DOWNLOAD_DIR", "XDG_PICTURES_DIR", "XDG_VIDEOS_DIR"] {
        command.env_remove(named);
    }
    let child = command
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors)
        .spawn()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    let process = child.id();
    CHILDREN.lock().unwrap_or_else(|e| e.into_inner()).push(child);
    Ok(process)
}

pub fn start(app: &Path, folder: &Path, trace: &Path) -> Result<u32, String> {
    // A home has a desktop where the desktop shows one.
    if shows_desktop_icons() {
        fs::create_dir_all(folder.join("Desktop")).map_err(|e| e.to_string())?;
    }
    let process = launch(app, folder, trace, &[])?;
    *STARTED.lock().unwrap_or_else(|e| e.into_inner()) = Some((app.into(), folder.into(), trace.into()));
    Ok(process)
}

pub fn start_again(_app: &Path) {
    let started = STARTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some((program, folder, trace)) = started {
        let _ = launch(&program, &folder, &trace, &[]);
    }
}

/// GNOME on Wayland lets no app have shortcuts of its own: the user gives one in its settings to the command line of SnapLite, which is
/// run here as the desktop would. XTest reaches only what Xwayland shows, not the keys of the desktop.
pub fn shortcut_by_desktop(name: &str) -> bool {
    if !is_wayland() {
        return false;
    }
    // Before SnapLite has its name on the bus the command would start another SnapLite, which outlives this one; a key pressed that
    // early on X11 is lost as well.
    if !Bus::session().is_some_and(|mut bus| bus.has_owner("io.github.nhutruong_struct.SnapLite")) {
        return true;
    }
    let started = STARTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some((program, folder, trace)) = started {
        let _ = launch(&program, &folder, &trace, &[&format!("--{name}")]);
    }
    true
}

pub fn is_running(process: u32) -> bool {
    let mut children = CHILDREN.lock().unwrap_or_else(|e| e.into_inner());
    children.retain_mut(|c| c.try_wait().is_ok_and(|ended| ended.is_none()));
    if children.iter().any(|c| c.id() == process) {
        return true;
    }
    // One that ended and is not waited for yet is still there.
    let stat = fs::read_to_string(format!("/proc/{process}/stat")).unwrap_or_default();
    stat.rsplit_once(") ").is_some_and(|(_, rest)| !rest.starts_with('Z') && !rest.starts_with('X'))
}

/// Every window at the top that a process made, also those that cannot be seen; not the frames that the window manager put around them.
fn all_windows_of(process: u32) -> Vec<u32> {
    let x = x();
    let tree = x.conn.query_tree(x.root).ok().and_then(|c| c.reply().ok());
    let all = tree.map(|t| t.children).unwrap_or_default().into_iter().map(client_of);
    all.filter(|&w| x.numbers(w, "_NET_WM_PID").first() == Some(&process)).collect()
}

/// As when the user logs out: the X server goes, and with it the connection of every app to it. A program that has no window is
/// ended by the system.
pub fn ask_to_close(process: u32) {
    let x = x();
    for process in [Some(process), recorder_of(process)].into_iter().flatten() {
        match all_windows_of(process).first() {
            // That of the program that made the window.
            Some(&window) => {
                let _ = x.conn.kill_client(window);
            }
            // SAFETY: a signal to a process that this started.
            None => unsafe {
                libc::kill(process as i32, libc::SIGTERM);
            },
        }
    }
    x.sync();
}

pub fn kill(process: u32) {
    // SAFETY: the caller started it.
    unsafe { libc::kill(process as i32, libc::SIGKILL) };
}

/// SnapLite starts itself once more for that.
pub fn recorder_of(process: u32) -> Option<u32> {
    let is_recorder = |child: u32| {
        let line = fs::read(format!("/proc/{child}/cmdline")).unwrap_or_default();
        line.split(|&b| b == 0).any(|argument| argument == b"--recorder")
    };
    processes().into_iter().find(|&(child, parent, ref name)| parent == process && name == PROGRAM && is_recorder(child)).map(|p| p.0)
}

/// Its own memory: what is only in its pages, and what of it the system has put away.
pub fn usage(process: u32) -> Option<Usage> {
    let stat = fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
    let fields: Vec<&str> = stat.rsplit_once(") ")?.1.split(' ').collect();
    // SAFETY: it only answers.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
    let time = |at: usize| fields.get(at).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    // Counted from the state, which is the third field of the whole line.
    let cpu_seconds = (time(11) + time(12)) / ticks;
    let memory = fs::read_to_string(format!("/proc/{process}/smaps_rollup")).ok()?;
    let kilobytes = |name: &str| -> u64 {
        let line = memory.lines().find(|l| l.starts_with(name));
        line.and_then(|l| l[name.len()..].trim().trim_end_matches("kB").trim().parse().ok()).unwrap_or(0)
    };
    let own = kilobytes("Private_Clean:") + kilobytes("Private_Dirty:") + kilobytes("Swap:");
    Some(Usage { cpu_seconds, memory: own * 1024 })
}

// ---- the screen

fn scale() -> f32 {
    let x = x();
    let resources = x.conn.get_property(false, x.root, AtomEnum::RESOURCE_MANAGER, AtomEnum::STRING, 0, 1 << 20);
    let text = resources.ok().and_then(|c| c.reply().ok()).map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default();
    let dpi = text.lines().find_map(|l| l.strip_prefix("Xft.dpi:")).and_then(|v| v.trim().parse::<f32>().ok());
    dpi.map_or(1.0, |d| d / 96.0)
}

/// Where windows may go on each display. GNOME tells it for each one, other desktops for all of them together.
fn work_areas() -> Vec<Rect> {
    let x = x();
    let desktop = x.numbers(x.root, "_NET_CURRENT_DESKTOP").first().copied().unwrap_or(0);
    let gtk = match desktop {
        0 => x.numbers(x.root, "_GTK_WORKAREAS_D0"),
        1 => x.numbers(x.root, "_GTK_WORKAREAS_D1"),
        2 => x.numbers(x.root, "_GTK_WORKAREAS_D2"),
        _ => x.numbers(x.root, "_GTK_WORKAREAS_D3"),
    };
    let all = if gtk.len() >= 4 {
        gtk
    } else {
        let all = x.numbers(x.root, "_NET_WORKAREA");
        all.as_chunks::<4>().0.get(desktop as usize).map(|n| n.to_vec()).unwrap_or_default()
    };
    all.as_chunks::<4>().0.iter().map(|n| Rect::from_size(n[0] as i32, n[1] as i32, n[2] as i32, n[3] as i32)).collect()
}

pub fn displays() -> Vec<Display> {
    let (x, scale, work) = (x(), scale(), work_areas());
    let display = |bounds: Rect| {
        let size = |r: &Rect| r.width() as i64 * r.height() as i64;
        let inside = work.iter().map(|w| w.intersect(bounds)).filter(|w| !w.is_empty()).max_by_key(size);
        Display { bounds: x.ours(bounds), work: x.ours(inside.unwrap_or(bounds)), scale }
    };
    x.monitors().into_iter().map(display).collect()
}

/// The window of an app inside a frame of the window manager, or the window itself.
fn client_of(window: u32) -> u32 {
    let x = x();
    let mut search = VecDeque::from([(window, 0)]);
    while let Some((w, depth)) = search.pop_front() {
        if x.property(w, "WM_STATE").is_some_and(|p| p.type_ != NONE) {
            return w;
        }
        if depth < 3 {
            let children = x.conn.query_tree(w).ok().and_then(|c| c.reply().ok()).map(|t| t.children).unwrap_or_default();
            search.extend(children.into_iter().map(|c| (c, depth + 1)));
        }
    }
    window
}

/// Where the window of an app is seen, with the title bar of the window manager and without the shadow that some apps draw.
fn place_of(client: u32) -> Option<Rect> {
    let x = x();
    let size = x.conn.get_geometry(client).ok()?.reply().ok()?;
    let at = x.conn.translate_coordinates(client, x.root, 0, 0).ok()?.reply().ok()?;
    let edges = |name| x.numbers(client, name).first_chunk::<4>().map_or([0; 4], |n| n.map(|v| v as i32));
    let ([left, right, top, bottom], [l, r, t, b]) = (edges("_NET_FRAME_EXTENTS"), edges("_GTK_FRAME_EXTENTS"));
    let inner = Rect::from_size(at.dst_x as i32, at.dst_y as i32, size.width as i32, size.height as i32);
    Some(Rect::new(inner.l - left + l, inner.t - top + t, inner.r + right - r, inner.b + bottom - b))
}

/// A window as GNOME Shell knows it, also the windows of Wayland that Xwayland does not see.
struct ShellWindow {
    class: String,
    title: String,
    process: u32,
    /// In the coordinates of the desktop.
    place: Rect,
    has_keyboard: bool,
}

/// The windows that can be seen, from the top to the bottom.
fn shell_windows() -> Vec<ShellWindow> {
    const CODE: &str = "global.get_window_actors().map(a => a.meta_window).filter(w => !w.minimized && w.window_type != 10 /* tooltip */)\
        .map(w => { const r = w.get_frame_rect(); return [w.get_wm_class() || '', w.get_pid(), r.x, r.y, r.width, r.height, w.has_focus() ? 1 : 0, w.title || '']\
        .join('\\t'); }).reverse().join('\\n')";
    let said = wayland_hands().eval(CODE).unwrap_or_default();
    let window = |line: &str| {
        let mut parts = line.splitn(8, '\t');
        let class = parts.next()?.to_owned();
        let mut number = || parts.next()?.parse::<i64>().ok();
        let (process, l, t, w, h, focus) = (number()?, number()?, number()?, number()?, number()?, number()?);
        let title = parts.next().unwrap_or_default().to_owned();
        let place = Rect::from_size(l as i32, t as i32, w as i32, h as i32);
        Some(ShellWindow { class, title, process: process as u32, place, has_keyboard: focus != 0 })
    };
    said.lines().filter_map(window).collect()
}

pub fn windows(process: u32) -> Vec<Rect> {
    let x = x();
    if is_wayland() {
        // A dialog of the desktop counts once it has the keyboard, which a person gives it with a click: see answer_desktop_questions.
        let shown =
            shell_windows().into_iter().filter(|w| w.process == process || (w.class.starts_with("xdg-desktop-portal") && w.has_keyboard));
        return shown.map(|w| x.ours(w.place)).filter(|r| r.width() > 1 && r.height() > 1).collect();
    }
    let tree = x.conn.query_tree(x.root).ok().and_then(|c| c.reply().ok());
    let screen = Rect::new(0, 0, x.size.0, x.size.1);
    let tooltip = x.atom("_NET_WM_WINDOW_TYPE_TOOLTIP");
    let mut found = Vec::new();
    // The server lists them from the bottom to the top.
    for window in tree.map(|t| t.children).unwrap_or_default().into_iter().rev() {
        let attributes = x.conn.get_window_attributes(window).ok().and_then(|c| c.reply().ok());
        if attributes.is_none_or(|a| a.map_state != MapState::VIEWABLE || a.class == WindowClass::INPUT_ONLY) {
            continue;
        }
        let client = client_of(window);
        let owner = x.numbers(client, "_NET_WM_PID").first().copied();
        if owner.is_none_or(|o| o != process && !is_portal(o)) || x.numbers(client, "_NET_WM_WINDOW_TYPE").contains(&tooltip) {
            continue;
        }
        if let Some(r) = place_of(client).filter(|r| r.width() > 1 && r.height() > 1 && r.intersects(screen)) {
            found.push(x.ours(r));
        }
    }
    found
}

/// The program of the desktop that shows the dialogs for files of an app, which on Windows and macOS are windows of the app itself.
fn is_portal(process: u32) -> bool {
    let line = fs::read(format!("/proc/{process}/cmdline")).unwrap_or_default();
    let program = line.split(|&b| b == 0).next().unwrap_or_default();
    let name = program.rsplit(|&b| b == b'/').next().unwrap_or_default();
    name.starts_with(b"xdg-desktop-portal")
}

fn front_window() -> Option<u32> {
    let x = x();
    x.numbers(x.root, "_NET_ACTIVE_WINDOW").first().copied().filter(|&w| w != NONE)
}

/// GNOME on Wayland gives no new window the keyboard while one that stays on top has it, and an X11 program, as SnapLite is there,
/// cannot bring the window of a Wayland program forward, as it does on X11. The scene, which another process of this program shows,
/// is the window that stays on top.
pub fn let_others_come_forward() {
    if is_wayland() {
        wayland_hands().eval(
            "global.get_window_actors().map(a => a.meta_window).filter(w => w.get_wm_class() == 'SnapLite-e2e')\
            .forEach(w => w.unmake_above()); ''",
        );
    }
}

pub fn front_title() -> String {
    if is_wayland() {
        return wayland_hands().eval("global.display.focus_window ? global.display.focus_window.title || '' : ''").unwrap_or_default();
    }
    let x = x();
    let Some(window) = front_window() else { return String::new() };
    let title = x.text(window, "_NET_WM_NAME");
    if title.is_empty() { x.text(window, "WM_NAME") } else { title }
}

/// As the button in its title bar does.
pub fn close_front_window() {
    if is_wayland() {
        wayland_hands().eval("global.display.focus_window?.delete(global.get_current_time()); ''");
        return;
    }
    let x = x();
    let Some(window) = front_window() else { return };
    let event = ClientMessageEvent::new(32, window, x.atom("_NET_CLOSE_WINDOW"), [CURRENT_TIME, 2, 0, 0, 0]);
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    let _ = x.conn.send_event(false, x.root, mask, event);
    x.sync();
}

fn to_png(picture: &Bitmap) -> Result<Vec<u8>, String> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, picture.width() as u32, picture.height() as u32);
    encoder.set_color(png::ColorType::Rgb);
    let bytes: Vec<u8> = picture.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    encoder.write_header().and_then(|mut w| w.write_image_data(&bytes)).map_err(|e| e.to_string())?;
    Ok(file)
}

/// Pixels of 32 bits with the lowest byte first, as servers have them for 24 bits of colour on the computers that SnapLite runs on.
fn has_usual_pixels() -> bool {
    let x = x();
    let setup = x.conn.setup();
    let format = setup.pixmap_formats.iter().find(|f| f.depth == x.depth);
    x.depth == 24
        && format.is_some_and(|f| f.bits_per_pixel == 32)
        && setup.image_byte_order == ImageOrder::LSB_FIRST
        && cfg!(target_endian = "little")
}

pub fn photograph(area: Rect, file: &Path) -> Result<(), String> {
    let x = x();
    if is_wayland() {
        return photograph_by_shell(x.theirs(area), file);
    }
    if !has_usual_pixels() {
        return Err(format!("the X server has pixels of {} bits, which the driver cannot read", x.depth));
    }
    let r = x.theirs(area);
    let image = x.conn.get_image(ImageFormat::Z_PIXMAP, x.root, r.l as i16, r.t as i16, r.width() as u16, r.height() as u16, !0);
    let image = image.map_err(|e| e.to_string())?.reply().map_err(|e| format!("the screen cannot be read there: {e}"))?;
    let pixels: Vec<u32> = image.data.as_chunks::<4>().0.iter().map(|p| u32::from_le_bytes([p[0], p[1], p[2], 0])).collect();
    if pixels.len() != (area.width() * area.height()) as usize {
        return Err("the X server gives a picture of another size".into());
    }
    fs::write(file, to_png(&Bitmap::from_pixels(area.width(), area.height(), pixels))?).map_err(|e| e.to_string())
}

/// Xwayland sees only its own windows. GNOME lets any program take pictures of the screen where it runs in its unsafe mode, as a
/// computer for tests does.
fn photograph_by_shell(r: Rect, file: &Path) -> Result<(), String> {
    const SHOT: &str = "org.gnome.Shell.Screenshot";
    let mut bus = Bus::session().ok_or("there is no session bus")?;
    let file = std::path::absolute(file).map_err(|e| e.to_string())?;
    let body = vec![
        Value::I32(r.l),
        Value::I32(r.t),
        Value::I32(r.width()),
        Value::I32(r.height()),
        Value::Bool(false),
        file.to_string_lossy().as_ref().into(),
    ];
    let answer = bus.call(SHOT, "/org/gnome/Shell/Screenshot", SHOT, "ScreenshotArea", body)?;
    match answer.first() {
        Some(Value::Bool(true)) => Ok(()),
        _ => Err("GNOME takes no pictures of the screen for others: gnome-shell has to run with --unsafe-mode".into()),
    }
}

// ---- mouse and keyboard

fn fake(kind: u8, detail: u8, at: Option<Point>) {
    let x = x();
    let at = at.unwrap_or_default();
    let _ = x.conn.xtest_fake_input(kind, detail, CURRENT_TIME, x.root, at.x as i16, at.y as i16, 0);
    x.sync();
    thread::sleep(Duration::from_millis(8));
}

/// On Wayland, the remote desktop of GNOME, with a stream for each monitor.
fn wayland_hands() -> std::sync::MutexGuard<'static, remote::Remote> {
    static ANSWERING: OnceLock<()> = OnceLock::new();
    let hands = open_wayland_hands();
    ANSWERING.get_or_init(|| drop(thread::spawn(answer_desktop_questions)));
    hands
}

fn open_wayland_hands() -> std::sync::MutexGuard<'static, remote::Remote> {
    remote::remote(|| {
        let x = x();
        let all = x.conn.randr_get_monitors(x.root, true).ok().and_then(|c| c.reply().ok()).map(|r| r.monitors).unwrap_or_default();
        let name =
            |atom: u32| x.conn.get_atom_name(atom).ok().and_then(|c| c.reply().ok()).map(|r| String::from_utf8_lossy(&r.name).into_owned());
        let named =
            all.iter().filter_map(|m| Some((name(m.name)?, Rect::from_size(m.x as i32, m.y as i32, m.width as i32, m.height as i32))));
        named.collect()
    })
}

/// When the user last allowed an app pictures of the screen, in a dialog of GNOME.
static ANSWERED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn desktop_answered() -> Option<Instant> {
    *ANSWERED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// GNOME asks the user before it gives an app pictures of the screen: once for pictures while its portal runs, and for each recording
/// that it does not remember. A person answers that; so does this, as soon as such a dialog shows, choosing the monitor with the
/// pointer. Its dialogs come without the keyboard, as the window of an app on Xwayland means nothing to it as their parent, so a
/// person clicks one first; this does too, on its title. Behind the scene, which stays in front, nobody could see the dialog, so it
/// comes to the front first.
fn answer_desktop_questions() {
    loop {
        thread::sleep(Duration::from_millis(300));
        let asks = |w: &ShellWindow| w.title == "Screenshot" || w.title == "Share Screen";
        let open = |w: &ShellWindow| w.class == "xdg-desktop-portal-gnome" && (!w.has_keyboard || asks(w));
        let Some(dialog) = shell_windows().into_iter().find(open) else { continue };
        thread::sleep(Duration::from_millis(400)); // it comes with an animation, which may move it
        let dialog = shell_windows().into_iter().find(open).unwrap_or(dialog);
        let mut hands = wayland_hands();
        let back = hands.pointer().map(|(at, _)| at);
        hands.eval(
            "global.get_window_actors().map(a => a.meta_window).filter(w => w.get_wm_class() == 'xdg-desktop-portal-gnome')\
            .forEach(w => w.make_above()); ''",
        );
        thread::sleep(Duration::from_millis(300));
        let r = dialog.place;
        let mut click = |at: Point| {
            hands.move_to(at);
            thread::sleep(Duration::from_millis(100));
            for down in [true, false] {
                hands.button(1, down);
                thread::sleep(Duration::from_millis(60));
            }
            thread::sleep(Duration::from_millis(300));
        };
        click(Point::new((r.l + r.r) / 2, r.t + 16)); // its title
        // A monitor that it remembers is chosen already, and a click on it would take it back.
        for _ in 0..3 {
            if dialog.title != "Share Screen" || share_is_on(r) {
                break;
            }
            click(monitor_in_dialog(r, back.unwrap_or_default()));
        }
        if asks(&dialog) {
            click(Point::new(r.r - 32, r.t + 16)); // Share, at the right end of its header
            *ANSWERED.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        }
        if let Some(at) = back {
            hands.move_to(at);
        }
        drop(hands);
        thread::sleep(Duration::from_secs(1));
    }
}

/// Whether Share, at the right end of the header of that dialog, can be clicked: it is in the strong colour of the theme then, and pale
/// while no monitor is chosen.
fn share_is_on(dialog: Rect) -> bool {
    let file = env::temp_dir().join("snaplite-e2e-share.png");
    let button = Rect::new(dialog.r - 70, dialog.t + 8, dialog.r - 8, dialog.t + 40);
    let picture = photograph_by_shell(button, &file).ok().and_then(|()| fs::read(&file).ok());
    let picture = picture.and_then(|bytes| crate::picture::from_png(&bytes).ok());
    let is_strong = |c: u32| {
        let channels = [(c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF];
        channels.iter().max().unwrap_or(&0) - channels.iter().min().unwrap_or(&0) > 120
    };
    picture.is_some_and(|p| p.iter().filter(|&&c| is_strong(c)).count() > 50)
}

/// Where the dialog that asks which screen to share shows the monitor with that point: a picture of each, placed as they are, in a box
/// that is the same part of every such dialog.
fn monitor_in_dialog(dialog: Rect, point: Point) -> Point {
    let monitors = x().monitors();
    let chosen = monitors.iter().find(|m| m.contains(point)).or(monitors.first()).copied().unwrap_or_default();
    let all = monitors.iter().fold(chosen, |a, m| a.union(*m));
    let (w, h) = (dialog.width() as f64, dialog.height() as f64);
    let (l, t, r, b) = (dialog.l as f64 + 0.067 * w, dialog.t as f64 + 0.346 * h, dialog.l as f64 + 0.938 * w, dialog.t as f64 + 0.922 * h);
    let scale = ((r - l) / all.width() as f64).min((b - t) / all.height() as f64);
    let (left, top) = (l + ((r - l) - all.width() as f64 * scale) / 2.0, t + ((b - t) - all.height() as f64 * scale) / 2.0);
    let (cx, cy) = ((chosen.l + chosen.r) as f64 / 2.0, (chosen.t + chosen.b) as f64 / 2.0);
    Point::new((left + (cx - all.l as f64) * scale) as i32, (top + (cy - all.t as f64) * scale) as i32)
}

/// Waits until GNOME has the pointer as it was told.
fn wait_for_pointer(is_done: impl Fn(Point, u32) -> bool) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        if wayland_hands().pointer().is_none_or(|(at, mask)| is_done(at, mask)) {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// The key of X11 for each modifier, in the order in which they are pressed.
fn modifier_symbols(held: Modifiers) -> Vec<u32> {
    let all = [(held.ctrl, 0xFFE3), (held.alt, 0xFFE9), (held.shift, 0xFFE1), (held.win, 0xFFEB)];
    all.iter().filter(|m| m.0).map(|m| m.1).collect()
}

fn hold_on_wayland(held: Modifiers, down: bool) {
    let mut symbols = modifier_symbols(held);
    if !down {
        symbols.reverse();
    }
    let mut hands = wayland_hands();
    for symbol in symbols {
        hands.key(symbol, down);
        thread::sleep(Duration::from_millis(8));
    }
}

fn tap_on_wayland(symbol: u32) {
    for down in [true, false] {
        wayland_hands().key(symbol, down);
        thread::sleep(Duration::from_millis(8));
    }
}

pub fn mouse() -> Point {
    let x = x();
    if is_wayland() {
        let at = wayland_hands().pointer().map_or(Point::default(), |(at, _)| at);
        return Point::new(at.x - x.origin.x, at.y - x.origin.y);
    }
    let at = x.conn.query_pointer(x.root).ok().and_then(|c| c.reply().ok());
    at.map_or(Point::default(), |p| Point::new(p.root_x as i32 - x.origin.x, p.root_y as i32 - x.origin.y))
}

/// Waits until the server has done what the mouse was told. While the window manager holds the mouse, for a moment after keys changed
/// for example, what it does waits in the server, but the keys do not: else a key could come before the click that it follows.
fn wait_for_mouse(is_done: impl Fn(&QueryPointerReply) -> bool) {
    let x = x();
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        if x.conn.query_pointer(x.root).ok().and_then(|c| c.reply().ok()).is_none_or(|p| is_done(&p)) {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

pub fn move_mouse(to: Point) {
    let origin = x().origin;
    let at = Point::new(to.x + origin.x, to.y + origin.y);
    if is_wayland() {
        wayland_hands().move_to(at);
        return wait_for_pointer(|now, _| now == at);
    }
    fake(MOTION_NOTIFY_EVENT, 0, Some(at));
    wait_for_mouse(|p| (p.root_x as i32, p.root_y as i32) == (at.x, at.y));
}

/// X11 itself tells a double click from two clicks.
pub fn press_mouse(button: Button, down: bool, _clicks: i64) {
    let number = if button == Button::Left { 1 } else { 3 };
    let mask = u16::from(if button == Button::Left { KeyButMask::BUTTON1 } else { KeyButMask::BUTTON3 });
    if is_wayland() {
        wayland_hands().button(number, down);
        return wait_for_pointer(|_, now| (now & u32::from(mask) != 0) == down);
    }
    fake(if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT }, number, None);
    wait_for_mouse(|p| (u16::from(p.mask) & mask != 0) == down);
}

pub fn turn_wheel(steps: i32, held: Modifiers) {
    if is_wayland() {
        hold_on_wayland(held, true);
        wayland_hands().wheel(steps);
        return hold_on_wayland(held, false);
    }
    let keys = Keyboard::read();
    keys.hold(held, true);
    let number = if steps > 0 { 4 } else { 5 };
    for _ in 0..steps.abs() {
        fake(BUTTON_PRESS_EVENT, number, None);
        fake(BUTTON_RELEASE_EVENT, number, None);
        thread::sleep(Duration::from_millis(30));
    }
    keys.hold(held, false);
}

/// Which characters are on which key, as the server has it now.
struct Keyboard {
    first: u8,
    per_key: usize,
    symbols: Vec<u32>,
}

const NAMED: [(Key, u32); 17] = [
    (Key::Escape, 0xFF1B),
    (Key::Enter, 0xFF0D),
    (Key::Space, 0x20),
    (Key::Backspace, 0xFF08),
    (Key::Delete, 0xFFFF),
    (Key::Insert, 0xFF63),
    (Key::Left, 0xFF51),
    (Key::Right, 0xFF53),
    (Key::Up, 0xFF52),
    (Key::Down, 0xFF54),
    (Key::Home, 0xFF50),
    (Key::End, 0xFF57),
    (Key::PageUp, 0xFF55),
    (Key::PageDown, 0xFF56),
    (Key::PrintScreen, 0xFF61),
    (Key::Pause, 0xFF13),
    (Key::ScrollLock, 0xFF14),
];

fn symbol_of(key: Key) -> u32 {
    match key {
        Key::Char(c @ ('A'..='Z' | '0'..='9')) => c.to_ascii_lowercase() as u32,
        Key::F(n @ 1..=24) => 0xFFBD + n as u32,
        other => NAMED.iter().find(|n| n.0 == other).map(|n| n.1).unwrap_or_else(|| panic!("X11 has no key for {other:?}")),
    }
}

/// What X11 calls a character.
fn symbol_of_letter(letter: char) -> u32 {
    match letter as u32 {
        code @ (0x20..=0x7E | 0xA0..=0xFF) => code,
        code => 0x0100_0000 | code,
    }
}

impl Keyboard {
    fn read() -> Self {
        let x = x();
        let (first, last) = (x.conn.setup().min_keycode, x.conn.setup().max_keycode);
        let keys = x.conn.get_keyboard_mapping(first, last - first + 1).ok().and_then(|c| c.reply().ok());
        let (per_key, symbols) = keys.map_or((1, Vec::new()), |k| (k.keysyms_per_keycode.max(1) as usize, k.keysyms));
        Self { first, per_key, symbols }
    }

    /// The key that has it, and whether Shift goes with it.
    fn find(&self, symbol: u32) -> Option<(u8, bool)> {
        self.symbols.chunks(self.per_key).enumerate().find_map(|(i, on)| {
            let at = on.iter().take(2).position(|&s| s == symbol)?;
            Some((self.first + i as u8, at == 1))
        })
    }

    /// Keys that type nothing. Not the 8th, which is no key for Linux, so that Mutter drops it.
    fn spare(&self) -> Vec<u8> {
        let all = self.symbols.chunks(self.per_key).enumerate();
        let codes = all.filter(|(_, on)| on.iter().all(|&s| s == 0)).map(|(i, _)| self.first + i as u8);
        codes.filter(|&code| code > 8).collect()
    }

    fn press(&self, code: u8, down: bool) {
        fake(if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT }, code, None);
    }

    /// Presses the modifiers in this order, and releases them in the other one.
    fn hold(&self, held: Modifiers, down: bool) {
        let all = [(held.ctrl, 0xFFE3), (held.alt, 0xFFE9), (held.shift, 0xFFE1), (held.win, 0xFFEB)];
        let mut used: Vec<u8> = all.iter().filter(|m| m.0).filter_map(|m| Some(self.find(m.1)?.0)).collect();
        if !down {
            used.reverse();
        }
        for code in used {
            self.press(code, down);
        }
    }

    fn tap(&self, code: u8, held: Modifiers) {
        self.hold(held, true);
        self.press(code, true);
        self.press(code, false);
        self.hold(held, false);
    }
}

pub fn press_key(key: Key, held: Modifiers) {
    if is_wayland() {
        hold_on_wayland(held, true);
        tap_on_wayland(symbol_of(key));
        return hold_on_wayland(held, false);
    }
    let keys = Keyboard::read();
    let symbol = symbol_of(key);
    let Some((code, _)) = keys.find(symbol) else { panic!("the keyboard has no key for {key:?}") };
    keys.tap(code, held);
}

/// A letter that the keyboard has comes as its key, with Shift if it needs it. Any other one is put on a key that types nothing for as
/// long as it takes, as programs for typing do it on X11. On Wayland that is the keyboard of Xwayland, and the key is pressed by its
/// number, which Mutter passes on as it is.
pub fn type_text(text: &str) {
    let x = x();
    let letters: Vec<char> = text.chars().collect();
    let mut keys = Keyboard::read();
    let mut at = 0;
    while at < letters.len() {
        let spare = keys.spare();
        let mut lent: Vec<(u32, u8)> = Vec::new();
        let mut end = at;
        // As many letters as there are keys for them.
        while end < letters.len() {
            let symbol = symbol_of_letter(letters[end]);
            if keys.find(symbol).is_none() && !lent.iter().any(|l| l.0 == symbol) {
                let Some(&code) = spare.get(lent.len()) else { break };
                let mut on = vec![0; keys.per_key];
                on[0] = symbol;
                if keys.per_key > 1 {
                    on[1] = symbol;
                }
                let _ = x.conn.change_keyboard_mapping(1, code, keys.per_key as u8, &on);
                lent.push((symbol, code));
            }
            end += 1;
        }
        if !lent.is_empty() {
            x.sync();
            keys = Keyboard::read();
        }
        for &letter in &letters[at..end] {
            let symbol = symbol_of_letter(letter);
            match keys.find(symbol) {
                Some((code, _)) if is_wayland() && lent.iter().any(|l| l.1 == code) => {
                    for down in [true, false] {
                        wayland_hands().key_code(code, down);
                        thread::sleep(Duration::from_millis(8));
                    }
                }
                Some(_) if is_wayland() => tap_on_wayland(symbol),
                Some((code, shift)) => keys.tap(code, Modifiers { shift, ..Modifiers::NONE }),
                None => {}
            }
        }
        if !lent.is_empty() {
            // The app reads what a key means when the key comes, which takes a moment.
            thread::sleep(Duration::from_millis(300));
            for (_, code) in &lent {
                let _ = x.conn.change_keyboard_mapping(1, *code, keys.per_key as u8, &vec![0; keys.per_key]);
            }
            x.sync();
            keys = Keyboard::read();
        }
        if end == at {
            break; // no key is free
        }
        at = end;
    }
}

// ---- what screen readers are told

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const NOTHING: &str = "/org/a11y/atspi/null";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const APPLICATION: &str = "org.a11y.atspi.Application";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

type Thing = (String, String);

fn ask(bus: &mut Bus, thing: &Thing, interface: &str, member: &str, body: Vec<Value>) -> Vec<Value> {
    bus.call(&thing.0, &thing.1, interface, member, body).unwrap_or_default()
}

fn children_of(bus: &mut Bus, thing: &Thing) -> Vec<Thing> {
    let answer = ask(bus, thing, ACCESSIBLE, "GetChildren", vec![]);
    let all = answer.first().map_or(&[][..], Value::entries).iter().filter_map(|entry| match entry.entries() {
        [app, path] => Some((app.text()?.to_owned(), path.text()?.to_owned())),
        _ => None,
    });
    all.filter(|t| t.1 != NOTHING).take(500).collect()
}

fn text_of(answer: &[Value]) -> String {
    answer.first().and_then(Value::text).unwrap_or_default().to_owned()
}

fn name_of(bus: &mut Bus, thing: &Thing) -> String {
    text_of(&ask(bus, thing, PROPERTIES, "Get", vec![ACCESSIBLE.into(), "Name".into()]))
}

/// The extension of GNOME that shows such icons opens the menu on one click, and has the app do what it does on a click on two.
pub fn clicks_on_tray_icon() -> i64 {
    2
}

/// The icon is a menu in the top bar of GNOME, with the title that SnapLite gives it.
pub fn tray_icon(_process: u32) -> Option<Point> {
    let mut bus = Bus::accessibility()?;
    let apps = children_of(&mut bus, &(REGISTRY.into(), ROOT.into()));
    let shell = apps.into_iter().find(|app| name_of(&mut bus, app) == "gnome-shell")?;
    let mut search = VecDeque::from([(shell, 0)]);
    let mut count = 0;
    while let Some((thing, depth)) = search.pop_front() {
        count += 1;
        if count > 5000 {
            break;
        }
        if depth > 0
            && name_of(&mut bus, &thing) == "SnapLite"
            && text_of(&ask(&mut bus, &thing, ACCESSIBLE, "GetRoleName", vec![])) == "menu"
        {
            let answer = ask(&mut bus, &thing, COMPONENT, "GetExtents", vec![0u32.into()]);
            let numbers: Vec<i64> = answer.first()?.entries().iter().filter_map(Value::number).collect();
            let [l, t, w, h] = numbers[..] else { return None };
            let r = x().ours(Rect::from_size(l as i32, t as i32, w as i32, h as i32));
            return (w > 0 && h > 0).then(|| Point::new((r.l + r.r) / 2, (r.t + r.b) / 2));
        }
        if depth < 24 {
            search.extend(children_of(&mut bus, &thing).into_iter().map(|c| (c, depth + 1)));
        }
    }
    None
}

// ---- the clipboard

/// Larger data goes in parts, as ICCCM wants.
const PART: usize = 256 * 1024;

/// What this process offers on the clipboard, served by a thread with a connection of its own.
struct Owner {
    conn: RustConnection,
    window: u32,
    offer: Mutex<Vec<(u32, Vec<u8>)>>,
}

fn owner() -> &'static Owner {
    static OWNER: OnceLock<Owner> = OnceLock::new();
    OWNER.get_or_init(|| {
        let (conn, screen) = x11rb::connect(None).unwrap_or_else(|_| exit(2));
        let root = conn.setup().roots[screen].root;
        let window = conn.generate_id().unwrap_or_else(|_| exit(2));
        let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        let _ = conn.create_window(0, window, root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux);
        let _ = conn.flush();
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
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen].root;
    let window = conn.generate_id().ok()?;
    let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    conn.create_window(0, window, root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).ok()?;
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

pub fn picture_on_clipboard() -> Option<Vec<u8>> {
    read_clipboard(x().atom("image/png")).filter(|png| png.starts_with(b"\x89PNG"))
}

// ---- sound

pub fn play(file: &Path) -> Result<Child, String> {
    Command::new("paplay").arg(file).spawn().map_err(|e| format!("paplay: {e}"))
}

/// Nothing that every Linux desktop has can do it, so [`missing`] leaves [`Feature::OtherRecorder`] out.
pub fn record_beside(_file: &Path) -> Result<Child, String> {
    Err("there is no other program that records".into())
}

// ---- the scene

const SCENE_TITLE: &str = "e2e scene";
const WINDOW_PATH: &str = "/org/a11y/atspi/accessible/scene";
const PART_PATH: &str = "/org/a11y/atspi/accessible/part";

/// What the scene tells: about itself as an app, its window and the part in it. `window` is on the screen, `part` in the window.
fn answer_about_scene(m: &bus::Message, me: &str, window: Rect, part: Rect) -> Option<Vec<Value>> {
    let node = [ROOT, WINDOW_PATH, PART_PATH].iter().position(|p| *p == m.path);
    let thing = |path: &str| Value::Struct(vec![me.into(), Value::Path(path.into())]);
    let Some(node) = node else {
        return match (m.interface.as_str(), m.member.as_str()) {
            ("org.freedesktop.DBus.Peer", "Ping") => Some(vec![]),
            _ => None,
        };
    };
    let children: Vec<Value> = match node {
        0 => vec![thing(WINDOW_PATH)],
        1 => vec![thing(PART_PATH)],
        _ => vec![],
    };
    let (name, role, role_name) = [("e2e", 75u32, "application"), (SCENE_TITLE, 23, "frame"), ("part", 43, "push button")][node];
    let parent = match node {
        0 => Value::Struct(vec!["".into(), Value::Path(NOTHING.into())]),
        1 => thing(ROOT),
        _ => thing(WINDOW_PATH),
    };
    let whole = Rect::from_size(0, 0, window.width(), window.height());
    let (on_screen, in_window) = if node == 2 { (part.offset(window.l, window.t), part) } else { (window, whole) };
    let property = |interface: &str, named: &str| -> Option<Value> {
        Some(match (interface, named) {
            (ACCESSIBLE, "Name") => name.into(),
            (ACCESSIBLE, "Description" | "AccessibleId") => "".into(),
            (ACCESSIBLE, "Parent") => parent.clone(),
            (ACCESSIBLE, "ChildCount") => Value::I32(children.len() as i32),
            (ACCESSIBLE, "Locale") => "en_US.UTF-8".into(),
            (APPLICATION, "ToolkitName") if node == 0 => "e2e".into(),
            (APPLICATION, "Version") if node == 0 => "1".into(),
            (APPLICATION, "AtspiVersion") if node == 0 => "2.1".into(),
            (APPLICATION, "Id") if node == 0 => Value::I32(1),
            _ => return None,
        })
    };
    let text = |m: &bus::Message, i: usize| m.body.get(i).and_then(Value::text).unwrap_or_default().to_owned();
    let place = |to: i64| if to == 0 { on_screen } else { in_window };
    let to = m.body.first().and_then(Value::number).unwrap_or(0);
    let r = place(to);
    Some(match (m.interface.as_str(), m.member.as_str()) {
        (PROPERTIES, "Get") => vec![Value::Variant(Box::new(property(&text(m, 0), &text(m, 1))?))],
        (PROPERTIES, "GetAll") => {
            let names = ["Name", "Description", "Parent", "ChildCount", "Locale", "AccessibleId", "ToolkitName", "Version", "AtspiVersion"];
            let interface = text(m, 0);
            let pair = |n: &&str| Some(Value::Pair(Box::new((*n).into()), Box::new(Value::Variant(Box::new(property(&interface, n)?)))));
            vec![Value::List("{sv}".into(), names.iter().filter_map(pair).collect())]
        }
        (ACCESSIBLE, "GetChildren") => vec![Value::List("(so)".into(), children)],
        (ACCESSIBLE, "GetChildAtIndex") => {
            vec![children.get(to as usize).cloned().unwrap_or_else(|| Value::Struct(vec!["".into(), Value::Path(NOTHING.into())]))]
        }
        (ACCESSIBLE, "GetState") => {
            const ENABLED: u32 = 1 << 8;
            const SENSITIVE: u32 = 1 << 24;
            const SHOWING: u32 = 1 << 25;
            const VISIBLE: u32 = 1 << 30;
            vec![Value::List("u".into(), vec![(ENABLED | SENSITIVE | SHOWING | VISIBLE).into(), 0u32.into()])]
        }
        (ACCESSIBLE, "GetRole") => vec![role.into()],
        (ACCESSIBLE, "GetRoleName" | "GetLocalizedRoleName") => vec![role_name.into()],
        (ACCESSIBLE, "GetIndexInParent") => vec![Value::I32(0)],
        (ACCESSIBLE, "GetApplication") => vec![thing(ROOT)],
        (ACCESSIBLE, "GetAttributes") => vec![Value::List("{ss}".into(), vec![])],
        (ACCESSIBLE, "GetRelationSet") => vec![Value::List("(ua(so))".into(), vec![])],
        (ACCESSIBLE, "GetInterfaces") => {
            let all = if node == 0 { [ACCESSIBLE, APPLICATION] } else { [ACCESSIBLE, COMPONENT] };
            vec![Value::List("s".into(), all.map(Value::from).to_vec())]
        }
        (COMPONENT, "GetExtents") if node > 0 => vec![Value::Struct([r.l, r.t, r.width(), r.height()].map(Value::I32).to_vec())],
        (COMPONENT, "GetPosition") if node > 0 => vec![Value::I32(r.l), Value::I32(r.t)],
        (COMPONENT, "GetSize") if node > 0 => vec![Value::I32(r.width()), Value::I32(r.height())],
        (COMPONENT, "GetLayer") if node > 0 => vec![(if node == 1 { 7u32 } else { 3 }).into()],
        ("org.freedesktop.DBus.Introspectable", "Introspect") => vec!["<node/>".into()],
        ("org.freedesktop.DBus.Peer", "Ping") => vec![],
        _ => return None,
    })
}

/// Joins the apps that screen readers know of, and answers them for ever.
fn tell_about_scene(window: Rect, part: Rect) {
    let Some(mut bus) = Bus::accessibility() else { return };
    let me = bus.name.clone();
    bus.call_later(
        REGISTRY,
        ROOT,
        "org.a11y.atspi.Socket",
        "Embed",
        vec![Value::Struct(vec![me.as_str().into(), Value::Path(ROOT.into())])],
    );
    bus.serve(|m| answer_about_scene(m, &me, window, part));
}

/// The rows from the first to the last one in which two pictures of the same size differ, if they do.
fn changed_rows(before: &[u32], now: &[u32], width: usize) -> Option<(usize, usize)> {
    let differs = |y: &usize| before[y * width..(y + 1) * width] != now[y * width..(y + 1) * width];
    let rows = now.len() / width.max(1);
    let top = (0..rows).find(differs)?;
    let bottom = (0..rows).rev().find(differs)?;
    Some((top, bottom + 1))
}

/// A window of the window manager without a frame, above all others, that never gets the keys.
fn create_scene_window(x: &X, at: Rect) -> Option<u32> {
    let c = &x.conn;
    let window = c.generate_id().ok()?;
    let aux = CreateWindowAux::new().event_mask(EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE);
    let (w, h) = (at.width() as u32, at.height() as u32);
    c.create_window(x.depth, window, x.root, at.l as i16, at.t as i16, w as u16, h as u16, 0, WindowClass::INPUT_OUTPUT, x.visual, &aux)
        .ok()?;
    // As new as anything the user did: a window manager that prevents stealing the focus puts a window that is older than the one in
    // front behind that, and ignores its wish to come to the front.
    let _ = c.change_property8(PropMode::APPEND, window, AtomEnum::WM_NAME, AtomEnum::STRING, &[]);
    c.flush().ok()?;
    let now = loop {
        match c.wait_for_event().ok()? {
            Event::PropertyNotify(e) if e.window == window => break e.time,
            _ => {}
        }
    };
    let _ = c.change_property32(PropMode::REPLACE, window, x.atom("_NET_WM_USER_TIME"), AtomEnum::CARDINAL, &[now]);
    let utf8 = x.atom("UTF8_STRING");
    let _ = c.change_property8(PropMode::REPLACE, window, x.atom("_NET_WM_NAME"), utf8, SCENE_TITLE.as_bytes());
    let _ = c.change_property8(PropMode::REPLACE, window, AtomEnum::WM_NAME, AtomEnum::STRING, SCENE_TITLE.as_bytes());
    let _ = c.change_property8(PropMode::REPLACE, window, AtomEnum::WM_CLASS, AtomEnum::STRING, b"e2e\0SnapLite-e2e\0");
    let _ = c.change_property32(PropMode::REPLACE, window, x.atom("_NET_WM_PID"), AtomEnum::CARDINAL, &[std::process::id()]);
    // No decorations, as Motif says.
    let _ = c.change_property32(PropMode::REPLACE, window, x.atom("_MOTIF_WM_HINTS"), x.atom("_MOTIF_WM_HINTS"), &[2, 0, 0, 0, 0]);
    let states = [x.atom("_NET_WM_STATE_ABOVE"), x.atom("_NET_WM_STATE_SKIP_TASKBAR"), x.atom("_NET_WM_STATE_SKIP_PAGER")];
    let _ = c.change_property32(PropMode::REPLACE, window, x.atom("_NET_WM_STATE"), AtomEnum::ATOM, &states);
    let normal = x.atom("_NET_WM_WINDOW_TYPE_NORMAL");
    let _ = c.change_property32(PropMode::REPLACE, window, x.atom("_NET_WM_WINDOW_TYPE"), AtomEnum::ATOM, &[normal]);
    // It takes no input and starts as it is: the flags for those two.
    let _ = c.change_property32(PropMode::REPLACE, window, AtomEnum::WM_HINTS, AtomEnum::WM_HINTS, &[1 | 2, 0, 1, 0, 0, 0, 0, 0, 0]);
    // Where the user wants it, as large as it is, and no other size.
    let (x0, y0) = (at.l as u32, at.t as u32);
    let size = [1 | 2 | 16 | 32, x0, y0, w, h, w, h, w, h, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let _ = c.change_property32(PropMode::REPLACE, window, AtomEnum::WM_NORMAL_HINTS, AtomEnum::WM_SIZE_HINTS, &size);
    c.map_window(window).ok()?;
    c.flush().ok()?;
    Some(window)
}

pub fn show_scene(area: Rect, part: Rect, paint: fn(&mut Bitmap, u32)) {
    let x = x();
    if !has_usual_pixels() {
        exit(2);
    }
    let at = x.theirs(area);
    let Some(window) = create_scene_window(x, at) else { exit(2) };
    thread::spawn(move || tell_about_scene(at, part));
    let c = &x.conn;
    let Ok(gc) = c.generate_id() else { exit(2) };
    let _ = c.create_gc(gc, window, &CreateGCAux::new().graphics_exposures(0));

    let (width, height) = (area.width(), area.height());
    let row = width as usize;
    let mut picture = Bitmap::new(width, height);
    paint(&mut picture, 0);
    let mut shown = vec![u32::MAX; picture.len()];
    let rows_at_once = ((c.maximum_request_bytes() - 64) / (row * 4)).max(1);
    let (mut moves, mut is_raised) = (0, false);
    let start = Instant::now();
    for frame in 1u32.. {
        loop {
            match c.poll_for_event() {
                Ok(Some(Event::Expose(_))) => shown.fill(u32::MAX),
                Ok(Some(Event::DestroyNotify(_))) | Err(_) => exit(0),
                // In front of the windows that are above others too, as the newest of them.
                Ok(Some(Event::MapNotify(_))) if !is_raised => {
                    let _ = c.configure_window(window, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
                    is_raised = true;
                }
                // The window manager may have put it elsewhere.
                Ok(Some(Event::ConfigureNotify(_) | Event::MapNotify(_))) if moves < 5 => {
                    let is = c.translate_coordinates(window, x.root, 0, 0).ok().and_then(|r| r.reply().ok());
                    if is.is_some_and(|p| (p.dst_x as i32, p.dst_y as i32) != (at.l, at.t)) {
                        let _ = c.configure_window(window, &ConfigureWindowAux::new().x(at.l).y(at.t));
                        moves += 1;
                    }
                }
                Ok(Some(_)) => {}
                Ok(None) => break,
            }
        }
        if let Some((top, bottom)) = changed_rows(&shown, &picture, row) {
            shown[top * row..bottom * row].copy_from_slice(&picture[top * row..bottom * row]);
            for first in (top..bottom).step_by(rows_at_once) {
                let count = rows_at_once.min(bottom - first);
                let pixels = &picture[first * row..(first + count) * row];
                // SAFETY: four bytes for each pixel, in the order of the server, which is that of this computer.
                let bytes = unsafe { std::slice::from_raw_parts(pixels.as_ptr().cast::<u8>(), pixels.len() * 4) };
                let _ = c.put_image(ImageFormat::Z_PIXMAP, window, gc, width as u16, count as u16, 0, first as i16, 0, x.depth, bytes);
            }
            if c.flush().is_err() {
                exit(0);
            }
        }
        paint(&mut picture, frame);
        let next = start + Duration::from_secs_f64(frame as f64 / 60.0);
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    exit(0)
}
