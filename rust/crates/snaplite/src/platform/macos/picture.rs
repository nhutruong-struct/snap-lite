//! Pictures of SnapLite as those of macOS.

use std::ffi::c_void;
use std::ptr::{NonNull, null};

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use snaplite_core::pixels::Bitmap;

/// In which all colours of SnapLite are meant.
pub fn color_space() -> Option<CFRetained<CGColorSpace>> {
    // SAFETY: the name is one of the system.
    unsafe { CGColorSpace::with_name(Some(kCGColorSpaceSRGB)) }
}

/// Takes the picture over, because macOS may still read it long after it was drawn. `with_alpha` says whether the pixels have
/// premultiplied alpha; else the top byte means nothing.
pub fn image_of(bitmap: Bitmap, with_alpha: bool) -> Option<CFRetained<CGImage>> {
    unsafe extern "C-unwind" fn release(owner: *mut c_void, _: NonNull<c_void>, _: usize) {
        // SAFETY: it comes from `into_raw` below, and macOS calls this once.
        drop(unsafe { Box::from_raw(owner.cast::<Bitmap>()) });
    }
    let (width, height) = (bitmap.width() as usize, bitmap.height() as usize);
    let owner = Box::into_raw(Box::new(bitmap));
    let alpha = if with_alpha { CGImageAlphaInfo::PremultipliedFirst } else { CGImageAlphaInfo::NoneSkipFirst };
    let about = CGBitmapInfo(CGImageByteOrderInfo::Order32Little.0 | alpha.0);
    // SAFETY: the pixels stay where they are until `release` is called.
    unsafe {
        let pixels: &[u32] = &*owner;
        let provider = CGDataProvider::with_data(owner.cast(), pixels.as_ptr().cast(), size_of_val(pixels), Some(release));
        let space = color_space();
        CGImage::new(
            width,
            height,
            8,
            32,
            width * 4,
            space.as_deref(),
            about,
            provider.as_deref(),
            null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}
