//! Pictures as files: their names, and writing them.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use snaplite_core::app::settings::ImageFormat;
use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;
use snaplite_core::stamp::Moment;

/// A copy of part of a capture with 24 bits per pixel, so that it can be encoded after the capture is gone.
pub struct Picture {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
    /// How many pixels an inch has, where that says how large other apps show it.
    dpi: Option<u16>,
}

impl Picture {
    pub fn new(source: &Bitmap, area: Rect) -> Self {
        let (width, height) = (area.width() as usize, area.height() as usize);
        let mut rgb = vec![0; width * height * 3];
        for (y, row) in (area.t..area.b).zip(rgb.chunks_exact_mut(width.max(1) * 3)) {
            for (to, pixel) in row.as_chunks_mut().0.iter_mut().zip(source.row(area.l, y, area.width())) {
                let [b, g, r, _] = pixel.to_le_bytes();
                *to = [r, g, b];
            }
        }
        Self { width: width as u32, height: height as u32, rgb, dpi: None }
    }

    /// On a Mac a picture of a display with two pixels for each point is to be shown at half its size.
    #[cfg(any(target_os = "macos", test))]
    pub fn with_scale(self, scale: f32) -> Self {
        Self { dpi: (scale > 1.0).then(|| (72.0 * scale).round() as u16), ..self }
    }
}

/// With the dot.
pub fn extension(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => ".png",
        ImageFormat::Jpg => ".jpg",
    }
}

/// What the name of a file says it is.
pub fn format_of(path: &Path, otherwise: ImageFormat) -> ImageFormat {
    let extension = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    match extension.as_deref() {
        Some("jpg" | "jpeg") => ImageFormat::Jpg,
        Some("png") => ImageFormat::Png,
        _ => otherwise,
    }
}

/// A file name in a folder that does not exist yet and was not returned before: a second capture in the same second must not
/// use one that is still being written. `extension` has the dot.
pub fn new_file_path(folder: &Path, extension: &str, time: Moment) -> PathBuf {
    static USED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
    let mut used = USED.lock().unwrap_or_else(|e| e.into_inner());
    let used = used.get_or_insert_default();
    let stem = format!("SnapLite_{}", time.file_name());
    let mut path = folder.join(format!("{stem}{extension}"));
    for i in 2.. {
        if !path.exists() && !used.contains(&path) {
            break;
        }
        path = folder.join(format!("{stem}_{i}{extension}"));
    }
    used.insert(path.clone());
    path
}

/// Writes to a temporary file first, so that a failure never leaves half a picture or damages one that is there.
pub fn save(picture: &Picture, path: &Path, format: ImageFormat, jpeg_quality: i32) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut temporary = OsString::from(path);
    temporary.push(".tmp");
    let written = write(picture, Path::new(&temporary), format, jpeg_quality).and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

fn write(picture: &Picture, path: &Path, format: ImageFormat, jpeg_quality: i32) -> io::Result<()> {
    let mut file = BufWriter::with_capacity(1 << 16, File::create(path)?);
    encode(picture, &mut file, format, jpeg_quality)?;
    file.flush()
}

