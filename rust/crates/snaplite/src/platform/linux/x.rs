//! The connection to the screen by X11, which every desktop on Linux has: those that run on Wayland by XWayland. SnapLite speaks its
//! protocol itself, so it needs no library for it.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::thread::LocalKey;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Cursor;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::cursor;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _, CreateGCAux,
    CreateWindowAux, EventMask, GrabMode, GrabStatus, ImageOrder, MapState, PropMode, Rectangle, StackMode, VisualClass, Window,
    WindowClass,
};
use x11rb::resource_manager::{self, Database};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::event_loop::Timer;

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        CARDINAL,
        CLIPBOARD,
        INCR,
        MULTIPLE,
        TARGETS,
        TIMESTAMP,
        UTF8_STRING,
        WM_DELETE_WINDOW,
        WM_PROTOCOLS,
        WM_CLASS,
        _GTK_FRAME_EXTENTS,
        _MOTIF_WM_HINTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_CURRENT_DESKTOP,
        _NET_FRAME_EXTENTS,
        _NET_WM_DESKTOP,
        _NET_WM_FULLSCREEN_MONITORS,
        _NET_WM_ICON,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_ABOVE,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_STRUT_PARTIAL,
        _NET_WM_USER_TIME,
        _NET_WM_WINDOW_OPACITY,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DIALOG,
        _NET_WM_WINDOW_TYPE_DOCK,
        _NET_WM_WINDOW_TYPE_NORMAL,
        _NET_WM_WINDOW_TYPE_NOTIFICATION,
        _NET_WM_WINDOW_TYPE_UTILITY,
        _NET_WORKAREA,
        SNAPLITE_PASTE: b"SNAPLITE_PASTE",
        IMAGE_PNG: b"image/png",
        TEXT_PLAIN: b"text/plain;charset=utf-8",
    }
}

pub struct X {
    pub conn: RustConnection,
    pub root: Window,
    pub depth: u8,
    pub atoms: Atoms,
    /// Whether pictures can go through memory that the screen shares.
    pub shares_memory: bool,
    /// How large everything is to be, as the user set it: 1.5 for 150 %.
    pub scale: f32,
    screen: usize,
    resources: Database,
    cursors: OnceCell<Option<cursor::Handle>>,
    loaded: RefCell<HashMap<&'static str, u32>>,
    /// By their depth.
    gcs: RefCell<HashMap<u8, u32>>,
    /// A visual and its colours for windows with transparency, where something puts them together.
    transparent: OnceCell<Option<(u32, u32)>>,
    /// When the user did something last, on the clock of the screen.
    pub time: Cell<u32>,
}

/// The name of a pointer that shows nothing.
const NO_CURSOR: &str = "";

thread_local!(static CONNECTION: OnceCell<&'static X> = const { OnceCell::new() });

/// Every thread that needs one has its own. It is there after [`connect`], until the program ends.
pub fn x() -> &'static X {
    CONNECTION.with(|c| *c.get().expect("not connected to a screen"))
}

/// The reason when that is not possible.
pub fn connect() -> Result<&'static X, String> {
    if let Some(open) = CONNECTION.with(|c| c.get().copied()) {
        return Ok(open);
    }
    let new: &'static X = Box::leak(Box::new(X::open()?));
    Ok(CONNECTION.with(|c| *c.get_or_init(|| new)))
}

impl X {
    fn open() -> Result<Self, String> {
        let (conn, screen) = RustConnection::connect(None).map_err(|e| e.to_string())?;
        let failed = |e: x11rb::errors::ReplyError| e.to_string();
        let setup = conn.setup();
        let about = &setup.roots[screen];
        let (root, depth) = (about.root, about.root_depth);
        let visual = about.allowed_depths.iter().flat_map(|d| &d.visuals).find(|v| v.visual_id == about.root_visual);
        // As all screens have been for many years.
        if depth < 24 || setup.image_byte_order != ImageOrder::LSB_FIRST || visual.is_none_or(|v| v.red_mask != 0x00FF_0000) {
            return Err(format!("the screen has {depth} bits per pixel in an order that SnapLite does not know"));
        }
        let atoms = Atoms::new(&conn).map_err(|e| e.to_string())?.reply().map_err(failed)?;
        let resources = resource_manager::new_from_default(&conn).map_err(failed)?;
        let dpi = resources.get_value::<f32>("Xft.dpi", "").ok().flatten().unwrap_or(96.0);
        // Files that are passed on work only on the same computer, from version 1.2 on.
        let shares_memory = conn
            .shm_query_version()
            .ok()
            .and_then(|v| v.reply().ok())
            .is_some_and(|v| (v.major_version, v.minor_version) >= (1, 2) && can_share(&conn));
        let _ = conn.xfixes_query_version(5, 0).map(|v| v.reply());
        let _ = conn.randr_query_version(1, 5).map(|v| v.reply());
        Ok(Self {
            conn,
            root,
            depth,
            atoms,
            shares_memory,
            scale: (dpi / 96.0).clamp(1.0, 5.0),
            screen,
            resources,
            cursors: OnceCell::new(),
            loaded: RefCell::default(),
            gcs: RefCell::default(),
            transparent: OnceCell::new(),
            time: Cell::new(x11rb::CURRENT_TIME),
        })
    }

