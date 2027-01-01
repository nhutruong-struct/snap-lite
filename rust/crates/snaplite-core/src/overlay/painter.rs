//! Draws the overlay's own controls: selection frame, toolbars, palette and labels.

use crate::bar;
use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, PointF, Rect, scaled};
use crate::icons::{self, Glyph};
use crate::pixels::Surface;
use crate::recording::setup::RecordingSetup;
use crate::strings;
use crate::text::{self, Font};

use super::buttons::{Button, ButtonId};
use super::flyout::{self, Flyout};
use super::palette::{COLORS, Palette, WIDTHS};
use super::record_bar::{self, RecordBar};
use super::start_bar::StartBar;
use super::toolbar::Toolbar;

fn handle_size(scale: f32) -> i32 {
    scaled(4.0, scale) * 2 + 1
}

/// One pixel of the monitor up to 150 %, so that it stays sharp.
fn thickness(scale: f32) -> i32 {
    (scale as i32).max(1)
}

/// How far the frame and its handles reach to both sides of the edge of the selection.
pub fn frame_reach(scale: f32) -> i32 {
    handle_size(scale) / 2 + thickness(scale) + 2
}

/// A dashed line just outside the selection, with round handles in the corners and, where there is room, between them.
pub fn frame(s: &mut Surface, sel: Rect, image: Rect, scale: f32) {
    let t = thickness(scale);
    let f = sel.inflate(t).intersect(image);
    border(s, f, t, scale);

    let size = handle_size(scale);
    let (wide, high) = (f.width() > 5 * size, f.height() > 5 * size);
    let (l, r, top, b) = (f.l + t / 2, f.r - t / 2, f.t + t / 2, f.b - t / 2);
    let (cx, cy) = ((f.l + f.r) / 2, (f.t + f.b) / 2);
    let handles =
        [(l, top, true), (r, top, true), (l, b, true), (r, b, true), (cx, top, wide), (cx, b, wide), (l, cy, high), (r, cy, high)];
    let mut g = Canvas::new(s, Align::Edges);
    for (x, y, shown) in handles {
        if shown && g.shows(Rect::at(Point::new(x, y)).inflate(size)) {
            let d = size as f32 - scale;
            let (x, y) = (x as f32 - d / 2.0, y as f32 - d / 2.0);
            g.fill_ellipse(bar::WHITE, x, y, d, d);
            g.ellipse(bar::ACCENT, 1.25 * scale, x, y, d, d);
        }
    }
}

/// Border just inside the window or region that a click would select.
pub fn target(s: &mut Surface, r: Rect, scale: f32) {
    border(s, r, thickness(scale), scale);
}

/// How far the frame of a mark that was clicked reaches into the rectangle it is drawn along.
pub fn mark_frame_width(scale: f32) -> i32 {
    thickness(scale)
}

/// Along the inside of a rectangle around a mark that was clicked: white dashes with dark ones between them, lighter than the
/// frame of the selection.
pub fn mark_frame(s: &mut Surface, r: Rect, scale: f32) {
    dashed(s, r, thickness(scale), scale, bar::WHITE);
}

/// The round button that deletes the mark that was clicked, red under the mouse.
pub fn delete_button(s: &mut Surface, r: Rect, hover: bool, scale: f32) {
    let mut g = Canvas::new(s, Align::Edges);
    if !g.shows(r) {
        return;
    }
    let (x, y, d) = (r.l as f32, r.t as f32, r.width() as f32);
    g.fill_ellipse(bar::WHITE, x, y, d, d);
    let edge = scale.max(1.0);
    g.fill_ellipse(if hover { bar::RED_FILL } else { bar::FILL }, x + edge, y + edge, d - 2.0 * edge, d - 2.0 * edge);
    let (cx, cy, arm) = (x + d / 2.0, y + d / 2.0, d * 0.17);
    for side in [-1.0, 1.0] {
        g.lines(bar::WHITE, 1.5 * scale, &[PointF::new(cx - arm, cy - side * arm), PointF::new(cx + arm, cy + side * arm)]);
    }
}

/// Dashes in the accent colour, dark ones between them, so that one of the two is seen on any picture.
fn border(s: &mut Surface, r: Rect, width: i32, scale: f32) {
    dashed(s, r, width, scale, bar::ACCENT);
}

