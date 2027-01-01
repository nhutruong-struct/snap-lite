//! Pictures as files: their names, and writing them.

use std::borrow::Cow;
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use snaplite_core::app::settings::ImageFormat;
use snaplite_core::corners::Cutout;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::pixels::Bitmap;
use snaplite_core::stamp::Moment;

/// A copy of part of a capture with 24 bits per pixel, so that it can be encoded after the capture is gone.
pub struct Picture {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
    /// The pixels that are not opaque, by their number, with alpha: outside the round corners of a window. `rgb` has what the screen
    /// showed there, for kinds of files without alpha.
    clear: Vec<(usize, [u8; 4])>,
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
        Self { width: width as u32, height: height as u32, rgb, clear: Vec::new(), dpi: None }
    }

    /// `source` and `area` are those of the picture.
    #[cfg_attr(all(target_os = "linux", not(test)), expect(dead_code, reason = "apps draw their corners themselves there"))]
    pub fn with_cutout(self, cutout: &Cutout, source: &Bitmap, area: Rect) -> Self {
        let number = |p: Point| (p.y - area.t) as usize * area.width() as usize + (p.x - area.l) as usize;
        let clear = cutout.pixels(source).filter(|(p, _)| area.contains(*p)).map(|(p, color)| {
            let [b, g, r, a] = color.to_le_bytes();
            (number(p), [r, g, b, a])
        });
        Self { clear: clear.collect(), ..self }
    }

    /// Red, green, blue and alpha of each pixel.
    fn rgba(&self) -> Vec<u8> {
        let mut all = vec![255; self.rgb.len() / 3 * 4];
        let pixels = all.as_chunks_mut::<4>().0;
        for (to, rgb) in pixels.iter_mut().zip(self.rgb.as_chunks::<3>().0) {
            to[..3].copy_from_slice(rgb);
        }
        for &(i, pixel) in &self.clear {
            pixels[i] = pixel;
        }
        all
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
            if picture.width == 0 || picture.height == 0 {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "a picture has at least one pixel"));
            }
            let with_alpha;
            let layout = if picture.clear.is_empty() {
                Layout::of::<3>(&picture.rgb, picture.width as usize)
            } else {
                with_alpha = picture.rgba();
                Layout::of::<4>(&with_alpha, picture.width as usize)
            };
            let filter = layout.filter(picture.width);
            layout.write(to, picture.width, &layout.data, filter, DEFLATE_LEVEL, picture.dpi)?;
        }
        ImageFormat::Jpg => {
            let too_large = |_| io::Error::new(io::ErrorKind::InvalidInput, "a JPG has at most 65535 × 65535 pixels");
            let (width, height) = (picture.width.try_into().map_err(too_large)?, picture.height.try_into().map_err(too_large)?);
            let mut encoder = jpeg_encoder::Encoder::new(to, jpeg_quality as u8);
            encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2); // a JPG is chosen to be small
            // The same pixels in 2 to 7% fewer bytes (half as many for flat colours), for a third more time: a few ms for a window.
            encoder.set_optimized_huffman_tables(true);
            if let Some(dpi) = picture.dpi {
                encoder.set_density(jpeg_encoder::PixelDensity::dpi(dpi));
            }
            encoder.encode(&picture.rgb, width, height, jpeg_encoder::ColorType::Rgb).map_err(io::Error::other)?;
        }
    }
    Ok(())
}

/// A PNG with alpha for the clipboard, while the user waits: a window of 4034 × 1903 pixels like a photo takes about 70 ms to compress
/// instead of 770. It gets larger for that: by a sixth here, by 40 % for a screen with text and flat colours.
#[cfg(any(windows, test))]
pub fn encode_quickly(picture: &Picture) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_deflate_compression(png::DeflateCompression::FdeflateUltraFast);
    encoder.set_filter(png::Filter::Paeth);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&picture.rgba())?;
    writer.finish()?;
    Ok(bytes)
}

/// Level 5 of `zlib-rs`: the next ones take twice the time for a percent or two.
const DEFLATE_LEVEL: u8 = 5;

/// How a picture is written: a palette, grey or colours, and the bytes of its rows in that form.
struct Layout<'a> {
    color: png::ColorType,
    depth: png::BitDepth,
    palette: Option<Vec<u8>>,
    /// The alpha of the first colours of the palette; the others are opaque.
    alphas: Vec<u8>,
    /// Bytes of a row, with the bits of the numbers of colours packed into them.
    row_bytes: usize,
    /// Bytes from a pixel to the one before it.
    step: usize,
    data: Cow<'a, [u8]>,
}