    pub fn flush(&self) {
        let _ = self.conn.flush();
    }

    /// Waits until the screen has done everything that it was told.
    pub fn sync(&self) {
        let _ = self.conn.sync();
    }

    /// For copying pictures to a window with so many bits per pixel.
    pub fn gc(&self, window: Window, depth: u8) -> u32 {
        *self.gcs.borrow_mut().entry(depth).or_insert_with(|| {
            let Ok(id) = self.conn.generate_id() else { return 0 };
            let _ = self.conn.create_gc(id, window, &CreateGCAux::new().graphics_exposures(0));
            id
        })
    }

    /// Whether windows can be see-through in places.
    pub fn has_transparency(&self) -> bool {
        self.transparent().is_some()
    }

    fn transparent(&self) -> Option<(u32, u32)> {
        *self.transparent.get_or_init(|| {
            let manager = self.conn.intern_atom(false, format!("_NET_WM_CM_S{}", self.screen).as_bytes()).ok()?.reply().ok()?.atom;
            if self.conn.get_selection_owner(manager).ok()?.reply().ok()?.owner == x11rb::NONE && !super::screen::is_wayland() {
                return None;
            }
            let depth = self.conn.setup().roots[self.screen].allowed_depths.iter().find(|d| d.depth == 32)?;
            let visual = depth.visuals.iter().find(|v| v.class == VisualClass::TRUE_COLOR && v.red_mask == 0x00FF_0000)?.visual_id;
            let colors = self.conn.generate_id().ok()?;
            self.conn.create_colormap(ColormapAlloc::NONE, colors, self.root, visual).ok()?.check().ok()?;
            Some((visual, colors))
        })
    }

    /// The size of the whole screen, with all monitors.
    pub fn size(&self) -> Rect {
        let size = self.conn.get_geometry(self.root).ok().and_then(|g| g.reply().ok());
        size.map_or(Rect::default(), |g| Rect::from_size(0, 0, g.width as i32, g.height as i32))
    }

    pub fn cursor(&self, name: &'static str) -> u32 {
        if let Some(&id) = self.loaded.borrow().get(name) {
            return id;
        }
        if name == NO_CURSOR {
            let id = self.empty_cursor().unwrap_or(x11rb::NONE);
            self.loaded.borrow_mut().insert(name, id);
            return id;
        }
        let handle = self.cursors.get_or_init(|| cursor::Handle::new(&self.conn, self.screen, &self.resources).ok()?.reply().ok());
        let id = handle.as_ref().and_then(|h| h.load_cursor(&self.conn, name).ok()).unwrap_or(x11rb::NONE);
        self.loaded.borrow_mut().insert(name, id);
        id
    }

    /// One pixel that the mask leaves out.
    fn empty_cursor(&self) -> Option<u32> {
        let (pixel, gc, id) = (self.conn.generate_id().ok()?, self.conn.generate_id().ok()?, self.conn.generate_id().ok()?);
        self.conn.create_pixmap(1, pixel, self.root, 1, 1).ok()?;
        // A new pixmap may have anything in it.
        self.conn.create_gc(gc, pixel, &CreateGCAux::new().foreground(0)).ok()?;
        self.conn.poly_fill_rectangle(pixel, gc, &[Rectangle { x: 0, y: 0, width: 1, height: 1 }]).ok()?;
        self.conn.create_cursor(id, pixel, pixel, 0, 0, 0, 0, 0, 0, 0, 0).ok()?;
        self.conn.free_gc(gc).ok()?;
        self.conn.free_pixmap(pixel).ok()?;
        Some(id)
    }

    // ---- what windows say about themselves

    pub fn numbers(&self, window: Window, property: u32) -> Vec<u32> {
        let reply = self.conn.get_property(false, window, property, AtomEnum::ANY, 0, 4096).ok().and_then(|p| p.reply().ok());
        reply.and_then(|r| Some(r.value32()?.collect())).unwrap_or_default()
    }

