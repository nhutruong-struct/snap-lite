//! Pictures and texts on the clipboard.

use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG, NSPasteboardTypeString};
use objc2_foundation::{NSData, NSString};
use snaplite_core::app::settings::ImageFormat;
use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;

use crate::export::{self, Picture};

/// Something that is ready for the clipboard.
pub enum Content {
    /// As a PNG file.
    Picture(Vec<u8>),
    Text(String),
}

impl Content {
    /// `scale` is how many pixels it has for each point: other apps show it as large as it was.
    pub fn picture(source: &Bitmap, area: Rect, scale: f32) -> Option<Self> {
        let mut bytes = Vec::new();
        export::encode(&Picture::new(source, area).with_scale(scale), &mut bytes, ImageFormat::Png, 100).ok()?;
        Some(Self::Picture(bytes))
    }

    /// Returns false when the clipboard could not be taken.
    pub fn hand_over(self) -> bool {
        let board = NSPasteboard::generalPasteboard();
        board.clearContents();
        // SAFETY: the names of the kinds are those of the system.
        unsafe {
            match self {
                Self::Picture(bytes) => board.setData_forType(Some(&NSData::with_bytes(&bytes)), NSPasteboardTypePNG),
                Self::Text(text) => board.setString_forType(&NSString::from_str(&text), NSPasteboardTypeString),
            }
        }
    }
}

/// The text on the clipboard, if there is one.
pub fn read_text() -> Option<String> {
    // SAFETY: the name of the kind is that of the system.
    let text = unsafe { NSPasteboard::generalPasteboard().stringForType(NSPasteboardTypeString) }?;
    Some(text.to_string())
}