impl<'a> Layout<'a> {
    /// A palette of as few bits as the colours need when there are at most 256 of them, 8 bit grey when they are all grey,
    /// colours otherwise. Always the same pixels. Each has `N` bytes: red, green and blue, and alpha if there is a fourth.
    fn of<const N: usize>(pixels: &'a [u8], width: usize) -> Self {
        let Some((colours, numbers)) = palette::<N>(pixels) else {
            return Self {
                color: if N == 4 { png::ColorType::Rgba } else { png::ColorType::Rgb },
                depth: png::BitDepth::Eight,
                palette: None,
                alphas: Vec::new(),
                row_bytes: width * N,
                step: N,
                data: pixels.into(),
            };
        };
        if N == 3 && colours.len() > 16 && colours.iter().all(|c| c[0] == c[1] && c[1] == c[2]) {
            let data: Vec<u8> = numbers.iter().map(|&n| colours[n as usize][0]).collect();
            return Self {
                color: png::ColorType::Grayscale,
                depth: png::BitDepth::Eight,
                palette: None,
                alphas: Vec::new(),
                row_bytes: width,
                step: 1,
                data: data.into(),
            };
        }
        let (bits, depth) = match colours.len() {
            0..=2 => (1, png::BitDepth::One),
            3..=4 => (2, png::BitDepth::Two),
            5..=16 => (4, png::BitDepth::Four),
            _ => (8, png::BitDepth::Eight),
        };
        let per_byte = 8 / bits;
        let row_bytes = width.div_ceil(per_byte);
        let data = if bits == 8 {
            numbers
        } else {
            let mut packed = vec![0; row_bytes * (numbers.len() / width)];
            for (row, to) in numbers.chunks_exact(width).zip(packed.chunks_exact_mut(row_bytes)) {
                for (x, &number) in row.iter().enumerate() {
                    to[x / per_byte] |= number << (8 - bits * (x % per_byte + 1));
                }
            }
            packed
        };
        let mut alphas: Vec<u8> = colours.iter().map(|c| c.get(3).copied().unwrap_or(255)).collect();
        alphas.truncate(alphas.iter().rposition(|&a| a < 255).map_or(0, |last| last + 1));
        let palette = Some(colours.iter().flat_map(|c| [c[0], c[1], c[2]]).collect());
        Self { color: png::ColorType::Indexed, depth, palette, alphas, row_bytes, step: 1, data: data.into() }
    }

    fn write(&self, to: &mut impl Write, width: u32, rows: &[u8], filter: png::Filter, level: u8, dpi: Option<u16>) -> io::Result<()> {
        let mut encoder = png::Encoder::new(to, width, (rows.len() / self.row_bytes) as u32);
        encoder.set_color(self.color);
        encoder.set_depth(self.depth);
        if let Some(palette) = &self.palette {
            encoder.set_palette(palette.as_slice());
        }
        if !self.alphas.is_empty() {
            encoder.set_trns(self.alphas.as_slice());
        }
        encoder.set_deflate_compression(png::DeflateCompression::Level(level));
        encoder.set_filter(filter);
        if let Some(dpi) = dpi {
            let per_meter = (dpi as f64 / 0.0254).round() as u32;
            encoder.set_pixel_dims(Some(png::PixelDimensions { xppu: per_meter, yppu: per_meter, unit: png::Unit::Meter }));
        }
        let mut writer = encoder.write_header()?;
        writer.write_image_data(rows)?;
        writer.finish()?;
        Ok(())
    }

    /// Text and flat colours are smaller without a filter: a row is then the same bytes as the one before, which the compressor
    /// finds better than their differences. Photos need Paeth. Pictures with many equal neighbours, which is what both have in
    /// common, are told apart by compressing a few strips of rows both ways at the fastest level; everything else, including a
    /// mix of both, takes no time for it and keeps Paeth.
    fn filter(&self, width: u32) -> png::Filter {
        const STRIP: usize = 16;
        const STRIPS: usize = 8;
        const FLAT: f64 = 0.8;
        let rows = self.data.len() / self.row_bytes;
        let (mut same, mut all) = (0, 0);
        for row in self.data.chunks_exact(self.row_bytes).step_by(8) {
            same += row.iter().zip(&row[self.step..]).filter(|(a, b)| a == b).count();
            all += row.len() - self.step;
        }
        if (same as f64) < all as f64 * FLAT {
            return png::Filter::Paeth;
        }
        let strips = (rows / STRIP).clamp(1, STRIPS);
        let size = |filter| {
            let mut counted = Count(0);
            for i in 0..strips {
                let y = if strips == 1 { 0 } else { (rows - STRIP) * i / (strips - 1) };
                let end = (y + STRIP).min(rows);
                let _ = self.write(&mut counted, width, &self.data[y * self.row_bytes..end * self.row_bytes], filter, 1, None);
            }
            counted.0
        };
        if size(png::Filter::NoFilter) <= size(png::Filter::Paeth) { png::Filter::NoFilter } else { png::Filter::Paeth }
    }
}