    pub fn set_numbers(&self, window: Window, property: u32, kind: impl Into<u32>, values: &[u32]) {
        let _ = self.conn.change_property32(PropMode::REPLACE, window, property, kind.into(), values);
    }

    pub fn set_text(&self, window: Window, property: u32, text: &str) {
        let _ = self.conn.change_property8(PropMode::REPLACE, window, property, self.atoms.UTF8_STRING, text.as_bytes());
    }

    /// Asks the window manager for something.
    pub fn ask(&self, window: Window, what: u32, data: [u32; 5]) {
        let event = ClientMessageEvent::new(32, window, what, data);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let _ = self.conn.send_event(false, self.root, to, event);
        self.flush();
    }
}

/// Whether the screen can open a file of this computer: not when the connection goes over the network.
fn can_share(conn: &RustConnection) -> bool {
    let stream = std::os::fd::AsRawFd::as_raw_fd(conn.stream());
    // SAFETY: an address of nothing.
    let mut address: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let mut length = size_of::<libc::sockaddr_storage>() as libc::socklen_t;
    // SAFETY: there is room for every kind of address.
    let known = unsafe { libc::getsockname(stream, (&raw mut address).cast(), &mut length) } == 0;
    known && address.ss_family as i32 == libc::AF_UNIX && conn.extension_information("MIT-SHM").is_ok_and(|e| e.is_some())
}

/// Where the mouse is on the screen.
pub fn mouse() -> Point {
    let x = x();
    let reply = x.conn.query_pointer(x.root).ok().and_then(|p| p.reply().ok());
    reply.map_or(Point::default(), |p| Point::new(p.root_x as i32, p.root_y as i32))
}

/// What kind of window it is, for the window manager.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// With a title bar.
    Dialog,
    /// Without a frame, in front of the others.
    Floating,
    /// Over everything, managed by nobody.
    Free,
    /// The same, and see-through where its picture is: only where [`X::has_transparency`] says so.
    Transparent,
}

/// A window that is not shown yet.
pub fn create_window(kind: Kind, title: &str, area: Rect) -> Result<Window, String> {
    let x = x();
    let window = x.conn.generate_id().map_err(|e| e.to_string())?;
    let events = EventMask::KEY_PRESS
        | EventMask::KEY_RELEASE
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION
        | EventMask::ENTER_WINDOW
        | EventMask::LEAVE_WINDOW
        | EventMask::EXPOSURE
        | EventMask::STRUCTURE_NOTIFY
        | EventMask::FOCUS_CHANGE
        | EventMask::PROPERTY_CHANGE;
    // Nothing behind it, so that it does not flash before it is painted.
    let about = CreateWindowAux::new()
        .event_mask(events)
        .background_pixmap(x11rb::NONE)
        .override_redirect(matches!(kind, Kind::Free | Kind::Transparent) as u32);
    let (depth, visual, about) = match x.transparent().filter(|_| kind == Kind::Transparent) {
        Some((visual, colors)) => (32, visual, about.colormap(colors).border_pixel(0)),
        None => (x.depth, x11rb::COPY_FROM_PARENT, about),
    };
    let (w, h) = (area.width().max(1) as u16, area.height().max(1) as u16);
    x.conn
        .create_window(depth, window, x.root, area.l as i16, area.t as i16, w, h, 0, WindowClass::INPUT_OUTPUT, visual, &about)
        .map_err(|e| e.to_string())?
        .check()
        .map_err(|e| e.to_string())?;

    let a = &x.atoms;
    let _ = x.conn.change_property8(PropMode::REPLACE, window, AtomEnum::WM_NAME, AtomEnum::STRING, title.as_bytes());
    x.set_text(window, a._NET_WM_NAME, title);
    let _ = x.conn.change_property8(PropMode::REPLACE, window, AtomEnum::WM_CLASS, AtomEnum::STRING, b"snaplite\0SnapLite\0");
    x.set_numbers(window, a.WM_PROTOCOLS, AtomEnum::ATOM, &[a.WM_DELETE_WINDOW]);
    x.set_numbers(window, a._NET_WM_PID, AtomEnum::CARDINAL, &[std::process::id()]);
    let named = match kind {
        Kind::Dialog => a._NET_WM_WINDOW_TYPE_NORMAL,
        Kind::Floating => a._NET_WM_WINDOW_TYPE_UTILITY,
        Kind::Free | Kind::Transparent => a._NET_WM_WINDOW_TYPE_NOTIFICATION,
    };
    x.set_numbers(window, a._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[named]);
    if kind == Kind::Floating {
        remove_frame(window);
        x.set_numbers(
            window,
            a._NET_WM_STATE,
            AtomEnum::ATOM,
            &[a._NET_WM_STATE_ABOVE, a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER],
        );
    }
    if matches!(kind, Kind::Dialog | Kind::Floating) {
        fix_size(window, area);
        let (size, pixels) = super::app_icon(48);
        let icon: Vec<u32> = [size as u32; 2].into_iter().chain(pixels).collect();
        x.set_numbers(window, a._NET_WM_ICON, AtomEnum::CARDINAL, &icon);
    }
    Ok(window)
}