/// A dashed line of the given width along the inside of all four sides, with dark dashes between those of the colour. The dashes
/// keep to a grid of the image, so they stand still while an edge moves.
fn dashed(s: &mut Surface, r: Rect, width: i32, scale: f32, color: u32) {
    let dash = scaled(4.0, scale).max(2);
    let sides = [Rect { b: r.t + width, ..r }, Rect { t: r.b - width, ..r }, Rect { r: r.l + width, ..r }, Rect { l: r.r - width, ..r }];
    for (i, side) in sides.into_iter().enumerate() {
        let seen = side.intersect(s.area());
        if seen.is_empty() {
            continue;
        }
        s.fill(seen, BETWEEN_DASHES);
        let is_flat = i < 2;
        let (from, to) = if is_flat { (seen.l, seen.r) } else { (seen.t, seen.b) };
        for d in (from - from.rem_euclid(2 * dash)..to).step_by(2 * dash as usize) {
            let part = if is_flat { Rect { l: d, r: d + dash, ..seen } } else { Rect { t: d, b: d + dash, ..seen } };
            s.fill(part.intersect(seen), color);
        }
    }
}

const BETWEEN_DASHES: u32 = bar::FILL;

fn shows(s: &Surface, panel: Rect, scale: f32) -> bool {
    panel.inflate(bar::reach(scale)).intersects(s.area())
}

fn middle(r: Rect, font: Font) -> i32 {
    text::centre(r.t, r.height(), font)
}

pub fn start(s: &mut Surface, bar: &StartBar, hover: Option<ButtonId>) {
    if !shows(s, bar.panel, bar.scale) {
        return;
    }
    let k = bar.scale;
    let key = |b: &Button| {
        let space = b.rect.height() - bar.key_box;
        Rect::from_size(b.rect.r - (b.rect.height() + bar.key_box) / 2, b.rect.t + space / 2, bar.key_box, bar.key_box)
    };
    let mut g = Canvas::new(s, Align::Edges);
    bar::panel(&mut g, bar.panel, 11.0, k);
    for b in &bar.buttons {
        let on = hover == Some(b.id);
        g.round_rect(b.rect, 7.0 * k, if on { bar::ACCENT } else { bar::HOVER });
        g.round_rect(key(b), 4.0 * k, if on { 0x3300_0000 } else { bar::FILL });
    }
    text::draw(s, bar.hint_text, bar.hint.l + bar.inset, middle(bar.hint, bar.font), bar.font, bar::INK_DIM);
    for b in &bar.buttons {
        let on = hover == Some(b.id);
        let ink = if on { bar::WHITE } else { bar::INK };
        text::draw(s, StartBar::text_of(b.id), b.rect.l + bar.inset, middle(b.rect, bar.font), bar.font, ink);
        let (letter, place) = (StartBar::key_of(b.id), key(b));
        let x = place.l + (place.width() - text::width(letter, bar.key_font)) / 2;
        text::draw(s, letter, x, middle(place, bar.key_font), bar.key_font, if on { bar::WHITE } else { bar::INK_DIM });
    }
}

fn label_font(scale: f32) -> Font {
    Font::label(scaled(12.0, scale))
}

fn label_inset(scale: f32) -> i32 {
    scaled(9.0, scale)
}

pub fn label_rect(text: &str, x: i32, y: i32, scale: f32) -> Rect {
    let font = label_font(scale);
    Rect::from_size(x, y, text::width(text, font) + 2 * label_inset(scale), text::line_height(font) + 2 * scaled(4.0, scale))
}

/// Where the tooltip of a button goes: under the bar that the button is on, or over it where there is no room.
pub fn tip_rect(text: &str, button: Rect, bar: Rect, monitor: Rect, scale: f32) -> Rect {
    let r = label_rect(text, 0, 0, scale);
    let gap = scaled(8.0, scale);
    let x = (button.l + (button.width() - r.width()) / 2).min(monitor.r - r.width()).max(monitor.l);
    let y = bar.b + gap;
    r.offset(x, if y + r.height() > monitor.b { bar.t - gap - r.height() } else { y })
}

pub fn label(s: &mut Surface, text: &str, r: Rect, scale: f32) {
    if !r.intersects(s.area()) {
        return;
    }
    Canvas::new(s, Align::Edges).bordered_rect(r, 6.0 * scale, bar::FILL, bar::BORDER);
    let font = label_font(scale);
    text::draw(s, text, r.l + label_inset(scale), middle(r, font), font, bar::INK);
}

fn notice_font(scale: f32) -> Font {
    Font::label(scaled(15.0, scale))
}

