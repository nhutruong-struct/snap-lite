//! Pictures in memory. A pixel is 0x00RRGGBB in a `u32`; the top byte means nothing, as in the pictures that systems hand out.

use std::any::Any;
use std::ops::{Deref, DerefMut};

use crate::geometry::{Point, Rect};

enum Memory {
    Own(Vec<u32>),
    /// Belongs to the system, such as a Windows bitmap that a device context draws into.
    Foreign {
        start: *mut u32,
        len: usize,
        _owner: Box<dyn Any>,
    },
}

/// A picture, top row first, without gaps between the rows.
pub struct Bitmap {
    width: i32,
    height: i32,
    memory: Memory,
}

impl Bitmap {
    /// A black one.
    pub fn new(width: i32, height: i32) -> Self {
        assert!(width >= 0 && height >= 0);
        Self { width, height, memory: Memory::Own(vec![0; width as usize * height as usize]) }
    }

    pub fn from_pixels(width: i32, height: i32, pixels: Vec<u32>) -> Self {
        assert!(width >= 0 && height >= 0 && pixels.len() == width as usize * height as usize);
        Self { width, height, memory: Memory::Own(pixels) }
    }

    /// Uses memory of the system, which is given back by dropping `owner`.
    ///
    /// # Safety
    /// `start` must point to `width * height` pixels that stay valid and are used by nobody else for as long as `owner` lives.
    pub unsafe fn from_system(start: *mut u32, width: i32, height: i32, owner: Box<dyn Any>) -> Self {
        assert!(!start.is_null() && width >= 0 && height >= 0);
        Self { width, height, memory: Memory::Foreign { start, len: width as usize * height as usize, _owner: owner } }
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// The pixels of one row, from a column on.
    pub fn row(&self, x: i32, y: i32, count: i32) -> &[u32] {
        debug_assert!(x >= 0 && count >= 0 && x + count <= self.width);
        let start = y as usize * self.width as usize + x as usize;
        &self[start..start + count as usize]
    }

    pub fn at(&self, p: Point) -> u32 {
        self.row(p.x, p.y, 1)[0]
    }

    /// A copy of an area that lies in the picture.
    pub fn crop(&self, area: Rect) -> Bitmap {
        let mut part = Bitmap::new(area.width(), area.height());
        for (y, row) in (area.t..area.b).zip(part.chunks_exact_mut(area.width().max(1) as usize)) {
            row.copy_from_slice(self.row(area.l, y, area.width()));
        }
        part
    }

    /// The whole picture, to draw into.
    pub fn surface(&mut self) -> Surface<'_> {
        self.surface_at(Point::default())
    }

    /// The whole picture, with its top left corner at a point of the image that is painted.
    pub fn surface_at(&mut self, origin: Point) -> Surface<'_> {
        self.surface_for(Rect::from_size(origin.x, origin.y, self.width, self.height))
    }

    /// The top left part of the picture, which stands for an area of the image that is painted.
    pub fn surface_for(&mut self, area: Rect) -> Surface<'_> {
        assert!(area.width() <= self.width && area.height() <= self.height);
        let stride = self.width as usize;
        Surface { pixels: self, stride, area }
    }
}

impl Deref for Bitmap {
    type Target = [u32];

    fn deref(&self) -> &[u32] {
        match &self.memory {
            Memory::Own(pixels) => pixels,
            // SAFETY: promised by the caller of `from_system`.
            Memory::Foreign { start, len, .. } => unsafe { std::slice::from_raw_parts(*start, *len) },
        }
    }
}

impl DerefMut for Bitmap {
    fn deref_mut(&mut self) -> &mut [u32] {
        match &mut self.memory {
            Memory::Own(pixels) => pixels,
            // SAFETY: promised by the caller of `from_system`.
            Memory::Foreign { start, len, .. } => unsafe { std::slice::from_raw_parts_mut(*start, *len) },
        }
    }
}

/// A window onto a picture, addressed in the coordinates of the image that is painted. The same drawing calls work on the
/// whole image and on the small tiles used for repainting; what lies outside the area is left out.
pub struct Surface<'a> {
    /// Begins with the top left pixel of the area.
    pixels: &'a mut [u32],
    stride: usize,
    area: Rect,
}

