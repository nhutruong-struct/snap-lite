//! The screen: its monitors, the windows on it, and pictures of it.

use std::cell::Cell;

use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::overlay::{AppWindow, Monitor, monitor_at as monitor_of};
use snaplite_core::pixels::{Bitmap, Premultiplied};
use snaplite_core::recording::recorder_bar;
use snaplite_core::strings;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, MapState};

use super::picture::Picture;
use super::{kwin, portal, x};

/// Whether the desktop runs on Wayland. Programs do not see the screen there, and have to ask the desktop for a picture of it.
pub fn is_wayland() -> bool {
    let is_set = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    is_set("WAYLAND_DISPLAY") || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
}

/// The whole screen with all monitors.
pub fn all() -> Rect {
    x().size()
}

/// In the coordinates of a picture of this area, which may be larger than the area.
pub fn monitors_in(area: Rect, picture: &Bitmap) -> Vec<Monitor> {
    let across = picture.width() as f32 / area.width().max(1) as f32;
    let moved = |r: Rect| in_picture(r, area, picture);
    all_monitors().into_iter().map(|m| Monitor { bounds: moved(m.bounds), work: moved(m.work), scale: m.scale * across }).collect()
}

/// A part of the screen in a picture of an area.
fn in_picture(part: Rect, area: Rect, picture: &Bitmap) -> Rect {
    let (across, down) = (picture.width() as f32 / area.width().max(1) as f32, picture.height() as f32 / area.height().max(1) as f32);
    let x = |x: i32| ((x - area.l) as f32 * across).round() as i32;
    let y = |y: i32| ((y - area.t) as f32 * down).round() as i32;
    Rect::new(x(part.l), y(part.t), x(part.r), y(part.b))
}

/// The numbers of the monitors at the top, the bottom, the left and the right edge, if there are several.
pub fn outer_monitors() -> Option<[u32; 4]> {
    let all = bounds();
    let first = |key: fn(&Rect) -> i32| (0..all.len()).min_by_key(|&i| key(&all[i])).unwrap_or(0) as u32;
    (all.len() > 1).then(|| [first(|r| r.t), first(|r| -r.b), first(|r| r.l), first(|r| -r.r)])
}

pub fn monitor_at(area: Rect) -> Monitor {
    monitor_of(&all_monitors(), area)
}

pub fn all_monitors() -> Vec<Monitor> {
    let (found, scale) = (bounds(), x().scale);
    let works = Works::read(found.len());
    found.into_iter().map(|bounds| Monitor { bounds, work: works.on(bounds), scale }).collect()
}

/// Where the monitors are. Events about a change also come when nothing of this is different, even long after the last change.
pub fn bounds() -> Vec<Rect> {
    let x = x();
    let reply = x.conn.randr_get_monitors(x.root, true).ok().and_then(|m| m.reply().ok());
    let bounds = |m: &x11rb::protocol::randr::MonitorInfo| Rect::from_size(m.x as i32, m.y as i32, m.width as i32, m.height as i32);
    let found: Vec<Rect> = reply.iter().flat_map(|r| &r.monitors).map(bounds).filter(|b| !b.is_empty()).collect();
    if found.is_empty() { vec![all()] } else { found }
}

/// What panels leave of the screen. Desktops say it in different ways.
enum Works {
    /// One for every monitor.
    Each(Vec<Rect>),
    /// The panels themselves.
    Panels(Vec<Rect>),
}

