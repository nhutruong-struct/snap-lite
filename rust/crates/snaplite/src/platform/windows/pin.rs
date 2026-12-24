//! A picture that stays in front of all windows, to compare or copy from while working in another app. Dragged like a window, zoomed
//! with the wheel, made see-through with Ctrl and the wheel, closed with a double click or Esc.

use std::cell::RefCell;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::icons::Glyph;
use snaplite_core::pixels::Bitmap;
use snaplite_core::{bar, strings};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, HALFTONE, InvalidateRect, PAINTSTRUCT, SRCCOPY, SetStretchBltMode,
    StretchBlt, UpdateWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_0, VK_ADD, VK_C, VK_CONTROL, VK_ESCAPE, VK_OEM_MINUS, VK_OEM_PLUS, VK_S, VK_SUBTRACT,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::clipboard::Content;
use super::dib::Dib;
use super::menu::PopupMenu;
use super::state::settings;
use super::{
    appearance, crash, create_window, dialogs, from_win, is_down, main_window, point_in, register_class_with, to_win, trim_memory, warn,
};
use crate::export::Picture;

const CLASS: PCWSTR = w!("SnapLite.Pin");
const EDGE: i32 = 1;
const MIN_SIZE: i32 = 24;
const MIN_OPACITY: i32 = 20;

struct Pin {
    hwnd: HWND,
    picture: Dib,
    zoom: f32,
    /// In percent.
    opacity: i32,
    wheel: i32,
    is_active: bool,
}

thread_local!(static OPEN: RefCell<Vec<Pin>> = const { RefCell::new(Vec::new()) });

fn with<R>(hwnd: HWND, use_it: impl FnOnce(&mut Pin) -> R) -> Option<R> {
    OPEN.with(|open| open.try_borrow_mut().ok()?.iter_mut().find(|p| p.hwnd == hwnd).map(use_it))
}

pub fn copy_of(image: &Bitmap, area: Rect) -> Option<Dib> {
    let mut picture = Dib::new(area.width(), area.height())?;
    for (y, row) in (area.t..area.b).zip(picture.bitmap.chunks_exact_mut(area.width().max(1) as usize)) {
        row.copy_from_slice(image.row(area.l, y, area.width()));
    }
    Some(picture)
}

/// `at` is where the picture goes on the screen.
pub fn open(picture: Dib, at: Rect) {
    register_class_with(CLASS, window_proc, HICON::default(), CS_DROPSHADOW);
    let Ok(hwnd) = create_window(CLASS, "SnapLite", WS_EX_TOPMOST | WS_EX_TOOLWINDOW, at.inflate(EDGE)) else { return };
    OPEN.with_borrow_mut(|open| open.push(Pin { hwnd, picture, zoom: 1.0, opacity: 100, wheel: 0, is_active: false }));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = if crash::is_broken() { None } else { handle(hwnd, msg, wp, lp) };
    handled.map_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) }, LRESULT)
}

