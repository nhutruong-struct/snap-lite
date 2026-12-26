//! How everything looks that floats over the screen: toolbars, labels, the recording bar. Always dark, whatever the theme of
//! the system, so that it stands out from the picture and does not dazzle.

use crate::canvas::Canvas;
use crate::geometry::{Rect, scaled};

pub const FILL: u32 = 0xFF1B_1E24;
pub const BORDER: u32 = 0xFF3A_404A;
pub const HOVER: u32 = 0xFF31_363F;
pub const PRESSED: u32 = 0xFF3C_424D;
pub const INK: u32 = 0xFFF1_F4F8;
pub const INK_DIM: u32 = 0xFFA9_B2BE;
pub const INK_OFF: u32 = 0xFF6B_7480;
pub const WHITE: u32 = 0xFFFF_FFFF;
pub const ACCENT: u32 = 0xFF14_B8A6;
pub const ACCENT_HOVER: u32 = 0xFF22_CDBA;
/// Laid over the bar behind a choice that is on.
pub const ACCENT_TINT: u32 = 0x2E14_B8A6;
pub const RED: u32 = 0xFFFF_453A;
pub const RED_FILL: u32 = 0xFFE5_342A;
pub const RED_HOVER: u32 = 0xFFFF_5A50;
pub const YELLOW: u32 = 0xFFFF_D60A;

// Of the bars for recording, before and while it runs, in 96-dpi pixels: a button, the space around them, and a unit of the
// grid of their icons.
pub const CELL: f32 = 46.0;
pub const PAD: f32 = 5.0;
pub const ICON_UNIT: f32 = 1.5;

/// How far a panel and its shadow reach beyond the panel: what has to be repainted when it changes.
pub fn reach(scale: f32) -> i32 {
    scaled(10.0, scale) + 1
}

/// What lies behind the icon of a button on the bars for recording.
pub fn tile(g: &mut Canvas, button: Rect, scale: f32, color: u32) {
    g.round_rect(button.inflate(-scaled(2.0, scale)), 8.0 * scale, color);
}

/// A rounded panel with a soft shadow.
pub fn panel(g: &mut Canvas, r: Rect, radius: f32, scale: f32) {
    // One layer for every pixel, or the edge of each would be seen on a large screen.
    let layers = scaled(8.0, scale);
    let color = ((88 / layers) as u32) << 24;
    for d in (1..=layers).rev() {
        g.round_rect(r.inflate(d).offset(0, scaled(2.0, scale)), radius * scale + d as f32, color);
    }
    g.bordered_rect(r, radius * scale, FILL, BORDER);
}
