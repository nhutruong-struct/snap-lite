//! Pictures that go to the screen and come from it, through memory that both share where that is possible.

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::ptr::null_mut;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::pixels::Bitmap;
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};

use super::x;

/// Memory with a file behind it, which can be given to another program.
struct Mapped {
    start: *mut libc::c_void,
    length: usize,
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: nobody uses it any more.
        unsafe { libc::munmap(self.start, self.length) };
    }
}

fn map(length: usize) -> Option<(Mapped, OwnedFd)> {
    // SAFETY: the file is as long as the memory, and closed when it is not needed.
    unsafe {
        let file = libc::memfd_create(c"snaplite".as_ptr(), libc::MFD_CLOEXEC);
        let file = (file >= 0).then(|| OwnedFd::from_raw_fd(file))?;
        if libc::ftruncate(file.as_raw_fd(), length as libc::off_t) != 0 {
            return None;
        }
        let start = libc::mmap(null_mut(), length, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, file.as_raw_fd(), 0);
        (start != libc::MAP_FAILED).then(|| (Mapped { start, length }, file))
    }
}

pub struct Picture {
    pub bitmap: Bitmap,
    /// What the screen calls the memory.
    shared: Option<u32>,
    depth: u8,
}

impl Picture {
    pub fn new(width: i32, height: i32) -> Self {
        Self::with_depth(width, height, x().depth)
    }

    /// One that the screen has no part in.
    pub fn private(width: i32, height: i32) -> Self {
        Self { bitmap: Bitmap::new(width, height), shared: None, depth: 24 }
    }

    /// For a window that is see-through in places: the pixels have premultiplied alpha.
    pub fn transparent(width: i32, height: i32) -> Self {
        Self::with_depth(width, height, 32)
    }

    fn with_depth(width: i32, height: i32, depth: u8) -> Self {
        let shared = || {
            let x = x();
            if !x.shares_memory || width <= 0 || height <= 0 {
                return None;
            }
            let (memory, file) = map(width as usize * height as usize * 4)?;
            let id = x.conn.generate_id().ok()?;
            x.conn.shm_attach_fd(id, file, false).ok()?.check().ok()?;
            let start = memory.start.cast();
            // SAFETY: the memory is that large and lives as long as the picture. The screen uses it only during the calls below.
            Some(Self { bitmap: unsafe { Bitmap::from_system(start, width, height, Box::new(memory)) }, shared: Some(id), depth })
        };
        shared().unwrap_or_else(|| Self { bitmap: Bitmap::new(width, height), shared: None, depth })
    }

    /// Copies the top left part of it to an area of a window. The picture may be changed again when this returns.
    pub fn show(&self, window: u32, to: Rect) {
        self.show_part(window, Point::default(), to);
    }

    pub fn show_part(&self, window: u32, from: Point, to: Rect) {
        let to = Rect::from_size(to.l, to.t, to.width().min(self.bitmap.width() - from.x), to.height().min(self.bitmap.height() - from.y));
        if to.is_empty() {
            return;
        }
        let (x, z) = (x(), u8::from(ImageFormat::Z_PIXMAP));
        let (w, h, gc) = (to.width() as u16, to.height() as u16, x.gc(window, self.depth));
        let Some(shared) = self.shared else {
            // In pieces as large as the connection takes.
            let rows = (x.conn.maximum_request_bytes() - 64) / (w as usize * 4);
            for y in (0..to.height()).step_by(rows.max(1)) {
                let count = (rows as i32).min(to.height() - y);
                let bytes: Vec<u8> =
                    (y..y + count).flat_map(|y| self.bitmap.row(from.x, from.y + y, to.width())).flat_map(|p| p.to_le_bytes()).collect();
                let at = (to.l as i16, (to.t + y) as i16);
                let _ = x.conn.put_image(ImageFormat::Z_PIXMAP, window, gc, w, count as u16, at.0, at.1, 0, self.depth, &bytes);
            }
            return x.flush();
        };
        let (all_w, all_h) = (self.bitmap.width() as u16, self.bitmap.height() as u16);
        let (from_x, from_y, to_x, to_y) = (from.x as u16, from.y as u16, to.l as i16, to.t as i16);
        let _ = x.conn.shm_put_image(window, gc, all_w, all_h, from_x, from_y, w, h, to_x, to_y, self.depth, z, false, shared, 0);
        x.sync(); // it is still read until then
    }

    /// Fills the picture with what a window shows from a point on. Returns whether that was possible.
    pub fn take(&mut self, window: u32, from: Point) -> bool {
        let (w, h) = (self.bitmap.width() as u16, self.bitmap.height() as u16);
        let (x, at) = (x(), (from.x as i16, from.y as i16));
        if let Some(shared) = self.shared {
            let z = u8::from(ImageFormat::Z_PIXMAP);
            let reply = x.conn.shm_get_image(window, at.0, at.1, w, h, !0, z, shared, 0);
            return reply.is_ok_and(|r| r.reply().is_ok());
        }
        let reply = x.conn.get_image(ImageFormat::Z_PIXMAP, window, at.0, at.1, w, h, !0).ok().and_then(|r| r.reply().ok());
        let Some(image) = reply.filter(|i| i.data.len() == self.bitmap.len() * 4) else { return false };
        for (to, from) in self.bitmap.iter_mut().zip(image.data.as_chunks().0) {
            *to = u32::from_le_bytes(*from);
        }
        true
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        if let Some(shared) = self.shared {
            let _ = x().conn.shm_detach(shared);
        }
    }
}
