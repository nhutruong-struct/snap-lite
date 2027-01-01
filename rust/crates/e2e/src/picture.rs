//! Pictures that SnapLite made, and whether they show what was on the screen.

use std::io::Cursor;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::pixels::Bitmap;

use crate::scene;

/// How far a channel may be off: the system converts colours to those of the display and back.
pub const EXACT: u32 = 6;
/// The same for a photograph, which is converted once more, and for a JPEG.
pub const PHOTO: u32 = 20;

pub fn from_png(file: &[u8]) -> Result<Bitmap, String> {
    let mut decoder = png::Decoder::new(Cursor::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| format!("not a PNG: {e}"))?;
    let mut bytes = vec![0; reader.output_buffer_size().ok_or("a PNG that is too large")?];
    let info = reader.next_frame(&mut bytes).map_err(|e| format!("a broken PNG: {e}"))?;
    let channels = info.color_type.samples();
    if channels < 3 {
        return Err("a PNG without colours".into());
    }
    let mut picture = Bitmap::new(info.width as i32, info.height as i32);
    for (pixel, from) in picture.iter_mut().zip(bytes.chunks_exact(channels)) {
        *pixel = u32::from_be_bytes([0xFF, from[0], from[1], from[2]]);
    }
    Ok(picture)
}

/// How opaque each pixel of a PNG file is, row by row.
pub fn alpha_of(file: &[u8]) -> Result<Vec<u8>, String> {
    let mut decoder = png::Decoder::new(Cursor::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|e| format!("not a PNG: {e}"))?;
    let mut bytes = vec![0; reader.output_buffer_size().ok_or("a PNG that is too large")?];
    let info = reader.next_frame(&mut bytes).map_err(|e| format!("a broken PNG: {e}"))?;
    let channels = info.color_type.samples();
    Ok(bytes[..info.buffer_size()].chunks_exact(channels).map(|pixel| pixel[channels - 1]).collect())
}

pub fn to_png(picture: &Bitmap) -> Result<Vec<u8>, String> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, picture.width() as u32, picture.height() as u32);
    encoder.set_color(png::ColorType::Rgb);
    let bytes: Vec<u8> = picture.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    encoder.write_header().and_then(|mut w| w.write_image_data(&bytes)).map_err(|e| e.to_string())?;
    Ok(file)
}

pub fn crop(picture: &Bitmap, part: Rect) -> Bitmap {
    let mut cut = Bitmap::new(part.width(), part.height());
    let from = (part.t..part.b).flat_map(|y| (part.l..part.r).map(move |x| Point::new(x, y)));
    cut.iter_mut().zip(from).for_each(|(to, p)| *to = picture.at(p));
    cut
}

pub fn is_near(a: u32, b: u32, most: u32) -> bool {
    [16, 8, 0].iter().all(|&shift| (a >> shift & 0xFF).abs_diff(b >> shift & 0xFF) <= most)
}

/// Whether a picture is a part of the scene, pixel for pixel, apart from the counter and what lies in `except`, also in the
/// coordinates of the scene.
pub fn expect_scene(picture: &Bitmap, part: Rect, except: &[Rect], near: u32) -> Result<(), String> {
    let size = picture.bounds();
    if (size.width(), size.height()) != (part.width(), part.height()) {
        return Err(format!("the picture has {} x {} pixels, not {} x {}", size.width(), size.height(), part.width(), part.height()));
    }
    let (mut wrong, mut first) = (0, None);
    for y in 0..size.b {
        for x in 0..size.r {
            let (at, p) = (Point::new(x, y), Point::new(x + part.l, y + part.t));
            if scene::COUNTER.contains(p) || except.iter().any(|r| r.contains(p)) {
                continue;
            }
            let (is, should) = (picture.at(at), scene::color_at(p));
            if !is_near(is, should, near) {
                wrong += 1;
                first.get_or_insert((at, is, should));
            }
        }
    }
    match first {
        None => Ok(()),
        Some((at, is, should)) => Err(format!("{wrong} pixels are wrong, the first at {},{}: {is:06X}, not {should:06X}", at.x, at.y)),
    }
}

