//! How the window and its controls look.

use snaplite_core::app::theme::Palette;
use snaplite_core::canvas::{Align, Canvas};
use snaplite_core::geometry::Rect;
use snaplite_core::icons;
use snaplite_core::stamp::StampPlace;
use snaplite_core::strings::{self, Language};
use snaplite_core::text::Metrics;
use windows::Win32::Foundation::{HWND, SIZE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DeleteObject, EndPaint,
    GetTextExtentPoint32W, GetTextMetricsW, HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, TEXTMETRICW, TRANSPARENT, TextOutW,
};
use windows::Win32::UI::Controls::NMCUSTOMDRAW;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETSTATE, DI_NORMAL, DestroyIcon, DrawIconEx, GWL_STYLE, GetWindowLongPtrW, WM_QUERYUISTATE, WS_DISABLED,
};
use windows::core::{PCWSTR, w};

use super::super::dib::Dib;
use super::super::{app_icon, appearance, from_win, window_text};
use super::{STATE, client, control_of, invalidate, is_field, is_start, items, page, px, px_rect, send};
use crate::settings_layout::{ABOUT_ICON, Card, Control, Kind, NAV_WIDTH, Page, START_ICON};

#[derive(Clone, Copy, Default)]
pub struct Fonts {
    normal: HFONT,
    bold: HFONT,
    small: HFONT,
    title: HFONT,
    /// What the user types is in the same font in every language.
    typed: HFONT,
}

impl Fonts {
    pub fn new(px: impl Fn(i32) -> i32) -> Self {
        let own = if strings::language() == Language::Japanese { w!("Yu Gothic UI") } else { w!("Segoe UI") };
        let font = |size, weight, face: PCWSTR| {
            let (charset, out, clip, quality) = (DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY);
            unsafe { CreateFontW(-px(size), 0, 0, 0, weight, 0, 0, 0, charset, out, clip, quality, 0, face) }
        };
        Self {
            normal: font(14, 400, own),
            bold: font(14, 600, own),
            small: font(12, 400, own),
            title: font(22, 600, own),
            typed: font(14, 400, w!("Segoe UI")),
        }
    }

    pub fn of(&self, control: &Control) -> HFONT {
        match control.kind {
            Kind::Title => self.title,
            Kind::Hint | Kind::Header => self.small,
            Kind::Primary => self.bold,
            Kind::Field | Kind::Shortcut => self.typed,
            _ if control.own_font => self.typed,
            _ => self.normal,
        }
    }