pub fn encode(picture: &Picture, to: &mut impl Write, format: ImageFormat, jpeg_quality: i32) -> io::Result<()> {
    match format {
        ImageFormat::Png => {
            let mut encoder = png::Encoder::new(to, picture.width, picture.height);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            // Several times as fast as GDI+, for files of about the same size: 27 instead of 190 ms for windows full of text on a
            // 4K screen, 49 instead of 234 ms for pictures. Higher levels and trying out filters hardly make them smaller.
            encoder.set_deflate_compression(png::DeflateCompression::Level(5));
            encoder.set_filter(png::Filter::Paeth);
            if let Some(dpi) = picture.dpi {
                let per_meter = (dpi as f64 / 0.0254).round() as u32;
                encoder.set_pixel_dims(Some(png::PixelDimensions { xppu: per_meter, yppu: per_meter, unit: png::Unit::Meter }));
            }
            let mut writer = encoder.write_header()?;
            writer.write_image_data(&picture.rgb)?;
            writer.finish()?;
        }
        ImageFormat::Jpg => {
            let too_large = |_| io::Error::new(io::ErrorKind::InvalidInput, "a JPG has at most 65535 × 65535 pixels");
            let (width, height) = (picture.width.try_into().map_err(too_large)?, picture.height.try_into().map_err(too_large)?);
            let mut encoder = jpeg_encoder::Encoder::new(to, jpeg_quality as u8);
            encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2); // a JPG is chosen to be small
            if let Some(dpi) = picture.dpi {
                encoder.set_density(jpeg_encoder::PixelDensity::dpi(dpi));
            }
            encoder.encode(&picture.rgb, width, height, jpeg_encoder::ColorType::Rgb).map_err(io::Error::other)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIME: Moment = Moment { year: 2026, month: 12, day: 24, hour: 9, minute: 5, second: 7 };

    fn picture() -> Bitmap {
        let mut b = Bitmap::new(64, 48);
        b.iter_mut().enumerate().for_each(|(i, p)| *p = 0xAB00_0000 | ((i as u32 * 40_503) & 0x00FF_FFFF));
        b
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("snaplite-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn a_picture_says_how_large_it_was_on_the_screen() {
        let image = Bitmap::new(4, 4);
        let encoded = |scale, format| {
            let mut bytes = Vec::new();
            encode(&Picture::new(&image, image.bounds()).with_scale(scale), &mut bytes, format, 90).unwrap();
            bytes
        };
        let per_meter = |scale| {
            let bytes = encoded(scale, ImageFormat::Png);
            png::Decoder::new(std::io::Cursor::new(bytes)).read_info().unwrap().info().pixel_dims.map(|d| (d.xppu, d.yppu))
        };
        assert_eq!(per_meter(1.0), None);
        assert_eq!(per_meter(2.0), Some((5669, 5669))); // 144 for each inch
        // The unit, and then the numbers for both directions.
        assert_eq!(encoded(2.0, ImageFormat::Jpg)[13..18], [1, 0, 144, 0, 144]);
    }

    #[test]
    fn a_saved_png_has_exactly_the_pixels_of_the_area() {
        let (bitmap, area) = (picture(), Rect::new(5, 7, 44, 40));
        let folder = folder("png");
        let path = new_file_path(&folder, ".png", TIME);
        save(&Picture::new(&bitmap, area), &path, ImageFormat::Png, 90).unwrap();
        let mut reader = png::Decoder::new(io::BufReader::new(File::open(&path).unwrap())).read_info().unwrap();
        let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut rgb).unwrap();
        assert_eq!((info.width, info.height), (39, 33));
        for (i, pixel) in rgb.as_chunks::<3>().0.iter().enumerate() {
            let p = bitmap.at(snaplite_core::geometry::Point::new(5 + i as i32 % 39, 7 + i as i32 / 39));
            assert_eq!(pixel, &p.to_be_bytes()[1..]);
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1); // nothing temporary is left
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_saved_jpg_is_one_and_the_quality_changes_its_size() {
        let folder = folder("jpg");
        let sizes = [30, 95].map(|quality| {
            let path = new_file_path(&folder, ".jpg", TIME);
            save(&Picture::new(&picture(), Rect::new(0, 0, 64, 48)), &path, ImageFormat::Jpg, quality).unwrap();
            let bytes = fs::read(&path).unwrap();
            assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]) && bytes.ends_with(&[0xFF, 0xD9]));
            bytes.len()
        });
        assert!(sizes[0] < sizes[1]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn captures_in_the_same_second_get_different_names() {
        let folder = folder("names");
        let names = [0, 1, 2].map(|_| new_file_path(&folder, ".png", TIME).file_name().unwrap().to_owned());
        assert_eq!(names, ["SnapLite_2026-12-24_09-05-07.png", "SnapLite_2026-12-24_09-05-07_2.png", "SnapLite_2026-12-24_09-05-07_3.png"]);
        assert_eq!(new_file_path(&folder, ".jpg", TIME).extension().unwrap(), "jpg");
    }

    #[test]
    fn the_name_of_a_file_decides_its_format() {
        for (name, expected) in
            [("a.PNG", ImageFormat::Png), ("a.jpeg", ImageFormat::Jpg), ("a.b.jpg", ImageFormat::Jpg), ("a", ImageFormat::Jpg)]
        {
            assert_eq!(format_of(Path::new(name), ImageFormat::Jpg), expected);
        }
    }

    #[test]
    fn a_failed_save_leaves_no_file_behind() {
        let folder = folder("fail");
        fs::create_dir_all(folder.join("taken.png")).unwrap(); // a folder where the file would go
        assert!(save(&Picture::new(&picture(), Rect::new(0, 0, 9, 9)), &folder.join("taken.png"), ImageFormat::Png, 90).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }
}