/// How many pixels of a part of the scene are not as they were. `picture` shows `whole`, and `part` lies in it.
pub fn count_changed(picture: &Bitmap, whole: Rect, part: Rect, near: u32) -> usize {
    count(picture, whole, part, |is, p| !scene::COUNTER.contains(p) && !is_near(is, scene::color_at(p), near))
}

/// The same where the overlay shows the scene at half brightness: everywhere but in the window under the mouse, and so everywhere where
/// the system tells no app where windows are.
pub fn count_changed_dimmed(picture: &Bitmap, whole: Rect, part: Rect, near: u32) -> usize {
    count(picture, whole, part, |is, p| !scene::COUNTER.contains(p) && !is_near(is, scene::color_at(p) >> 1 & 0x7F_7F7F, near))
}

/// How many pixels of a part have a colour.
pub fn count_colored(picture: &Bitmap, whole: Rect, part: Rect, color: u32) -> usize {
    count(picture, whole, part, |is, _| is_near(is, color, 14))
}

fn count(picture: &Bitmap, whole: Rect, part: Rect, is_one: impl Fn(u32, Point) -> bool) -> usize {
    let part = part.intersect(whole);
    let all = (part.t..part.b).flat_map(|y| (part.l..part.r).map(move |x| Point::new(x, y)));
    all.filter(|&p| is_one(picture.at(Point::new(p.x - whole.l, p.y - whole.t)), p)).count()
}

/// Where the scene is in a picture that shows more than that.
pub fn find_scene(picture: &Bitmap, size: Rect) -> Option<Point> {
    // Places in many squares, away from the counter.
    let marks: Vec<Point> = (0..24).map(|i| Point::new(10 + i * 40, 150 + (i * 7 % 20) * 20)).collect();
    let bounds = picture.bounds();
    let all = (0..=bounds.b - size.height()).flat_map(|y| (0..=bounds.r - size.width()).map(move |x| Point::new(x, y)));
    let shows = |at: Point, p: Point| is_near(picture.at(Point::new(at.x + p.x, at.y + p.y)), scene::color_at(p), EXACT);
    // At its first corner too, or many places of a scene with large squares would do.
    let corners = [Point::new(0, 0), Point::new(19, 19), Point::new(20, 19), Point::new(19, 20), Point::new(size.r - 1, size.b - 1)];
    all.into_iter().find(|&at| marks.iter().chain(&corners).all(|&p| shows(at, p)))
}

/// How bright a picture is on average, from 0 to 255.
pub fn brightness(picture: &Bitmap) -> u64 {
    picture.iter().map(|p| ((p >> 16 & 0xFF) + (p >> 8 & 0xFF) + (p & 0xFF)) as u64 / 3).sum::<u64>() / picture.len().max(1) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part_of_scene(part: Rect) -> Bitmap {
        let mut whole = Bitmap::new(800, 300);
        scene::paint(&mut whole, 0);
        let mut picture = Bitmap::new(part.width(), part.height());
        for y in 0..part.height() {
            for x in 0..part.width() {
                picture[(y * part.width() + x) as usize] = whole.at(Point::new(x + part.l, y + part.t));
            }
        }
        picture
    }

    #[test]
    fn a_picture_that_is_one_pixel_off_is_noticed() {
        let part = Rect::from_size(101, 53, 300, 200);
        let picture = part_of_scene(part);
        assert_eq!(expect_scene(&picture, part, &[], EXACT), Ok(()));
        assert!(expect_scene(&picture, part.offset(1, 0), &[], EXACT).is_err());
        assert!(expect_scene(&picture, part.offset(0, -1), &[], EXACT).is_err());
        assert!(expect_scene(&picture, Rect::from_size(101, 53, 301, 200), &[], EXACT).is_err());
    }

    #[test]
    fn a_single_wrong_pixel_is_noticed_unless_it_is_expected() {
        let part = Rect::from_size(0, 120, 100, 100);
        let mut picture = part_of_scene(part);
        picture[5 * 100 + 7] ^= 0x0000_4000;
        assert!(expect_scene(&picture, part, &[], EXACT).unwrap_err().contains("1 pixels are wrong, the first at 7,5"));
        assert_eq!(expect_scene(&picture, part, &[Rect::from_size(7, 125, 1, 1)], EXACT), Ok(()));
    }
}
