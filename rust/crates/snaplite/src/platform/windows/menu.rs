//! A menu of Windows with icons, light or dark. Being a real menu, it works with the keyboard and with screen readers.

use snaplite_core::canvas::{Align, Canvas};
use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::icons::{self, Glyph};
use snaplite_core::pixels::Bitmap;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, HMENU, MENUITEMINFOW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MIIM_BITMAP, SetForegroundWindow,
    SetMenuDefaultItem, SetMenuItemInfoW, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx,
};
use windows::core::{HSTRING, PCWSTR};

use super::{appearance, dib, mouse, screen};

pub struct PopupMenu {
    menu: HMENU,
    icons: Vec<HBITMAP>,
    at: Point,
    scale: f32,
}

impl PopupMenu {
    /// A menu that opens at the mouse.
    pub fn new() -> Option<Self> {
        let at = mouse();
        let menu = unsafe { CreatePopupMenu() }.ok()?;
        Some(Self { menu, icons: Vec::new(), at, scale: screen::monitor_at(Rect::at(at)).scale })
    }

    /// A key shown on the right follows after a tab in `text`. The numbers begin with 1.
    pub fn add(&mut self, id: usize, text: &str, icon: Option<Glyph>, is_checked: bool) {
        let kind = if is_checked { MF_CHECKED } else { MF_STRING };
        let _ = unsafe { AppendMenuW(self.menu, kind, id, &HSTRING::from(text)) };
        let Some(icon) = icon.and_then(|glyph| icon_bitmap(glyph, scaled(18.0, self.scale), appearance::menu_text())) else { return };
        self.icons.push(icon);
        let info = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_BITMAP, hbmpItem: icon, ..Default::default() };
        let _ = unsafe { SetMenuItemInfoW(self.menu, id as u32, false, &info) };
    }

    pub fn add_separator(&mut self) {
        let _ = unsafe { AppendMenuW(self.menu, MF_SEPARATOR, 0, PCWSTR::null()) };
    }

    pub fn set_default(&mut self, id: usize) {
        let _ = unsafe { SetMenuDefaultItem(self.menu, id as u32, 0) };
    }

    /// Waits for the user; returns what was chosen, or 0. Messages come in meanwhile.
    pub fn show(self, owner: HWND) -> usize {
        appearance::apply_to_menus();
        // SAFETY: the menu lives as long as this.
        unsafe {
            let _ = SetForegroundWindow(owner); // otherwise the menu does not close when clicking elsewhere
            TrackPopupMenuEx(self.menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, self.at.x, self.at.y, owner, None).0 as usize
        }
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        // SAFETY: the menu goes before its icons.
        unsafe {
            let _ = DestroyMenu(self.menu);
            for icon in self.icons.drain(..) {
                let _ = DeleteObject(icon.into());
            }
        }
    }
}

/// With premultiplied alpha, as menus want it.
fn icon_pixels(glyph: Glyph, size: i32, ink: u32) -> Vec<u32> {
    // Drawing only goes over a picture. What an icon looks like on black and on white tells how much it covers.
    let [black, white] = [0, 0x00FF_FFFF].map(|ground| {
        let mut b = Bitmap::new(size, size);
        b.fill(ground);
        let area = b.bounds();
        icons::draw(&mut Canvas::new(&mut b.surface(), Align::Edges), glyph, area, ink, size as f32 / 20.0, 0);
        b
    });
    let cover = |black: u32, white: u32| {
        let green = |c: u32| c >> 8 & 255;
        let alpha = 255 - green(white).saturating_sub(green(black));
        alpha << 24 | black & 0x00FF_FFFF
    };
    black.iter().zip(white.iter()).map(|(&b, &w)| cover(b, w)).collect()
}

fn icon_bitmap(glyph: Glyph, size: i32, ink: u32) -> Option<HBITMAP> {
    dib::bitmap_of(size, size, &icon_pixels(glyph, size, ink))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_in_menus_have_soft_edges_and_an_empty_ground() {
        for ink in [0xFFF1_F4F8, 0xFF1B_1E24] {
            let pixels = icon_pixels(Glyph::Region, 27, ink);
            let alphas: Vec<u32> = pixels.iter().map(|p| p >> 24).collect();
            assert_eq!(alphas[0], 0);
            assert!(alphas.contains(&255) || alphas.iter().any(|&a| a > 200));
            assert!(alphas.iter().any(|&a| a > 20 && a < 235));
            // Premultiplied: no colour is brighter than its alpha.
            assert!(pixels.iter().all(|p| (0..3).all(|i| p >> (8 * i) & 255 <= (p >> 24) + 1)));
        }
    }
}
