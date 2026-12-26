//! Pictures and texts on the clipboard.
//!
//! What goes there is made ready first and handed over in a second step. The second one may let messages from other programs
//! in, and those may need what the first one had borrowed.

use std::ptr;
use std::thread;
use std::time::Duration;

use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};

const PICTURE: u32 = 8; // CF_DIB; Windows derives the other kinds of picture from it
const TEXT: u32 = 13; // CF_UNICODETEXT

/// Something that is ready for the clipboard.
pub struct Content {
    format: u32,
    memory: HGLOBAL,
}

impl Drop for Content {
    fn drop(&mut self) {
        // SAFETY: the clipboard has not taken it.
        let _ = unsafe { GlobalFree(Some(self.memory)) };
    }
}

impl Content {
    fn new(format: u32, bytes: usize, fill: impl FnOnce(*mut u8)) -> Option<Self> {
        // SAFETY: the memory is `bytes` long, and locked while it is written.
        unsafe {
            let content = Self { format, memory: GlobalAlloc(GMEM_MOVEABLE, bytes).ok()? };
            let start = GlobalLock(content.memory);
            if start.is_null() {
                return None;
            }
            fill(start.cast());
            let _ = GlobalUnlock(content.memory);
            Some(content)
        }
    }

    pub fn picture(source: &Bitmap, area: Rect) -> Option<Self> {
        let (w, h) = (area.width() as usize, area.height() as usize);
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: area.width(),
            biHeight: area.height(), // bottom row first, as every program expects it
            biPlanes: 1,
            biBitCount: 32,
            biSizeImage: (w * h * 4) as u32,
            ..Default::default()
        };
        Self::new(PICTURE, size_of_val(&header) + w * h * 4, |start| {
            // SAFETY: there is room for the header and all pixels, and both begin at a multiple of four.
            let pixels = unsafe {
                start.cast::<BITMAPINFOHEADER>().write(header);
                let first = start.add(size_of_val(&header)).cast::<u32>();
                ptr::write_bytes(first, 0, w * h);
                std::slice::from_raw_parts_mut(first, w * h)
            };
            for (y, row) in (area.t..area.b).rev().zip(pixels.chunks_exact_mut(w.max(1))) {
                for (to, from) in row.iter_mut().zip(source.row(area.l, y, area.width())) {
                    // Opaque: some programs take a zero alpha byte for fully transparent.
                    *to = from | 0xFF00_0000;
                }
            }
        })
    }

    pub fn text(text: &str) -> Option<Self> {
        let utf16: Vec<u16> = text.encode_utf16().chain([0]).collect();
        // SAFETY: there is room for all of it.
        Self::new(TEXT, size_of_val(&utf16[..]), |start| unsafe { ptr::copy_nonoverlapping(utf16.as_ptr(), start.cast(), utf16.len()) })
    }

    /// Returns false when another program does not let go of the clipboard.
    pub fn hand_over(self, owner: HWND) -> bool {
        // Clipboard history or Remote Desktop can hold it for a moment.
        for _ in 0..15 {
            // SAFETY: the clipboard is closed again, and owns the memory once it has taken it.
            unsafe {
                if OpenClipboard(Some(owner)).is_ok() {
                    let _ = EmptyClipboard();
                    let taken = SetClipboardData(self.format, Some(HANDLE(self.memory.0))).is_ok();
                    let _ = CloseClipboard();
                    if taken {
                        std::mem::forget(self);
                    }
                    return taken;
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        false
    }
}

pub fn read_text(owner: HWND) -> Option<String> {
    // SAFETY: the memory is only read while the clipboard is open and the memory is locked.
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let read = || {
            let memory = HGLOBAL(GetClipboardData(TEXT).ok()?.0);
            let start = GlobalLock(memory).cast::<u16>();
            if start.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
            let text = String::from_utf16_lossy(all.split(|&c| c == 0).next().unwrap_or_default());
            let _ = GlobalUnlock(memory);
            Some(text)
        };
        let text = read();
        let _ = CloseClipboard();
        text
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process::Command;

    use windows::Win32::Foundation::GENERIC_ALL;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, CreateWindowStationW, SetProcessWindowStation, SetThreadDesktop};
    use windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE;
    use windows::core::w;

    use super::super::create_window;
    use super::*;

    /// In another process with a window station of its own, because the clipboard belongs to the user.
    #[test]
    fn what_is_handed_over_arrives() {
        let test = "platform::windows::clipboard::tests::in_a_station_of_its_own";
        let run = Command::new(env::current_exe().unwrap()).args([test, "--exact", "--ignored"]).output().unwrap();
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success() && said.contains("1 passed"), "{said}");
    }

    #[test]
    #[ignore = "started by the test above"]
    fn in_a_station_of_its_own() {
        // SAFETY: this thread has no windows yet, and the process ends after the test.
        unsafe {
            let station = CreateWindowStationW(None, 0, GENERIC_ALL.0, None).unwrap();
            SetProcessWindowStation(station).unwrap();
            SetThreadDesktop(CreateDesktopW(w!("Clipboard"), None, None, Default::default(), GENERIC_ALL.0, None).unwrap()).unwrap();
        }
        let owner = create_window(w!("STATIC"), "owner", WINDOW_EX_STYLE(0), Rect::from_size(0, 0, 10, 10)).unwrap();

        let text = "#2B579A Tiếng Việt 日本語 😀";
        assert!(Content::text(text).unwrap().hand_over(owner));
        assert_eq!(read_text(owner).as_deref(), Some(text));

        let mut image = Bitmap::new(5, 4);
        image.iter_mut().zip(0x10_2030..).for_each(|(pixel, color)| *pixel = color);
        let area = Rect::new(1, 1, 4, 3);
        assert!(Content::picture(&image, area).unwrap().hand_over(owner));
        assert_eq!(read_text(owner), None, "the text is gone");
        // SAFETY: the picture was made above, so its size is known.
        let (header, pixels) = unsafe {
            OpenClipboard(Some(owner)).unwrap();
            let start = GlobalLock(HGLOBAL(GetClipboardData(PICTURE).unwrap().0)).cast::<BITMAPINFOHEADER>();
            let copy = (start.read(), std::slice::from_raw_parts(start.add(1).cast::<u32>(), 6).to_vec());
            CloseClipboard().unwrap();
            copy
        };
        assert_eq!((header.biWidth, header.biHeight, header.biBitCount), (3, 2, 32));
        let opaque = |x, y| image.row(x, y, 1)[0] | 0xFF00_0000;
        assert_eq!(pixels, [opaque(1, 2), opaque(2, 2), opaque(3, 2), opaque(1, 1), opaque(2, 1), opaque(3, 1)], "the lowest row first");
    }
}