fn repaint(hwnd: HWND) {
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

fn close(hwnd: HWND) {
    let _ = unsafe { DestroyWindow(hwnd) };
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<isize> {
    match msg {
        WM_ERASEBKGND => return Some(1),
        WM_PAINT => paint(hwnd),
        WM_NCHITTEST => return Some(HTCAPTION as isize), // all of it is a title bar, so Windows moves it when dragged
        WM_NCLBUTTONDBLCLK => close(hwnd),
        WM_NCRBUTTONUP => show_menu(hwnd),
        WM_ACTIVATE => {
            with(hwnd, |p| p.is_active = wp.0 & 0xFFFF != 0);
            repaint(hwnd);
            return None;
        }
        WM_MOUSEWHEEL => {
            let steps = with(hwnd, |p| {
                p.wheel += (wp.0 >> 16) as i16 as i32;
                let steps = p.wheel / 120;
                p.wheel %= 120;
                steps
            })?;
            if is_down(VK_CONTROL) {
                set_opacity(hwnd, with(hwnd, |p| p.opacity)? + 10 * steps);
            } else {
                zoom_by(hwnd, steps, point_in(lp));
            }
        }
        WM_KEYDOWN => return key_down(hwnd, VIRTUAL_KEY(wp.0 as u16), is_down(VK_CONTROL)).then_some(0),
        WM_DPICHANGED => {} // the picture stays as large as it was on the screen
        WM_DESTROY => {
            let gone = OPEN.with_borrow_mut(|open| {
                let at = open.iter().position(|p| p.hwnd == hwnd)?;
                Some(open.remove(at))
            });
            drop(gone);
            trim_memory();
        }
        _ => return None,
    }
    Some(0)
}

fn key_down(hwnd: HWND, key: VIRTUAL_KEY, ctrl: bool) -> bool {
    match key {
        VK_ESCAPE => close(hwnd),
        VK_C if ctrl => copy(hwnd),
        VK_S if ctrl => save(hwnd),
        VK_0 => set_zoom(hwnd, 1.0, centre(hwnd)),
        VK_OEM_PLUS | VK_ADD => zoom_by(hwnd, 1, centre(hwnd)),
        VK_OEM_MINUS | VK_SUBTRACT => zoom_by(hwnd, -1, centre(hwnd)),
        _ => return false,
    }
    true
}

fn bounds(hwnd: HWND) -> Rect {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut r) };
    from_win(r)
}

fn centre(hwnd: HWND) -> Point {
    let r = bounds(hwnd);
    Point::new((r.l + r.r) / 2, (r.t + r.b) / 2)
}

fn zoom_by(hwnd: HWND, steps: i32, at: Point) {
    if let Some(zoom) = with(hwnd, |p| p.zoom) {
        set_zoom(hwnd, zoom * 1.1f32.powi(steps), at);
    }
}

/// The zoom that is taken when so much is asked for.
fn allowed_zoom(before: f32, wanted: f32, width: i32, height: i32) -> f32 {
    // Back to the exact size when passing it, or the text would stay a little blurred.
    let passes = (before < 1.0 && wanted > 1.0) || (before > 1.0 && wanted < 1.0) || (wanted - 1.0).abs() < 0.03;
    let smallest = (MIN_SIZE as f32 / width.min(height).max(1) as f32).min(1.0);
    if passes { 1.0 } else { wanted.clamp(smallest.max(0.1), 8.0) }
}

/// What is at a point of the screen stays there.
fn set_zoom(hwnd: HWND, wanted: f32, at: Point) {
    let r = bounds(hwnd);
    let Some((change, w, h)) = with(hwnd, |p| {
        let (width, height) = (p.picture.bitmap.width(), p.picture.bitmap.height());
        let zoom = allowed_zoom(p.zoom, wanted, width, height);
        let change = zoom / std::mem::replace(&mut p.zoom, zoom);
        (change, (width as f32 * zoom).round() as i32, (height as f32 * zoom).round() as i32)
    }) else {
        return;
    };
    let kept = |at: i32, start: i32| at - ((at - start) as f32 * change) as i32;
    let flags = SWP_NOZORDER | SWP_NOACTIVATE;
    let _ = unsafe { SetWindowPos(hwnd, None, kept(at.x, r.l), kept(at.y, r.t), w + 2 * EDGE, h + 2 * EDGE, flags) };
    repaint(hwnd);
}

fn set_opacity(hwnd: HWND, percent: i32) {
    let percent = percent.clamp(MIN_OPACITY, 100);
    with(hwnd, |p| p.opacity = percent);
    // Only while it is see-through: such windows have no shadow.
    let layered = WS_EX_LAYERED.0 as isize;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, if percent < 100 { style | layered } else { style & !layered });
        if percent < 100 {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), (percent * 255 / 100) as u8, LWA_ALPHA);
        }
    }
    repaint(hwnd);
}

fn copy(hwnd: HWND) {
    let content = with(hwnd, |p| Content::picture(&p.picture.bitmap, p.picture.bitmap.bounds())).flatten();
    if !content.is_some_and(|c| c.hand_over(hwnd)) {
        warn(hwnd, strings::clipboard_busy());
    }
}

