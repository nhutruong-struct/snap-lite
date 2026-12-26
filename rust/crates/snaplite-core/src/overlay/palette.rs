//! The small panel with colours and line widths, opened from the colour button.

use crate::geometry::{Rect, scaled};

const COLUMNS: usize = 6;

pub const COLORS: [u32; 12] = [
    0xFFFF_3B30,
    0xFFFF_9500,
    0xFFFF_D60A,
    0xFF34_C759,
    0xFF00_C7BE,
    0xFF0A_84FF,
    0xFF5E_5CE6,
    0xFFFF_2D95,
    0xFF8B_5E3C,
    0xFF00_0000,
    0xFF8E_8E93,
    0xFFFF_FFFF,
];

pub const WIDTHS: [i32; COLUMNS] = [1, 2, 3, 5, 8, 12];

pub struct Palette {
    pub panel: Rect,
    pub divider: Rect,
    pub color_cells: [Rect; COLORS.len()],
    pub width_cells: [Rect; WIDTHS.len()],
}

impl Palette {
    /// `button` is the colour button, over or under which the panel is centred.
    pub fn new(button: Rect, toolbar: Rect, monitor: Rect, scale: f32) -> Self {
        let (cell, pad, gap) = (scaled(32.0, scale), scaled(8.0, scale), scaled(8.0, scale));
        let between = 2 * pad + 1;
        let (w, h) = (COLUMNS as i32 * cell + 2 * pad, 3 * cell + 2 * pad + between);
        let x = (button.l + (button.width() - w) / 2).min(monitor.r - w).max(monitor.l);
        let mut y = toolbar.b + gap;
        if y + h > monitor.b {
            y = monitor.t.max(toolbar.t - gap - h);
        }
        let place =
            |i: usize, top: i32| Rect::from_size(x + pad + (i % COLUMNS) as i32 * cell, top + (i / COLUMNS) as i32 * cell, cell, cell);
        Self {
            panel: Rect::from_size(x, y, w, h),
            divider: Rect::from_size(x + 2 * pad, y + pad + 2 * cell + pad, w - 4 * pad, 1),
            color_cells: std::array::from_fn(|i| place(i, y + pad)),
            width_cells: std::array::from_fn(|i| place(i, y + pad + 2 * cell + between)),
        }
    }
}