/// Where a text goes that is to be seen at once: in the middle of an area.
pub fn notice_rect(text: &str, area: Rect, scale: f32) -> Rect {
    let font = notice_font(scale);
    let (width, height) = (text::width(text, font) + 2 * scaled(18.0, scale), text::line_height(font) + 2 * scaled(11.0, scale));
    Rect::in_middle(area, area, width, height)
}

pub fn notice(s: &mut Surface, text: &str, r: Rect, scale: f32) {
    if !shows(s, r, scale) {
        return;
    }
    bar::panel(&mut Canvas::new(s, Align::Edges), r, 11.0, scale);
    let font = notice_font(scale);
    text::draw(s, text, r.l + scaled(18.0, scale), middle(r, font), font, bar::INK);
}

/// What of the toolbar changes while it is shown.
pub struct ToolbarState {
    pub active: Option<ButtonId>,
    pub hover: Option<ButtonId>,
    pub color: u32,
    pub can_undo: bool,
    pub can_redo: bool,
}

pub fn toolbar(s: &mut Surface, ui: &Toolbar, state: &ToolbarState) {
    if !shows(s, ui.panel, ui.scale) {
        return;
    }
    let k = ui.scale;
    let mut g = Canvas::new(s, Align::Edges);
    bar::panel(&mut g, ui.panel, 11.0, k);
    for &Button { id, rect } in &ui.buttons {
        if !g.shows(rect) {
            continue;
        }
        let hover = state.hover == Some(id);
        if id == ButtonId::Copy {
            g.round_rect(rect, 7.0 * k, if hover { bar::ACCENT_HOVER } else { bar::ACCENT });
            icons::draw(&mut g, Glyph::Copy, Rect { r: rect.l + scaled(32.0, k), ..rect }, bar::WHITE, 0.9 * k, 0);
            continue;
        }
        let enabled = match id {
            ButtonId::Undo => state.can_undo,
            ButtonId::Redo => state.can_redo,
            _ => true,
        };
        let active = state.active == Some(id);
        let ink = match id.own_ink() {
            _ if active => bar::WHITE,
            Some(ink) => ink,
            _ if enabled => bar::INK,
            _ => bar::INK_OFF,
        };
        if active || (hover && enabled) {
            g.round_rect(rect.inflate(-(k as i32)), 7.0 * k, if active { bar::ACCENT } else { bar::HOVER });
        }
        icons::draw(&mut g, id.glyph(), rect, ink, k, state.color);
    }
    for line in &ui.dividers {
        s.fill(*line, bar::BORDER);
    }
    let (copy, font) = (ui.rect_of(ButtonId::Copy), Toolbar::font(k));
    text::draw(s, strings::copy_short(), copy.l + scaled(29.0, k), middle(copy, font), font, bar::WHITE);
}

/// The tools of a kind, each with its name. The one in use is lit, and the one under the mouse.
pub fn flyout(s: &mut Surface, list: &Flyout, active: Option<ButtonId>, mouse: Point, scale: f32) {
    if !shows(s, list.panel, scale) {
        return;
    }
    let mut g = Canvas::new(s, Align::Edges);
    bar::panel(&mut g, list.panel, 11.0, scale);
    for &Button { id, rect } in &list.buttons {
        let on = active == Some(id);
        if on || rect.contains(mouse) {
            g.round_rect(rect.inflate(-(scale as i32)), 7.0 * scale, if on { bar::ACCENT } else { bar::HOVER });
        }
        let ink = if on { bar::WHITE } else { id.own_ink().unwrap_or(bar::INK) };
        icons::draw(&mut g, id.glyph(), Rect { r: rect.l + rect.height(), ..rect }, ink, scale, 0);
    }
    for &Button { id, rect } in &list.buttons {
        let ink = if active == Some(id) { bar::WHITE } else { bar::INK };
        text::draw(s, flyout::text_of(id), rect.l + rect.height() + scaled(2.0, scale), middle(rect, list.font), list.font, ink);
    }
}