fn save(hwnd: HWND) {
    let Some((path, format)) = dialogs::image_path(hwnd, &settings(|s| s.clone())) else { return };
    if let Some(picture) = with(hwnd, |p| Picture::new(&p.picture.bitmap, p.picture.bitmap.bounds())) {
        main_window::save_in_background(picture, path, format, None);
    }
}

fn show_menu(hwnd: HWND) {
    const COPY: usize = 1;
    const SAVE: usize = 2;
    const FULL_SIZE: usize = 3;
    const OPAQUE: usize = 4;
    const HALF_OPAQUE: usize = 5;
    const CLOSE: usize = 6;
    const CLOSE_ALL: usize = 7;
    let Some((zoom, opacity)) = with(hwnd, |p| (p.zoom, p.opacity)) else { return };
    let open: Vec<HWND> = OPEN.with_borrow(|open| open.iter().map(|p| p.hwnd).collect());
    let Some(mut menu) = PopupMenu::new() else { return };
    menu.add(COPY, &format!("{}\tCtrl+C", strings::copy_short()), Some(Glyph::Copy), false);
    menu.add(SAVE, &format!("{}\tCtrl+S", strings::save_short()), Some(Glyph::Save), false);
    menu.add_separator();
    menu.add(FULL_SIZE, &format!("{}\t0", strings::pin_full_size()), None, zoom == 1.0);
    menu.add(OPAQUE, strings::pin_opaque(), None, opacity == 100);
    menu.add(HALF_OPAQUE, strings::pin_see_through(), None, opacity < 100);
    menu.add_separator();
    menu.add(CLOSE, &format!("{}\tEsc", strings::pin_close()), Some(Glyph::Close), false);
    if open.len() > 1 {
        menu.add(CLOSE_ALL, strings::pin_close_all(), None, false);
    }
    match menu.show(hwnd) {
        COPY => copy(hwnd),
        SAVE => save(hwnd),
        FULL_SIZE => set_zoom(hwnd, 1.0, centre(hwnd)),
        OPAQUE => set_opacity(hwnd, 100),
        HALF_OPAQUE => set_opacity(hwnd, 50),
        CLOSE => close(hwnd),
        CLOSE_ALL => open.into_iter().for_each(close),
        _ => {}
    }
}

fn paint(hwnd: HWND) {
    let mut about = PAINTSTRUCT::default();
    // SAFETY: the two calls belong together, and the brush is deleted when it is not in use any more.
    unsafe {
        let dc = BeginPaint(hwnd, &mut about);
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        let r = from_win(client);
        with(hwnd, |p| {
            let brush = CreateSolidBrush(appearance::color_ref(if p.is_active { bar::ACCENT } else { bar::INK_OFF }));
            for side in r.except(r.inflate(-EDGE)) {
                FillRect(dc, &to_win(side), brush);
            }
            let _ = DeleteObject(brush.into());
            let inside = r.inflate(-EDGE);
            let (width, height) = (p.picture.bitmap.width(), p.picture.bitmap.height());
            if (inside.width(), inside.height()) == (width, height) {
                p.picture.copy_to(dc, inside);
            } else {
                SetStretchBltMode(dc, HALFTONE);
                let (w, h) = (inside.width(), inside.height());
                let _ = StretchBlt(dc, EDGE, EDGE, w, h, Some(p.picture.dc()), 0, 0, width, height, SRCCOPY);
            }
        });
        let _ = EndPaint(hwnd, &about);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_stops_at_the_exact_size_and_at_the_ends() {
        assert_eq!(allowed_zoom(0.95, 1.045, 400, 300), 1.0);
        assert_eq!(allowed_zoom(1.05, 0.95, 400, 300), 1.0);
        assert_eq!(allowed_zoom(1.0, 1.02, 400, 300), 1.0);
        assert_eq!(allowed_zoom(1.0, 1.1, 400, 300), 1.1);
        assert_eq!(allowed_zoom(7.9, 9.0, 400, 300), 8.0);
        assert_eq!(allowed_zoom(0.2, 0.01, 400, 300), 0.1);
        assert_eq!(allowed_zoom(0.5, 0.2, 400, 48), 0.5); // no smaller than the mouse can hold
        assert_eq!(allowed_zoom(1.0, 0.5, 10, 10), 1.0);
    }
}