/// The colours of the pixels in the order they come, and which of them each pixel has; none if there are more than 256.
fn palette<const N: usize>(pixels: &[u8]) -> Option<(Vec<[u8; N]>, Vec<u8>)> {
    // A table of 1024 places for at most 256 colours. A colour is kept with a bit set above it, so that 0 is a free place.
    let mut keys = [0u64; 1024];
    let mut numbers = [0u8; 1024];
    let mut colours = Vec::new();
    let mut each = Vec::with_capacity(pixels.len() / N);
    let (mut last, mut last_number) = (0, 0);
    for pixel in pixels.as_chunks::<N>().0 {
        let color = pixel.iter().fold(0, |all, &byte| all << 8 | byte as u32);
        let key = 1 << 32 | color as u64;
        if key != last {
            let mut place = (color.wrapping_mul(0x9E37_79B1) >> 22) as usize;
            while keys[place] != key {
                if keys[place] != 0 {
                    place = (place + 1) & 1023;
                } else if colours.len() == 256 {
                    return None;
                } else {
                    (keys[place], numbers[place]) = (key, colours.len() as u8);
                    colours.push(*pixel);
                }
            }
            (last, last_number) = (key, numbers[place]);
        }
        each.push(last_number);
    }
    Some((colours, each))
}

/// Counts bytes instead of keeping them.
struct Count(usize);

impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use snaplite_core::corners::Corners;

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

    /// A picture of `width` × `height` made of the colours that `colour` gives for each place.
    fn made(width: i32, height: i32, colour: impl Fn(i32, i32) -> [u8; 3]) -> Picture {
        let mut bitmap = Bitmap::new(width, height);
        for (i, pixel) in bitmap.iter_mut().enumerate() {
            let [r, g, b] = colour(i as i32 % width, i as i32 / width);
            *pixel = u32::from_be_bytes([0xFF, r, g, b]);
        }
        Picture::new(&bitmap, bitmap.bounds())
    }

    /// The type and depth that a PNG was written with, after checking that a decoder gives all the pixels back.
    fn round_trip(picture: &Picture) -> (png::ColorType, png::BitDepth, usize) {
        let mut bytes = Vec::new();
        encode(picture, &mut bytes, ImageFormat::Png, 100).unwrap();
        let mut decoder = png::Decoder::new(io::Cursor::new(&bytes));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info().unwrap();
        let (color, depth) = {
            let info = reader.info();
            (info.color_type, info.bit_depth)
        };
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let frame = reader.next_frame(&mut pixels).unwrap();
        assert_eq!((frame.width, frame.height), (picture.width, picture.height));
        let rgb: Vec<u8> = match frame.color_type {
            png::ColorType::Rgb => pixels[..frame.buffer_size()].to_vec(),
            png::ColorType::Grayscale => pixels[..frame.buffer_size()].iter().flat_map(|&g| [g; 3]).collect(),
            other => panic!("{other:?} is not what a decoder gives for a picture without alpha"),
        };
        assert!(rgb == picture.rgb, "{color:?} {depth:?} is not the picture");
        (color, depth, bytes.len())
    }

    #[test]
    fn every_kind_of_png_has_the_pixels_of_the_picture() {
        use png::{BitDepth::*, ColorType::*};
        // Widths that are not a multiple of the pixels in a byte, to see that rows are packed one by one.
        let two = made(37, 29, |x, y| if (x * 3 + y) % 5 < 2 { [255, 255, 255] } else { [10, 20, 200] });
        let four = made(37, 29, |x, y| [[0, 0, 0], [255, 0, 0], [0, 255, 0], [0, 0, 255]][((x + 2 * y) % 4) as usize]);
        let sixteen = made(37, 29, |x, _| [(x % 16) as u8 * 16, 0, 7]);
        let many = made(61, 29, |x, y| [(x * 4) as u8, (y % 4) as u8 * 60, 99]); // 244 colours, none of them grey
        let grey = made(61, 29, |x, y| [(x * 3 + y * 7) as u8; 3]);
        let few_greys = made(37, 29, |x, _| [[0; 3], [255; 3], [128; 3]][(x % 3) as usize]);
        let colours = made(97, 83, |x, y| [(x * x + y) as u8, ((x * 7) ^ (y * 3)) as u8, (x + y * y) as u8]);
        let one = made(1, 1, |_, _| [1, 2, 3]);
        assert_eq!(round_trip(&one).0, Indexed);
        assert_eq!(round_trip(&two).0, Indexed);
        assert_eq!(round_trip(&two).1, One);
        assert_eq!(round_trip(&four).1, Two);
        assert_eq!(round_trip(&sixteen).1, Four);
        assert_eq!(round_trip(&few_greys).1, Two);
        assert_eq!((round_trip(&many).0, round_trip(&many).1), (Indexed, Eight));
        assert_eq!((round_trip(&grey).0, round_trip(&grey).1), (Grayscale, Eight));
        assert_eq!((round_trip(&colours).0, round_trip(&colours).1), (Rgb, Eight));
    }

    #[test]
    fn a_window_with_round_corners_is_transparent_outside_them_only_as_a_png() {
        let flat = |_, _| 0x0010_2030;
        let many = |x: i32, y: i32| u32::from_be_bytes([0, (x * 5 + y * 3) as u8, (y * 7) as u8, 9]);
        let kinds: [(&dyn Fn(i32, i32) -> u32, _); 2] = [(&flat, png::ColorType::Indexed), (&many, png::ColorType::Rgba)];
        for (colour, kind) in kinds {
            let mut image = Bitmap::new(120, 90);
            image.iter_mut().enumerate().for_each(|(i, p)| *p = colour(i as i32 % 120, i as i32 / 120));
            let area = Rect::new(10, 5, 110, 85);
            let cutout = Corners::round(area, 9.0).cut(&image, area);
            let picture = Picture::new(&image, area).with_cutout(&cutout, &image, area);
            let mut bytes = Vec::new();
            encode(&picture, &mut bytes, ImageFormat::Png, 100).unwrap();
            let mut decoder = png::Decoder::new(io::Cursor::new(&bytes));
            decoder.set_transformations(png::Transformations::ALPHA);
            let mut reader = decoder.read_info().unwrap();
            assert_eq!(reader.info().color_type, kind);
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            reader.next_frame(&mut pixels).unwrap();
            let clear: std::collections::HashMap<_, _> = cutout.pixels(&image).collect();
            for (i, &[r, g, b, a]) in pixels.as_chunks::<4>().0.iter().enumerate() {
                let p = Point::new(i as i32 % 100 + area.l, i as i32 / 100 + area.t);
                let expected = clear.get(&p).copied().unwrap_or(image.at(p) | 0xFF00_0000);
                assert_eq!(u32::from_be_bytes([a, r, g, b]), expected, "{p:?}");
            }
            assert_eq!((pixels[3], pixels[(40 * 100 + 50) * 4 + 3]), (0, 255));
            // The quick one for the clipboard has the same pixels.
            let quick = encode_quickly(&picture).unwrap();
            let mut reader = png::Decoder::new(io::Cursor::new(&quick)).read_info().unwrap();
            let mut same = vec![0; reader.output_buffer_size().unwrap()];
            reader.next_frame(&mut same).unwrap();
            assert!(same == pixels);
            // A JPG shows what the screen showed.
            let mut jpg = [Vec::new(), Vec::new()];
            encode(&picture, &mut jpg[0], ImageFormat::Jpg, 90).unwrap();
            encode(&Picture::new(&image, area), &mut jpg[1], ImageFormat::Jpg, 90).unwrap();
            assert!(jpg[0] == jpg[1]);
        }
    }

    #[test]
    fn the_filter_that_a_picture_gets_does_not_change_its_pixels() {
        // Text on a flat colour: runs of equal bytes, so that the strips are tried; and a photo, which is not.
        let text = made(700, 400, |x, y| if (x / 3 + y / 9) % 7 == 0 && x % 11 < 6 { [(x % 90) as u8, 20, 30] } else { [250, 250, 250] });
        let photo = made(300, 200, |x, y| [(x * 5 + y * 3 + (x * y) % 17) as u8, (x * 2 + y * 7) as u8, (x * y / 3) as u8]);
        let sizes = [&text, &photo].map(|p| round_trip(p).2);
        assert!(sizes[0] < text.rgb.len() / 20, "{sizes:?}");
        // A palette of a few colours gets the same.
        let flat = made(700, 400, |x, y| if (x / 50 + y / 40) % 2 == 0 { [255, 255, 255] } else { [0, 120, 215] });
        assert_eq!(round_trip(&flat).0, png::ColorType::Indexed);
    }

    #[test]
    fn a_picture_without_pixels_is_an_error() {
        let picture = Picture { width: 0, height: 5, rgb: Vec::new(), clear: Vec::new(), dpi: None };
        assert!(encode(&picture, &mut Vec::new(), ImageFormat::Png, 90).is_err());
    }

    #[test]
    fn a_palette_picture_says_how_large_it_was_too() {
        let image = Bitmap::new(4, 4); // one colour
        let mut bytes = Vec::new();
        encode(&Picture::new(&image, image.bounds()).with_scale(2.0), &mut bytes, ImageFormat::Png, 90).unwrap();
        let reader = png::Decoder::new(io::Cursor::new(bytes)).read_info().unwrap();
        assert_eq!(reader.info().color_type, png::ColorType::Indexed);
        assert_eq!(reader.info().pixel_dims.map(|d| (d.xppu, d.yppu)), Some((5669, 5669)));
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