/// Asks for no title bar and no border.
pub fn remove_frame(window: Window) {
    let x = x();
    x.set_numbers(window, x.atoms._MOTIF_WM_HINTS, x.atoms._MOTIF_WM_HINTS, &[2, 0, 0, 0, 0]);
}

/// Where a window is and how large it stays: the user cannot change that.
pub fn fix_size(window: Window, area: Rect) {
    use x11rb::properties::{WmSizeHints, WmSizeHintsSpecification};
    let size = (area.width(), area.height());
    let hints = WmSizeHints {
        position: Some((WmSizeHintsSpecification::UserSpecified, area.l, area.t)),
        size: Some((WmSizeHintsSpecification::UserSpecified, size.0, size.1)),
        min_size: Some(size),
        max_size: Some(size),
        ..WmSizeHints::default()
    };
    let _ = hints.set_normal_hints(&x().conn, window);
}

pub fn place(window: Window, area: Rect) {
    let to = ConfigureWindowAux::new().x(area.l).y(area.t).width(area.width().max(1) as u32).height(area.height().max(1) as u32);
    let _ = x().conn.configure_window(window, &to);
}

pub fn show(window: Window) {
    let x = x();
    // What the user did last, which a window manager that prevents stealing the focus compares with the window in front.
    x.set_numbers(window, x.atoms._NET_WM_USER_TIME, AtomEnum::CARDINAL, &[user_time(window)]);
    let _ = x.conn.map_window(window);
    let _ = x.conn.configure_window(window, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
    x.flush();
    TO_RAISE.with_borrow_mut(|all| {
        if !all.contains(&window) {
            all.push(window);
        }
    });
}

pub fn hide(window: Window) {
    let x = x();
    let _ = x.conn.unmap_window(window);
    x.flush();
    super::keys::forget_held();
}

/// It gets no more events, and is gone.
pub fn destroy(window: Window) {
    super::event_loop::forget(window);
    TO_ACTIVATE.with_borrow_mut(|all| all.retain(|&w| w != window));
    TO_RAISE.with_borrow_mut(|all| all.retain(|&w| w != window));
    let x = x();
    let _ = x.conn.destroy_window(window);
    x.flush();
    super::keys::forget_held();
}

/// The user clicked something of the desktop for SnapLite, such as its icon or its menu, which tells no time on the clock of the screen.
/// A window manager that prevents stealing the focus would keep a window of SnapLite behind for an older time.
pub fn clicked_elsewhere() {
    x().time.set(x11rb::CURRENT_TIME);
}

/// When the user did something last, or now if the desktop did not say.
fn user_time(window: Window) -> u32 {
    match x().time.get() {
        x11rb::CURRENT_TIME => super::event_loop::time_there(window),
        time => time,
    }
}

/// Brings a window to the front and gives it the keyboard, as if the user had clicked it. A window that the window manager does not
/// show yet gets that once it does: GNOME forgets a request before, and gives no keyboard to a new window that a window above all
/// others would cover.
pub fn activate(window: Window) {
    let x = x();
    let attributes = x.conn.get_window_attributes(window).ok().and_then(|c| c.reply().ok());
    if attributes.is_some_and(|a| a.map_state != MapState::VIEWABLE) {
        TO_ACTIVATE.with_borrow_mut(|all| all.push(window));
        return;
    }
    x.ask(window, x.atoms._NET_ACTIVE_WINDOW, [2, user_time(window), 0, 0, 0]);
}

/// Brings forward the next new window that another program shows for SnapLite, such as the dialog for files of the desktop or the
/// folder of a video, as [`activate`] does with those of SnapLite. For a few seconds, or until [`stop_looking`].
pub fn bring_forward_next(is_it: impl Fn(Window) -> bool + 'static) {
    let x = x();
    look(Rc::new(x.numbers(x.root, x.atoms._NET_CLIENT_LIST_STACKING)), Rc::new(is_it), 50);
}

fn look(before: Rc<Vec<Window>>, is_it: Rc<dyn Fn(Window) -> bool>, tries: u32) {
    let x = x();
    let is_shown = |w: Window| {
        let attributes = x.conn.get_window_attributes(w).ok().and_then(|c| c.reply().ok());
        attributes.is_some_and(|a| a.map_state == MapState::VIEWABLE)
    };
    let all = x.numbers(x.root, x.atoms._NET_CLIENT_LIST_STACKING);
    match all.into_iter().filter(|w| !before.contains(w)).find(|&w| is_it(w)) {
        Some(window) if is_shown(window) => x.ask(window, x.atoms._NET_ACTIVE_WINDOW, [2, x.time.get(), 0, 0, 0]),
        _ if tries > 0 => LOOKING.with(|t| t.start(100, move || look(before, is_it, tries - 1))),
        _ => {}
    }
}

/// The number of the process that made a window, where it tells.
pub fn process_of(window: Window) -> Option<u32> {
    let x = x();
    x.numbers(window, x.atoms._NET_WM_PID).first().copied()
}

/// The title of a window of any program.
pub fn title_of(window: Window) -> String {
    let x = x();
    let title = x.conn.get_property(false, window, x.atoms._NET_WM_NAME, AtomEnum::ANY, 0, 1024).ok().and_then(|c| c.reply().ok());
    title.map(|t| String::from_utf8_lossy(&t.value).into_owned()).unwrap_or_default()
}

pub fn stop_looking() {
    LOOKING.with(Timer::stop);
}

thread_local! {
    static LOOKING: Timer = const { Timer::new() };
    static TO_ACTIVATE: RefCell<Vec<Window>> = const { RefCell::new(Vec::new()) };
    /// Shown, but not there yet.
    static TO_RAISE: RefCell<Vec<Window>> = const { RefCell::new(Vec::new()) };
}

fn take_from(list: &'static LocalKey<RefCell<Vec<Window>>>, window: Window) -> bool {
    list.with_borrow_mut(|all| all.iter().position(|&w| w == window).map(|i| all.swap_remove(i)).is_some())
}

/// The window manager shows a window now.
pub fn mapped(window: Window) {
    // GNOME puts a new window that does not get the keyboard just below the one that has it, even below one that stays in front, as a
    // pin should; asked once it is there, it brings it to the front for what the user did last.
    if take_from(&TO_RAISE, window) {
        let x = x();
        let _ = x.conn.configure_window(window, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
        x.flush();
    }
    if take_from(&TO_ACTIVATE, window) {
        activate(window);
    }
}

/// Has a window get everything that mouse and keyboard do, wherever they do it. Returns whether it does: only one program can.
pub fn grab(window: Window) -> bool {
    let x = x();
    let events = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION;
    let (now, all) = (x11rb::CURRENT_TIME, GrabMode::ASYNC);
    let pointer = x.conn.grab_pointer(false, window, events, all, all, x11rb::NONE, x11rb::NONE, now).ok();
    grab_keyboard(window) & pointer.and_then(|p| p.reply().ok()).is_some_and(|p| p.status == GrabStatus::SUCCESS)
}

/// The same for the keyboard alone: then no key does anything else, not even the shortcuts of the desktop.
pub fn grab_keyboard(window: Window) -> bool {
    let grabbed = x().conn.grab_keyboard(false, window, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC).ok();
    grabbed.and_then(|k| k.reply().ok()).is_some_and(|k| k.status == GrabStatus::SUCCESS)
}

pub fn let_go() {
    let x = x();
    let _ = x.conn.ungrab_pointer(x11rb::CURRENT_TIME);
    let _ = x.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
    x.flush();
}

pub fn set_cursor(window: Window, cursor: Cursor) {
    let name = match cursor {
        Cursor::None => NO_CURSOR,
        Cursor::Arrow => "left_ptr",
        Cursor::Cross => "crosshair",
        Cursor::Hand => "hand2",
        Cursor::Move => "fleur",
        Cursor::SizeNS => "sb_v_double_arrow",
        Cursor::SizeWE => "sb_h_double_arrow",
        Cursor::SizeNWSE => "bottom_right_corner",
        Cursor::SizeNESW => "bottom_left_corner",
        Cursor::Text => "xterm",
    };
    let x = x();
    let _ = x.conn.change_window_attributes(window, &ChangeWindowAttributesAux::new().cursor(x.cursor(name)));
}