impl Works {
    fn read(monitors: usize) -> Self {
        let x = x();
        let a = &x.atoms;
        let desktop = x.numbers(x.root, a._NET_CURRENT_DESKTOP).first().copied().unwrap_or(0);
        let rects = |numbers: Vec<u32>| -> Vec<Rect> {
            let each = numbers.as_chunks::<4>().0.iter();
            each.map(|n| Rect::from_size(n[0] as i32, n[1] as i32, n[2] as i32, n[3] as i32)).collect()
        };
        let named = format!("_GTK_WORKAREAS_D{desktop}");
        let atom = x.conn.intern_atom(true, named.as_bytes()).ok().and_then(|a| a.reply().ok()).map_or(0, |a| a.atom);
        let each = if atom == 0 { Vec::new() } else { rects(x.numbers(x.root, atom)) };
        if !each.is_empty() {
            return Self::Each(each);
        }
        let screen = all();
        let panels: Vec<Rect> = clients().into_iter().flat_map(|w| struts(&x.numbers(w, a._NET_WM_STRUT_PARTIAL), screen)).collect();
        // With several monitors this is the largest part that no panel is on, which says nothing about one of them.
        if panels.is_empty()
            && monitors == 1
            && let Some(work) = rects(x.numbers(x.root, a._NET_WORKAREA)).get(desktop as usize)
        {
            return Self::Each(vec![*work]);
        }
        Self::Panels(panels)
    }

    fn on(&self, monitor: Rect) -> Rect {
        let part = match self {
            Self::Each(all) => all.iter().copied().find(|work| monitor.contains_rect(*work)).unwrap_or(monitor),
            Self::Panels(panels) => panels.iter().fold(monitor, |work, &panel| without(work, panel)),
        };
        if part.is_empty() { monitor } else { part }
    }
}

/// The areas that a panel keeps free, from its distance to each edge of the screen and the part of the edge that it is at.
fn struts(numbers: &[u32], screen: Rect) -> Vec<Rect> {
    let Some(n) = numbers.first_chunk::<12>().map(|n| n.map(|v| v as i32)) else { return Vec::new() };
    let all = [
        Rect::new(0, n[4], n[0], n[5] + 1),
        Rect::new(screen.r - n[1], n[6], screen.r, n[7] + 1),
        Rect::new(n[8], 0, n[9] + 1, n[2]),
        Rect::new(n[10], screen.b - n[3], n[11] + 1, screen.b),
    ];
    all.into_iter().filter(|r| !r.is_empty()).collect()
}

/// What is left of an area beside a panel at one of its edges.
fn without(area: Rect, panel: Rect) -> Rect {
    let part = area.intersect(panel);
    match () {
        _ if part.is_empty() => area,
        _ if part.width() >= part.height() && part.t == area.t => Rect { t: part.b, ..area },
        _ if part.width() >= part.height() && part.b == area.b => Rect { b: part.t, ..area },
        _ if part.l == area.l => Rect { l: part.r, ..area },
        _ if part.r == area.r => Rect { r: part.l, ..area },
        _ => area,
    }
}

/// The windows of all apps, from the lowest to the highest.
fn clients() -> Vec<u32> {
    let x = x();
    x.numbers(x.root, x.atoms._NET_CLIENT_LIST_STACKING)
}

/// A window that can be seen.
pub struct OpenWindow {
    pub window: AppWindow,
    /// All that is seen of it, also outside of the captured area, and the part that the app itself knows of: without the title bar
    /// around it, but with a shadow that it draws.
    pub shapes: [Rect; 2],
    /// Zero when nobody knows.
    pub process: u32,
    pub title: String,
}

impl OpenWindow {
    /// `None` if hardly anything of it is in the captured area. Everything is relative to that area's top left corner.
    pub fn new(handle: isize, shapes: [Rect; 2], area: Rect, process: u32, title: String) -> Option<Self> {
        let bounds = shapes[0].intersect(area);
        let is_seen = shapes[0].intersects(area) && bounds.width() >= 8 && bounds.height() >= 8;
        is_seen.then_some(Self { window: AppWindow { handle, bounds }, shapes, process, title })
    }
}

