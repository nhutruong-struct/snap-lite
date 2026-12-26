//! The picture of the app in all its sizes, for windows that SnapLite paints itself.

/// In a size of its own, or the next larger one: 0xAARRGGBB.
pub fn app_icon(size: i32) -> (i32, Vec<u32>) {
    decode(file_of(size)).unwrap_or_default()
}

/// The same as a PNG file.
pub fn file_of(size: i32) -> &'static [u8] {
    let file: &'static [u8] = include_bytes!("../assets/app.ico");
    let number = |at: usize, bytes: usize| file[at..at + bytes].iter().rev().fold(0usize, |n, &b| n << 8 | b as usize);
    let sizes = (0..number(4, 2)).map(|i| 6 + 16 * i).map(|at| (if file[at] == 0 { 256 } else { file[at] as i32 }, at));
    let at = sizes.filter(|s| s.0 >= size).min().map_or(6, |s| s.1);
    let (length, start) = (number(at + 8, 4), number(at + 12, 4));
    &file[start..start + length]
}

/// A PNG file.
pub fn decode(bytes: &[u8]) -> Option<(i32, Vec<u32>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgba).ok()?;
    let pixels = rgba.as_chunks().0.iter().map(|&[r, g, b, a]| u32::from_be_bytes([a, r, g, b])).collect();
    Some((info.width as i32, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_there_in_every_size() {
        for (wanted, found) in [(16, 16), (22, 24), (48, 48), (65, 256)] {
            let (size, pixels) = app_icon(wanted);
            assert_eq!((size, pixels.len()), (found, (found * found) as usize));
            assert!(pixels.iter().any(|p| p >> 24 == 255) && pixels.iter().any(|p| p >> 24 == 0));
        }
    }
}