    pub fn delete(self) {
        for font in [self.normal, self.bold, self.small, self.title, self.typed].into_iter().filter(|f| !f.is_invalid()) {
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Brushes {
    page: HBRUSH,
    card: HBRUSH,
    field: HBRUSH,
}

impl Brushes {
    pub fn new(p: &Palette) -> Self {
        let brush = |color| unsafe { CreateSolidBrush(appearance::color_ref(color)) };
        Self { page: brush(p.page), card: brush(p.card), field: brush(p.field) }
    }

    pub fn delete(self) {
        for brush in [self.page, self.card, self.field].into_iter().filter(|b| !b.is_invalid()) {
            let _ = unsafe { DeleteObject(brush.into()) };
        }
    }
}

fn cards_of_page(page: Page) -> Vec<Card> {
    STATE.with(|s| s.cards.borrow().iter().filter(|c| c.page == page).copied().collect())
}

pub fn paint(hwnd: HWND) {
    let mut about = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut about) };
    let area = client(hwnd);
    if let Some(mut picture) = Dib::new(area.width().max(1), area.height().max(1)) {
        paint_window(&mut picture, area);
        picture.copy_to(dc, area);
    }
    let _ = unsafe { EndPaint(hwnd, &about) };
}

fn paint_window(picture: &mut Dib, area: Rect) {
    let (p, thin, page) = (appearance::colors(), px(1).max(1), page());
    let (cards, focused) = (cards_of_page(page), unsafe { GetFocus() });
    let s = &mut picture.bitmap.surface();
    s.fill(area, p.page);
    if !is_start() {
        s.fill(Rect { r: px(NAV_WIDTH), ..area }, p.side);
    }
    {
        let g = &mut Canvas::new(s, Align::Edges);
        for card in &cards {
            g.bordered_rect(px_rect(card.rect), px(8) as f32, p.card, p.border);
        }
        for (hwnd, control) in items() {
            if !(is_field(control.kind) || control.kind == Kind::Key) || control.page != Some(page) {
                continue;
            }
            let (r, radius, is_focused) = (px_rect(control.rect), px(6), hwnd == focused);
            let border = if is_focused { 2 * thin } else { thin };
            g.round_rect(r, radius as f32, if is_focused { p.accent } else { p.field_border });
            g.round_rect(r.inflate(-border), (radius - border).max(1) as f32, p.field);
        }
        for (glyph, rect) in STATE.with(|s| s.icons.borrow().clone()) {
            icons::draw(g, glyph, px_rect(rect), p.text_dim, px(18) as f32 / 20.0, 0);
        }
    }
    let (left, right) = STATE.with(|s| s.lines.get());
    for card in &cards {
        for y in (card.rect.t + card.row..card.rect.b).step_by(card.row as usize) {
            s.fill(Rect::new(px(left), px(y), px(right), px(y) + thin), p.border);
        }
    }
    let icon = match page {
        Page::Start => START_ICON,
        Page::About => ABOUT_ICON,
        _ => return,
    };
    let (x, y, size) = (px(STATE.with(|s| s.left.get())), px(icon.0), px(icon.1));
    let icon = app_icon(size);
    // SAFETY: the icon is this function's own.
    unsafe {
        let _ = DrawIconEx(picture.dc(), x, y, icon, size, size, 0, None, DI_NORMAL);
        let _ = DestroyIcon(icon);
    }
}

fn is_on_card(control: &Control) -> bool {
    STATE.with(|s| s.cards.borrow().iter().any(|card| Some(card.page) == control.page && card.rect.contains_rect(control.rect)))
}

/// Colours for the texts and boxes, which Windows draws.
pub fn background(dc: HDC, hwnd: HWND) -> HBRUSH {
    let (p, brushes, control) = (appearance::colors(), STATE.with(|s| s.brushes.get()), control_of(hwnd));
    let kind = control.as_ref().map(|c| c.kind);
    let (color, brush) = match kind {
        Some(Kind::Field | Kind::Shortcut | Kind::Key) => (p.field, brushes.field),
        _ if control.as_ref().is_some_and(is_on_card) => (p.card, brushes.card),
        _ => (p.page, brushes.page),
    };
    let ink = if matches!(kind, Some(Kind::Hint | Kind::Header)) { p.text_dim } else { p.text };
    unsafe {
        SetTextColor(dc, appearance::color_ref(ink));
        SetBkColor(dc, appearance::color_ref(color));
    }
    brush
}

/// How a control is right now.
struct Look {
    on: bool,
    hover: bool,
    enabled: bool,
    /// Whether it has the keyboard, and that is used.
    focused: bool,
}

/// Draws a button, switch or choice instead of Windows. Returns whether it did.
pub fn draw_control(info: &NMCUSTOMDRAW) -> bool {
    const CHECKED: isize = 1;
    const PRESSED: isize = 4;
    const FOCUSED: isize = 8;
    const HOT: isize = 0x200;
    let hwnd = info.hdr.hwndFrom;
    let Some(control) = control_of(hwnd) else { return false };
    let state = send(hwnd, BM_GETSTATE, 0, 0);
    let look = Look {
        on: state & CHECKED != 0,
        hover: state & (HOT | PRESSED) != 0,
        enabled: unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32 & WS_DISABLED.0 == 0,
        // Only once the keyboard is used, as everywhere in Windows.
        focused: state & FOCUSED != 0 && send(hwnd, WM_QUERYUISTATE, 0, 0) & 1 == 0,
    };
    let r = client(hwnd);
    let Some(mut picture) = (!r.is_empty()).then(|| Dib::new(r.width(), r.height())).flatten() else { return true };
    let (text, ink, centred) = draw(&mut picture, &control, &look, r);
    if control.place == StampPlace::None {
        let font = STATE.with(|s| s.fonts.get()).of(&control);
        draw_text(picture.dc(), &window_text(hwnd), text, font, ink, centred);
    }
    let at = from_win(info.rc);
    picture.copy_to(info.hdc, r.offset(at.l, at.t));
    true
}

/// Everything but the text. Returns where that goes, its colour, and whether it is in the middle.
fn draw(picture: &mut Dib, control: &Control, look: &Look, r: Rect) -> (Rect, u32, bool) {
    let p = appearance::colors();
    let s = &mut picture.bitmap.surface();
    s.fill(
        r,
        match control.kind {
            Kind::Nav => p.side,
            _ if is_on_card(control) => p.card,
            _ => p.page,
        },
    );
    let mut ink = if look.enabled { p.text } else { p.switch_off };
    let (mut text, mut centred) = (r, true);
    let d = |length: i32| px(length) as f32;
    let g = &mut Canvas::new(s, Align::Edges);
    match control.kind {
        Kind::Button => g.bordered_rect(r, d(6), if look.hover { p.hover } else { p.card }, p.field_border),
        Kind::Primary => {
            g.round_rect(r, d(6), if look.hover { p.accent_hover } else { p.accent });
            ink = p.on_accent;
        }
        Kind::Segment => {
            // One long track behind all choices: rounded only at its ends.
            let track = Rect::new(if control.first { 0 } else { -px(20) }, 0, if control.last { r.r } else { r.r + px(20) }, r.b);
            g.bordered_rect(track, d(7), p.track, p.border);
            if look.on {
                g.round_rect(r.inflate(-px(2)), d(5), if look.enabled { p.accent } else { p.hover });
            } else if look.hover && look.enabled {
                g.round_rect(r.inflate(-px(2)), d(5), p.hover);
            }
            if look.on && look.enabled {
                ink = p.on_accent;
            }
            if control.place != StampPlace::None {
                draw_place(g, r, control.place, ink);
            }
        }
        Kind::Switch => {
            let pill = Rect::from_size(r.r - px(40), (r.height() - px(22)) / 2, px(40), px(22));
            let (round, knob) = (pill.height() as f32 / 2.0, px(14));
            let off = if look.enabled { p.switch_off } else { p.field_border };
            if look.on {
                let color = match look.hover {
                    _ if !look.enabled => p.field_border,
                    true => p.accent_hover,
                    false => p.accent,
                };
                g.round_rect(pill, round, color);
            } else {
                g.round_rect(pill, round, off);
                g.round_rect(pill.inflate(-px(1).max(1)), round, if look.hover && look.enabled { p.hover } else { p.card });
            }
            let left = if look.on { pill.r - knob - px(4) } else { pill.l + px(4) };
            let top = pill.t as f32 + (pill.height() - knob) as f32 / 2.0;
            g.fill_ellipse(if look.on { p.on_accent } else { off }, left as f32, top, knob as f32, knob as f32);
            centred = false;
        }
        Kind::Nav => {
            if look.on || look.hover {
                g.round_rect(r, d(6), if look.on { p.card } else { p.hover });
            }
            if look.on {
                g.round_rect(Rect::from_size(0, r.height() / 4, px(3), r.height() / 2), d(1), p.accent);
            }
            if let Some(icon) = control.icon {
                let ink = if look.on { p.accent } else { p.text_dim };
                icons::draw(g, icon, Rect::from_size(px(10), 0, px(24), r.height()), ink, d(18) / 20.0, 0);
            }
            text.l = px(42);
            centred = false;
        }
        _ => {}
    }
    if look.focused {
        let on_accent = control.kind == Kind::Primary || (control.kind == Kind::Segment && look.on);
        let color = if on_accent { p.text } else { p.accent };
        g.round_frame(color, d(2), d(1), d(1), (r.width() - px(2)) as f32, (r.height() - px(2)) as f32, d(5));
    }
    (text, ink, centred)
}

/// A small picture with a mark where the date and time go.
fn draw_place(g: &mut Canvas, button: Rect, place: StampPlace, ink: u32) {
    let k = STATE.with(|s| s.dpi.get()) as f32 / 96.0;
    let (w, h) = (20.0 * k, 14.0 * k);
    let (x, y) = ((button.width() as f32 - w) / 2.0, (button.height() as f32 - h) / 2.0);
    g.round_frame(ink, 1.25 * k, x, y, w, h, 2.5 * k);
    let (mark_w, mark_h, inset) = (px(6), px(3), 2.5 * k);
    let (column, is_top) = ((place as i32 - 1) % 3, (place as i32) <= StampPlace::TopRight as i32);
    let left = x + inset + column as f32 * (w - 2.0 * inset - mark_w as f32) / 2.0;
    let top = if is_top { y + inset } else { y + h - inset - mark_h as f32 };
    g.round_rect(Rect::from_size(left.round() as i32, top.round() as i32, mark_w, mark_h), k.max(1.0), ink);
}

/// One line in the middle of the height; at the left, or in the middle of the width too.
fn draw_text(dc: HDC, text: &str, r: Rect, font: HFONT, color: u32, centred: bool) {
    let text: Vec<u16> = text.encode_utf16().collect();
    let (mut size, mut m) = (SIZE::default(), TEXTMETRICW::default());
    // SAFETY: the font stays open until it is out of the context again.
    unsafe {
        let before = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, appearance::color_ref(color));
        let _ = GetTextExtentPoint32W(dc, &text, &mut size);
        let _ = GetTextMetricsW(dc, &mut m);
        let m = Metrics { height: m.tmHeight, ascent: m.tmAscent, accents: m.tmInternalLeading };
        let x = if centred { r.l + (r.width() - size.cx) / 2 } else { r.l };
        let _ = TextOutW(dc, x, m.centre(r.t, r.height()), &text);
        SelectObject(dc, before);
    }
}

/// An edit box gained or lost the focus.
pub fn repaint_field(hwnd: HWND) {
    if let Some(control) = control_of(hwnd).filter(|c| is_field(c.kind)) {
        invalidate(control.rect);
    }
}