/// The windows from front to back, in the coordinates of a picture of an area. On Wayland only the window manager knows them, and only
/// that of KDE tells.
pub fn windows(area: Rect, picture: &Bitmap) -> Vec<OpenWindow> {
    if is_wayland() {
        return kwin::windows((picture.width(), picture.height())).unwrap_or_default();
    }
    let (x, all) = (x(), clients());
    let a = &x.atoms;
    let desktop = x.numbers(x.root, a._NET_CURRENT_DESKTOP).first().copied();
    // Asked for all at once, or the answers would take their time one after the other.
    let property = |w: u32, name: u32| x.conn.get_property(false, w, name, AtomEnum::ANY, 0, 1024).ok();
    let asked: Vec<_> = all
        .iter()
        .rev()
        .map(|&w| {
            let frames = [a._NET_FRAME_EXTENTS, a._GTK_FRAME_EXTENTS];
            let names = [a._NET_WM_STATE, a._NET_WM_DESKTOP, a._NET_WM_WINDOW_TYPE, a._NET_WM_PID, frames[0], frames[1]];
            let about = names.map(|name| property(w, name));
            (
                w,
                about,
                property(w, a._NET_WM_NAME),
                x.conn.get_window_attributes(w).ok(),
                x.conn.get_geometry(w).ok(),
                x.conn.translate_coordinates(w, x.root, 0, 0).ok(),
            )
        })
        .collect();
    let mut found = Vec::new();
    for (window, about, title, attributes, size, at) in asked {
        let [state, on, kind, process, frame, shadow] =
            about.map(|p| p.and_then(|p| Some(p.reply().ok()?.value32()?.collect::<Vec<u32>>())).unwrap_or_default());
        let (Some(attributes), Some(size), Some(at)) =
            (attributes.and_then(|r| r.reply().ok()), size.and_then(|r| r.reply().ok()), at.and_then(|r| r.reply().ok()))
        else {
            continue; // it closed meanwhile
        };
        let elsewhere = on.first().is_some_and(|&d| d != u32::MAX && Some(d) != desktop);
        let is_hidden = state.contains(&a._NET_WM_STATE_HIDDEN) || attributes.map_state != MapState::VIEWABLE;
        if elsewhere || is_hidden || kind.contains(&a._NET_WM_WINDOW_TYPE_DESKTOP) {
            continue;
        }
        let edges = |numbers: &[u32]| numbers.first_chunk::<4>().map_or([0; 4], |n| n.map(|v| v as i32));
        let ([left, right, top, bottom], [l, r, t, b]) = (edges(&frame), edges(&shadow));
        let inner = Rect::from_size(at.dst_x as i32, at.dst_y as i32, size.width as i32, size.height as i32);
        // With the title bar around it, without the shadow that some apps draw themselves.
        let seen = Rect::new(inner.l - left + l, inner.t - top + t, inner.r + right - r, inner.b + bottom - b);
        let shapes = [seen, inner].map(|r| r.offset(-area.l, -area.t));
        let title = title.and_then(|t| Some(String::from_utf8_lossy(&t.reply().ok()?.value).into_owned())).unwrap_or_default();
        let process = process.first().copied().unwrap_or(0);
        found.extend(OpenWindow::new(window as isize, shapes, area.offset(-area.l, -area.t), process, title));
    }
    found
}

/// A picture of an area of the screen. On Wayland it shows all of it and may be larger than that area, by as much as the user has
/// enlarged everything.
pub fn capture(area: Rect, with_pointer: bool) -> Result<Bitmap, String> {
    if is_wayland() {
        let by_kwin = kwin::screenshot(with_pointer);
        KWIN_SHOWS.set(by_kwin.is_ok());
        return by_kwin.or_else(|_| portal::screenshot());
    }
    let mut picture = Picture::new(area.width(), area.height());
    if !picture.take(x().root, Point::new(area.l, area.t)) {
        return Err(strings::screen_unreadable().to_owned());
    }
    // Kept in memory of its own: the overlay holds it for a while, and the shared one would count for both.
    let mut image = Bitmap::new(area.width(), area.height());
    image.copy_from_slice(&picture.bitmap);
    if with_pointer && let Some(pointer) = Pointer::read() {
        pointer.draw(&mut image, area);
    }
    Ok(image)
}

thread_local!(static KWIN_SHOWS: Cell<bool> = const { Cell::new(false) });

/// Whether pictures of the screen can show the mouse pointer. On Wayland only KWin draws it in; the portal, which GNOME has, does not.
pub fn shows_pointer() -> bool {
    !is_wayland() || super::bus::is_there("org.kde.KWin")
}

