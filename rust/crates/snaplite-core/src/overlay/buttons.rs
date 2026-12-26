//! What the bars of the overlay are made of.

use crate::geometry::{Point, Rect};
use crate::icons::Glyph;

use super::shapes::{GREEN, RED};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ButtonId {
    // drawing
    Pen,
    Line,
    Arrow,
    Box,
    Ellipse,
    Marker,
    Text,
    Step,
    Pixelate,
    Tick,
    Cross,
    Color,
    Undo,
    Redo,
    // the arrows beside buttons that several tools share
    MorePens,
    MoreForms,
    MoreMarks,
    // what to do with the picture
    Scroll,
    Pin,
    Save,
    Copy,
    Close,
    // what to capture, on the start bar
    FullScreen,
    NoTaskbar,
    LastArea,
    Record,
    // what to record, on the record bar
    SystemSound,
    Microphone,
    Pointer,
    ClickMark,
    ClickSound,
    Countdown,
    FrameRate,
    Format,
}

impl ButtonId {
    pub fn glyph(self) -> Glyph {
        match self {
            Self::Pen => Glyph::Pen,
            Self::Line => Glyph::Line,
            Self::Arrow => Glyph::Arrow,
            Self::Box => Glyph::Box,
            Self::Ellipse => Glyph::Ellipse,
            Self::Marker => Glyph::Marker,
            Self::Text => Glyph::Text,
            Self::Step => Glyph::Step,
            Self::Pixelate => Glyph::Pixelate,
            Self::Tick => Glyph::Tick,
            Self::Cross => Glyph::Close,
            Self::Color => Glyph::Color,
            Self::Undo => Glyph::Undo,
            Self::Redo => Glyph::Redo,
            Self::MorePens | Self::MoreForms | Self::MoreMarks => Glyph::More,
            Self::Scroll => Glyph::Scroll,
            Self::Pin => Glyph::Pin,
            Self::Save => Glyph::Save,
            Self::Copy => Glyph::Copy,
            Self::Close => Glyph::Close,
            Self::FullScreen => Glyph::Screen,
            Self::NoTaskbar => Glyph::ScreenNoTaskbar,
            Self::LastArea => Glyph::LastArea,
            Self::Record => Glyph::Record,
            Self::SystemSound => Glyph::SystemSound,
            Self::Microphone => Glyph::Microphone,
            Self::Pointer => Glyph::Pointer,
            Self::ClickMark => Glyph::ClickMark,
            Self::ClickSound => Glyph::ClickSound,
            Self::Countdown => Glyph::Countdown,
            Self::FrameRate => Glyph::FrameRate,
            Self::Format => Glyph::Film,
        }
    }

    /// The colour of its icon, if that says what the tool does.
    pub fn own_ink(self) -> Option<u32> {
        match self {
            Self::Tick => Some(GREEN),
            Self::Cross => Some(RED),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub id: ButtonId,
    pub rect: Rect,
}

pub fn hit_test(buttons: &[Button], p: Point) -> Option<ButtonId> {
    buttons.iter().find(|b| b.rect.contains(p)).map(|b| b.id)
}

/// Empty when there is no such button.
pub fn rect_of(buttons: &[Button], id: ButtonId) -> Rect {
    buttons.iter().find(|b| b.id == id).map_or(Rect::default(), |b| b.rect)
}

/// Where a bar goes that belongs to a selection: centred below it, else above it, else inside at the bottom.
pub fn place(selection: Rect, monitor: Rect, gap: i32, w: i32, h: i32) -> Rect {
    let inside = selection.intersect(monitor);
    let s = if inside.is_empty() { selection } else { inside };
    let x = (s.l + (s.width() - w) / 2).min(monitor.r - w).max(monitor.l);
    let fits = |y: &i32| *y >= monitor.t && y + h <= monitor.b;
    let y = [s.b + gap, s.t - gap - h, s.b - gap - h].into_iter().find(fits).unwrap_or(monitor.t.max(monitor.b - h));
    Rect::from_size(x, y, w, h)
}