/// What is on is lit in the accent colour; what is off is dim and struck through. Values stand inside their icons.
pub fn record_bar(s: &mut Surface, bar: &RecordBar, setup: RecordingSetup, hover: Option<ButtonId>) {
    if !shows(s, bar.panel, bar.scale) {
        return;
    }
    let (k, unit) = (bar.scale, bar.icon_scale());
    let ink_of = |id: ButtonId| match () {
        _ if id == ButtonId::Close => bar::INK,
        _ if record_bar::is_on(id, setup) && record_bar::is_enabled(id, setup) => bar::ACCENT,
        _ => bar::INK_OFF,
    };
    let mut g = Canvas::new(s, Align::Edges);
    bar::panel(&mut g, bar.panel, 12.0, k);
    for &Button { id, rect } in &bar.buttons {
        let hover = hover == Some(id);
        if id == ButtonId::Record {
            bar::tile(&mut g, rect, k, if hover { bar::RED_HOVER } else { bar::RED_FILL });
            icons::draw(&mut g, Glyph::Record, rect, bar::WHITE, unit, bar::WHITE);
            continue;
        }
        let choice = id != ButtonId::Close;
        let (enabled, on) = (record_bar::is_enabled(id, setup), record_bar::is_on(id, setup));
        if choice && on && enabled {
            bar::tile(&mut g, rect, k, bar::ACCENT_TINT);
        }
        if hover && enabled {
            bar::tile(&mut g, rect, k, if on && choice { bar::ACCENT_TINT } else { bar::HOVER });
        }
        let glyph = match id {
            ButtonId::Countdown if !on => Glyph::Timer,
            ButtonId::Format if setup.gif => Glyph::Gif,
            _ => id.glyph(),
        };
        icons::draw(&mut g, glyph, rect, ink_of(id), unit, 0);
        if !on {
            strike(&mut g, rect, if hover && enabled { bar::HOVER } else { bar::FILL }, unit);
        }
    }
    s.fill(bar.divider, bar::BORDER);
    for &Button { id, rect } in &bar.buttons {
        let value = record_bar::value_of(id, setup);
        if value.is_empty() {
            continue;
        }
        // Three letters have to fit where otherwise two digits are.
        let font = Font::typed(scaled(if value.len() > 2 { 6.8 } else { 7.6 }, unit));
        // The middle of the ring, the gauge and the frame on the grid of the icons.
        let down = if id == ButtonId::Format { 0.0 } else { unit };
        let x = rect.l + (rect.width() - text::width(&value, font) + 1) / 2;
        let y = rect.t + ((rect.height() - text::line_height(font)) as f32 / 2.0 + down).round_ties_even() as i32;
        text::draw(s, &value, x, y, font, ink_of(id));
    }
}

/// A line across an icon, with a gap in the colour behind it so that it stands out from the icon.
fn strike(g: &mut Canvas, icon: Rect, behind: u32, k: f32) {
    let (x, y) = ((icon.l + icon.r) as f32 / 2.0, (icon.t + icon.b) as f32 / 2.0);
    let (d, off) = (7.5 * k, 1.4 * k);
    g.lines(behind, 1.8 * k, &[PointF::new(x - d + off, y - d), PointF::new(x + d + off, y + d)]);
    g.lines(bar::INK_OFF, 1.6 * k, &[PointF::new(x - d, y - d), PointF::new(x + d, y + d)]);
}

pub fn palette(s: &mut Surface, p: &Palette, color: u32, width: i32, mouse: Point, scale: f32) {
    if !shows(s, p.panel, scale) {
        return;
    }
    let corner = |c: Rect, d: f32| (c.l as f32 + (c.width() as f32 - d) / 2.0, c.t as f32 + (c.height() as f32 - d) / 2.0);
    let mut g = Canvas::new(s, Align::Edges);
    bar::panel(&mut g, p.panel, 12.0, scale);
    for (&c, &cell) in COLORS.iter().zip(&p.color_cells) {
        let chosen = c == color;
        let d = scale
            * match () {
                _ if chosen => 14.0,
                _ if cell.contains(mouse) => 24.0,
                _ => 20.0,
            };
        let (x, y) = corner(cell, d);
        g.fill_ellipse(c, x, y, d, d);
        if chosen {
            let ring = 22.0 * scale;
            let (x, y) = corner(cell, ring);
            g.ellipse(bar::WHITE, 2.0 * scale, x, y, ring, ring);
        } else if c == 0xFF00_0000 {
            g.ellipse(bar::INK_OFF, scale, x, y, d, d);
        }
    }
    for (&w, &cell) in WIDTHS.iter().zip(&p.width_cells) {
        let on = w == width;
        if on || cell.contains(mouse) {
            g.round_rect(cell.inflate(-scaled(2.0, scale)), 7.0 * scale, if on { bar::ACCENT } else { bar::HOVER });
        }
        let d = (3.0 + w as f32 * 1.1) * scale;
        let (x, y) = corner(cell, d);
        g.fill_ellipse(bar::INK, x, y, d, d);
    }
    s.fill(p.divider, bar::BORDER);
}