/// Whether the screen can be looked at several times a second. On Wayland that is so where KWin hands out pictures, as far as the last
/// one tells; other desktops flash or ask the user every time.
pub fn can_watch() -> bool {
    !is_wayland() || KWIN_SHOWS.get()
}

/// A picture of an area of the screen and nothing else, without the mouse pointer.
pub fn look_at(area: Rect) -> Result<Bitmap, String> {
    if !is_wayland() {
        return capture(area, false);
    }
    let whole = kwin::screenshot(false)?;
    let part = in_picture(area, all(), &whole).intersect(whole.bounds());
    let mut seen = Bitmap::new(part.width(), part.height());
    for y in 0..part.height() {
        seen.surface().row(0, y, part.width()).copy_from_slice(whole.row(part.l, part.t + y, part.width()));
    }
    Ok(seen)
}

/// Where a bar goes that must not be in pictures of an area: at the area, else on another monitor. In the area only when there is none.
pub fn beside(panel: Rect, area: Rect, monitor: &Monitor) -> Rect {
    let at = recorder_bar::place(panel, area, monitor.work, monitor.scale);
    let at = Rect::from_size(at.x, at.y, panel.width(), panel.height());
    if !at.intersects(area) {
        return at;
    }
    let Some(other) = all_monitors().into_iter().find(|m| !m.bounds.intersects(area)) else { return at };
    let work = other.work;
    let x = work.l + (work.width() - panel.width()) / 2;
    Rect::from_size(x, work.b - panel.height() - scaled(24.0, other.scale), panel.width(), panel.height())
}

/// What the mouse pointer looks like, and where it is on the screen.
pub struct Pointer {
    pub at: Point,
    pub hot: Point,
    pub width: i32,
    pub height: i32,
    /// With premultiplied alpha.
    pub pixels: Vec<u32>,
}

impl Pointer {
    pub fn read() -> Option<Self> {
        let c = x().conn.xfixes_get_cursor_image().ok()?.reply().ok()?;
        Some(Self {
            at: Point::new(c.x as i32, c.y as i32),
            hot: Point::new(c.xhot as i32, c.yhot as i32),
            width: c.width as i32,
            height: c.height as i32,
            pixels: c.cursor_image,
        })
    }

    /// Into a picture of an area of the screen.
    pub fn draw(&self, image: &mut Bitmap, area: Rect) {
        let at = Rect::from_size(self.at.x - self.hot.x - area.l, self.at.y - self.hot.y - area.t, self.width, self.height);
        lay_over(image, &self.pixels, at);
    }
}

/// Lays something with premultiplied alpha over a picture. What is outside of it is left out.
pub fn lay_over(image: &mut Bitmap, pixels: &[u32], at: Rect) {
    let seen = at.intersect(image.bounds());
    for y in seen.t..seen.b {
        let from = ((y - at.t) * at.width() + seen.l - at.l) as usize;
        for (to, &pixel) in image.surface().row(seen.l, y, seen.width()).iter_mut().zip(&pixels[from..]) {
            *to = Premultiplied(pixel).over(*to);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_are_left_out_of_the_monitor_they_are_on() {
        let screen = Rect::new(0, 0, 3000, 1000);
        let (left, right) = (Rect::new(0, 0, 1000, 800), Rect::new(1000, 0, 3000, 1000));
        // 30 at the top of the first monitor, 40 at the bottom of the second.
        let mut panels = struts(&[0, 0, 30, 0, 0, 0, 0, 0, 0, 999, 0, 0], screen);
        panels.extend(struts(&[0, 0, 0, 40, 0, 0, 0, 0, 0, 0, 1000, 2999], screen));
        let works = Works::Panels(panels);
        assert_eq!(works.on(left), Rect::new(0, 30, 1000, 800));
        assert_eq!(works.on(right), Rect::new(1000, 0, 3000, 960));
        // At the side.
        assert_eq!(without(left, Rect::new(0, 0, 60, 800)), Rect::new(60, 0, 1000, 800));
        assert_eq!(struts(&[1, 2], screen), []);
    }
}