impl Surface<'_> {
    pub fn area(&self) -> Rect {
        self.area
    }

    pub fn clip(&mut self, r: Rect) -> Surface<'_> {
        let area = self.area.intersect(r);
        if area.is_empty() {
            return Surface { pixels: &mut [], stride: 0, area };
        }
        let start = self.index(area.l, area.t);
        Surface { pixels: &mut self.pixels[start..], stride: self.stride, area }
    }

    fn index(&self, x: i32, y: i32) -> usize {
        debug_assert!(self.area.contains(Point::new(x, y)), "({x},{y}) is outside {:?}", self.area);
        (y - self.area.t) as usize * self.stride + (x - self.area.l) as usize
    }

    /// Pixels of one row; all of them have to be in the area.
    pub fn row(&mut self, x: i32, y: i32, count: i32) -> &mut [u32] {
        debug_assert!(count > 0 && x + count <= self.area.r);
        let start = self.index(x, y);
        &mut self.pixels[start..start + count as usize]
    }

    pub fn at(&self, x: i32, y: i32) -> u32 {
        self.pixels[self.index(x, y)]
    }

    pub fn fill(&mut self, r: Rect, color: u32) {
        let r = r.intersect(self.area);
        for y in r.t..r.b {
            self.row(r.l, y, r.width()).fill(color);
        }
    }

    /// Lays a colour with premultiplied alpha over pixels, more or less of it for each: 255 is all of it.
    pub fn blend_row(&mut self, x: i32, y: i32, color: Premultiplied, coverage: &[u8]) {
        for (to, &c) in self.row(x, y, coverage.len() as i32).iter_mut().zip(coverage) {
            match c {
                0 => {}
                255 => *to = color.over(*to),
                _ => *to = color.faded(c).over(*to),
            }
        }
    }

    pub fn copy_from(&mut self, source: &Bitmap) {
        let a = self.area;
        for y in a.t..a.b {
            self.row(a.l, y, a.width()).copy_from_slice(source.row(a.l, y, a.width()));
        }
    }

    /// Copies at half brightness, which is how everything outside the selection is shown.
    pub fn copy_dimmed_from(&mut self, source: &Bitmap) {
        let a = self.area;
        for y in a.t..a.b {
            for (to, from) in self.row(a.l, y, a.width()).iter_mut().zip(source.row(a.l, y, a.width())) {
                *to = (from >> 1) & 0x007F_7F7F;
            }
        }
    }
}

/// A colour multiplied with its alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Premultiplied(pub u32);

impl Premultiplied {
    /// From 0xAARRGGBB.
    pub fn new(argb: u32) -> Self {
        Self(argb | 0xFF00_0000).faded((argb >> 24) as u8)
    }

    pub fn is_opaque(self) -> bool {
        self.0 >> 24 == 255
    }

    pub fn faded(self, by: u8) -> Self {
        Self(times(self.0, by as u32))
    }

    #[inline(always)]
    pub fn over(self, below: u32) -> u32 {
        self.0.wrapping_add(times(below, 255 - (self.0 >> 24))) & 0x00FF_FFFF
    }
}

/// All four channels times a factor of 0 to 255, divided by 255 and rounded; two channels at a time.
#[inline(always)]
fn times(color: u32, by: u32) -> u32 {
    let half = |pair: u32| {
        let product = (pair & 0x00FF_00FF) * by + 0x0080_0080;
        ((product + ((product >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF
    };
    half(color) | half(color >> 8) << 8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_mixed_exactly() {
        for value in 0..=255u32 {
            for by in 0..=255u32 {
                let expected = (value * by) as f32 / 255.0;
                assert_eq!(times(value * 0x0101_0101, by), expected.round() as u32 * 0x0101_0101, "{value} * {by}");
            }
        }
        assert_eq!(Premultiplied::new(0xFF12_3456).over(0xFFFF_FFFF), 0x0012_3456);
        assert_eq!(Premultiplied::new(0x0012_3456).over(0x00AB_CDEF), 0x00AB_CDEF);
        assert_eq!(Premultiplied::new(0x8000_0000).over(0x00FF_FFFF), 0x007F_7F7F);
    }

    #[test]
    fn a_clipped_surface_writes_only_inside_its_area() {
        let mut picture = Bitmap::new(20, 10);
        let mut tile = picture.surface_at(Point::new(100, 50));
        tile.clip(Rect::new(105, 45, 110, 53)).fill(Rect::new(0, 0, 500, 500), 7);
        assert!(tile.clip(Rect::new(0, 0, 9, 9)).area().is_empty());
        for y in 0..10 {
            for x in 0..20 {
                let expected = if (5..10).contains(&x) && y < 3 { 7 } else { 0 };
                assert_eq!(picture.at(Point::new(x, y)), expected, "({x},{y})");
            }
        }
    }

    #[test]
    fn a_crop_has_the_pixels_of_its_area() {
        let picture = Bitmap::from_pixels(4, 3, (0..12).collect());
        let part = picture.crop(Rect::new(1, 1, 3, 3));
        assert_eq!((part.width(), part.height(), &part[..]), (2, 2, &[5, 6, 9, 10][..]));
        assert!(picture.crop(Rect::new(2, 1, 2, 3)).is_empty());
    }
}
