//! Pictures that GDI can draw into and copy from.

use std::ffi::c_void;
use std::ptr::{self, null_mut};

use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HBITMAP,
    HDC, SRCCOPY, SelectObject,
};

struct Handles {
    dc: HDC,
    picture: HBITMAP,
}

impl Drop for Handles {
    fn drop(&mut self) {
        // SAFETY: both were created in `Dib::new` and are used by nobody else. Without the context, nothing has the picture.
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.picture.into());
        }
    }
}

pub struct Dib {
    pub bitmap: Bitmap,
    dc: HDC,
}

/// A picture of `width * height` pixels, top row first, and where they are.
fn create(width: i32, height: i32) -> Option<(HBITMAP, *mut u32)> {
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height, // top row first
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
    let mut bits: *mut c_void = null_mut();
    let picture = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    Some((picture, bits.cast()))
}

/// A picture for Windows, such as that of an icon. The caller deletes it.
pub fn bitmap_of(width: i32, height: i32, pixels: &[u32]) -> Option<HBITMAP> {
    assert_eq!(pixels.len(), width as usize * height as usize);
    let (picture, bits) = create(width, height)?;
    if !bits.is_null() {
        // SAFETY: there are as many pixels as asked for.
        unsafe { ptr::copy_nonoverlapping(pixels.as_ptr(), bits, pixels.len()) };
    }
    Some(picture)
}

impl Dib {
    /// A black one, or `None` when there is no memory for it.
    pub fn new(width: i32, height: i32) -> Option<Self> {
        let (picture, bits) = create(width, height)?;
        // SAFETY: the pixels live as long as the handles.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let handles = Handles { dc, picture };
            if bits.is_null() || dc.is_invalid() {
                return None;
            }
            SelectObject(dc, picture.into());
            Some(Self { bitmap: Bitmap::from_system(bits, width, height, Box::new(handles)), dc })
        }
    }

    pub fn dc(&self) -> HDC {
        self.dc
    }

    /// Shows as much of the picture as fits, from its top left on.
    pub fn copy_to(&self, dc: HDC, to: Rect) {
        // SAFETY: the context of the picture lives as long as this.
        unsafe {
            let _ = BitBlt(dc, to.l, to.t, to.width(), to.height(), Some(self.dc), 0, 0, SRCCOPY);
        }
    }

    /// Waits until GDI has drawn everything, so that the pixels can be read or written.
    pub fn finish(&self) {
        let _ = unsafe { GdiFlush() };
    }
}
