//! The list of tools that share a button of the toolbar, opened from the small arrow beside that button.

use crate::geometry::{Point, Rect, scaled};
use crate::strings;
use crate::text::{self, Font};

use super::buttons::{self, Button, ButtonId};
use super::toolbar::{Toolbar, kind_of};

pub struct Flyout {
    /// The arrow that opened it.
    pub more: ButtonId,
    pub panel: Rect,
    /// One below the other, each as wide as the panel.
    pub buttons: Vec<Button>,
    pub font: Font,
}

impl Flyout {
    pub fn new(more: ButtonId, toolbar: &Toolbar, monitor: Rect) -> Self {
        let scale = toolbar.scale;
        let (cell, pad, gap) = (scaled(34.0, scale), scaled(5.0, scale), scaled(8.0, scale));
        let font = Font::label(scaled(13.0, scale));
        let tools = kind_of(more).map_or(&[][..], |kind| kind.tools);
        let widest = tools.iter().map(|&id| text::width(text_of(id), font)).max().unwrap_or(0);
        let (w, h) = (cell + widest + scaled(12.0, scale) + 2 * pad, tools.len() as i32 * cell + 2 * pad);
        // In line with the button that the tools share, which is just before the arrow.
        let x = (toolbar.rect_of(more).l - cell - pad).min(monitor.r - w).max(monitor.l);
        let mut y = toolbar.panel.b + gap;
        if y + h > monitor.b {
            y = monitor.t.max(toolbar.panel.t - gap - h);
        }
        let row = |i: usize| Rect::from_size(x + pad, y + pad + i as i32 * cell, w - 2 * pad, cell);
        let buttons = tools.iter().enumerate().map(|(i, &id)| Button { id, rect: row(i) }).collect();
        Self { more, panel: Rect::from_size(x, y, w, h), buttons, font }
    }

    pub fn tool_at(&self, p: Point) -> Option<ButtonId> {
        buttons::hit_test(&self.buttons, p)
    }
}

/// What a drawing tool is called, with its key.
pub fn text_of(tool: ButtonId) -> &'static str {
    match tool {
        ButtonId::Pen => strings::pen(),
        ButtonId::Line => strings::line(),
        ButtonId::Arrow => strings::arrow(),
        ButtonId::Box => strings::rectangle(),
        ButtonId::Ellipse => strings::ellipse(),
        ButtonId::Marker => strings::marker(),
        ButtonId::Text => strings::text_tool(),
        ButtonId::Step => strings::step(),
        ButtonId::Pixelate => strings::pixelate(),
        ButtonId::Tick => strings::tick(),
        ButtonId::Cross => strings::cross(),
        _ => "",
    }
}
