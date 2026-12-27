//! What a view shows: pictures in memory that the window server reads as well. SnapLite paints into one while another is on the
//! screen.
//!
//! Not by `drawRect:`. Behind that, macOS keeps every part that was drawn, and for a while even after the window is gone: with the
//! overlay on two displays, a second of dragging took a gigabyte.

use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_io_surface::{
    IOSurfaceLockOptions, IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceColorSpace, kIOSurfaceHeight, kIOSurfacePixelFormat,
    kIOSurfaceWidth,
};
use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;

use super::picture;

/// Areas are painted in bands, which keeps the pictures in between small even when the whole view changes.
const BAND_ROWS: i32 = 256;
/// The window server may still read the one before when the next is due.
const MOST: usize = 3;
/// With more areas than this, all of it is brought up to date at once.
const MOST_AREAS: usize = 64;
const OPAQUE: u32 = 0xFF00_0000;

struct Frame {
    surface: CFRetained<IOSurfaceRef>,
    /// Where newer frames show something else.
    old: Vec<Rect>,
}

#[derive(Default)]
pub struct Frames {
    /// Of all of them, in pixels.
    size: Rect,
    all: Vec<Frame>,
    shown: usize,
}

impl Frames {
    /// Returns the frame to show from now on, with these areas painted anew; `None` if there is nothing to do.
    pub fn next(&mut self, size: Rect, areas: Vec<Rect>, mut paint: impl FnMut(Rect, &mut Bitmap)) -> Option<&IOSurfaceRef> {
        let mut areas = without_overlap(joined(areas.into_iter().map(|a| a.intersect(size))));
        if self.size != size {
            *self = Self { size, ..Self::default() };
        }
        if self.all.is_empty() || areas.len() > MOST_AREAS {
            areas = vec![size];
        }
        if areas.is_empty() || size.is_empty() {
            return None;
        }
        let next = self.free()?;
        let old = std::mem::take(&mut self.all[next].old);
        let to = Pixels::of(&self.all[next].surface, false)?;
        if next != self.shown {
            let from = Pixels::of(&self.all[self.shown].surface, true)?;
            for area in old.into_iter().filter(|o| !areas.iter().any(|a| a.intersect(*o) == *o)) {
                to.copy(&from, area);
            }
        }
        for area in &areas {
            for y in (area.t..area.b).step_by(BAND_ROWS as usize) {
                let band = Rect::new(area.l, y, area.r, area.b.min(y + BAND_ROWS));
                let mut picture = Bitmap::new(band.width(), band.height());
                paint(band, &mut picture);
                to.fill(band, &picture);
            }
        }
        drop(to);
        for (_, frame) in self.all.iter_mut().enumerate().filter(|(i, _)| *i != next) {
            frame.old.extend(&areas);
            if frame.old.len() > MOST_AREAS {
                frame.old = vec![size];
            }
        }
        self.shown = next;
        Some(&self.all[next].surface)
    }

    /// One that nobody reads now, a new one if there is none.
    fn free(&mut self) -> Option<usize> {
        let shown = self.shown;
        let free = (0..self.all.len()).find(|&i| i != shown && !self.all[i].surface.is_in_use());
        if free.is_none() && self.all.len() < MOST {
            self.all.push(Frame { surface: surface(self.size)?, old: vec![self.size] });
            return Some(self.all.len() - 1);
        }
        free.or(Some((shown + 1) % MOST))
    }
}

/// Fewer areas, where that makes them hardly larger. A bar that has moved a little is painted once then, and not once more for
/// every edge that sticks out.
fn joined(areas: impl Iterator<Item = Rect>) -> Vec<Rect> {
    let pixels = |r: Rect| r.width() as i64 * r.height() as i64;
    let mut all: Vec<Rect> = Vec::new();
    for mut area in areas.filter(|a| !a.is_empty()) {
        while let Some(i) = all.iter().position(|o| pixels(area.union(*o)) <= pixels(area) + pixels(*o)) {
            area = area.union(all.swap_remove(i));
        }
        all.push(area);
    }
    all
}

/// The same pixels, each of them only once.
fn without_overlap(areas: Vec<Rect>) -> Vec<Rect> {
    let mut all: Vec<Rect> = Vec::new();
    for area in areas {
        let mut parts = vec![area];
        for other in &all {
            parts = parts.into_iter().flat_map(|p| p.except(*other)).collect();
        }
        all.extend(parts);
    }
    all
}

fn surface(size: Rect) -> Option<CFRetained<IOSurfaceRef>> {
    let format = i32::from_be_bytes(*b"BGRA");
    // SAFETY: the names are those of the system, and the values are of the kinds that belong to them.
    unsafe {
        let names: [&CFString; 4] = [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat];
        let values = [size.width(), size.height(), 4, format].map(CFNumber::new_i32);
        let about = CFDictionary::from_slices(&names, &values.each_ref().map(|v| &**v));
        let surface = IOSurfaceRef::new(about.as_opaque())?;
        if let Some(colors) = picture::color_space().and_then(|c| c.property_list()) {
            let colors: &CFType = &colors;
            surface.set_value(kIOSurfaceColorSpace, colors);
        }
        Some(surface)
    }
}

/// The pixels of a surface, which is locked for as long as this lives.
struct Pixels<'a> {
    surface: &'a IOSurfaceRef,
    how: IOSurfaceLockOptions,
    start: *mut u32,
    /// Pixels from one row to the next.
    stride: usize,
    size: Rect,
}

impl<'a> Pixels<'a> {
    fn of(surface: &'a IOSurfaceRef, only_reads: bool) -> Option<Self> {
        let how = if only_reads { IOSurfaceLockOptions::ReadOnly } else { IOSurfaceLockOptions::empty() };
        // SAFETY: nobody wants to know how often it has changed.
        if unsafe { surface.lock(how, std::ptr::null_mut()) } != 0 {
            return None;
        }
        let size = Rect::new(0, 0, surface.width() as i32, surface.height() as i32);
        Some(Self { surface, how, start: surface.base_address().as_ptr().cast(), stride: surface.bytes_per_row() / 4, size })
    }

    /// Where a row of an area begins.
    fn row(&self, area: Rect, y: i32) -> *mut u32 {
        assert!(area.intersect(self.size) == area && (area.t..area.b).contains(&y));
        // SAFETY: just checked to be inside.
        unsafe { self.start.add(y as usize * self.stride + area.l as usize) }
    }

    /// Takes an area over from another surface of the same size.
    fn copy(&self, from: &Self, area: Rect) {
        for y in area.t..area.b {
            // SAFETY: both rows are as long as the area is wide, and they belong to two surfaces.
            unsafe { std::ptr::copy_nonoverlapping(from.row(area, y), self.row(area, y), area.width() as usize) };
        }
    }

    /// Puts a picture of the size of an area there.
    fn fill(&self, area: Rect, picture: &Bitmap) {
        for y in area.t..area.b {
            // SAFETY: the row is as long as the area is wide, and nobody else writes to it.
            let row = unsafe { std::slice::from_raw_parts_mut(self.row(area, y), area.width() as usize) };
            for (to, from) in row.iter_mut().zip(picture.row(0, y - area.t, area.width())) {
                *to = from | OPAQUE;
            }
        }
    }
}

impl Drop for Pixels<'_> {
    fn drop(&mut self) {
        // SAFETY: it was locked in the same way.
        unsafe { self.surface.unlock(self.how, std::ptr::null_mut()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(surface: &IOSurfaceRef, x: i32, y: i32) -> u32 {
        let pixels = Pixels::of(surface, true).unwrap();
        // SAFETY: `row` checks the place.
        unsafe { *pixels.row(Rect::from_size(x, y, 1, 1), y) }
    }

    #[test]
    fn no_pixel_is_painted_twice() {
        let areas = [(0, 0, 10, 10), (5, 5, 20, 20), (5, 5, 20, 20), (2, 2, 4, 30)];
        let parts = without_overlap(areas.map(|(l, t, r, b)| Rect::new(l, t, r, b)).to_vec());
        assert!(parts.iter().enumerate().all(|(i, a)| parts[..i].iter().all(|b| !a.intersects(*b))));
        let pixels: i32 = parts.iter().map(|p| p.width() * p.height()).sum();
        assert_eq!(pixels, 100 + (225 - 25) + 2 * 20);
    }

    #[test]
    fn a_bar_that_moved_a_little_is_one_area() {
        let (bar, moved) = (Rect::from_size(100, 100, 400, 50), Rect::from_size(110, 105, 400, 50));
        assert_eq!(joined([bar, moved, bar].into_iter()), [bar.union(moved)]);
        let edges = [Rect::new(0, 0, 1000, 4), Rect::new(996, 0, 1000, 1000)];
        assert_eq!(joined([edges[0], Rect::default(), edges[1]].into_iter()), edges, "that would be all in between, too");
    }

    #[test]
    fn every_frame_has_all_that_was_painted_before() {
        let size = Rect::new(0, 0, 100, 600);
        let mut frames = Frames::default();
        let mut color = 1;
        let mut paint = |frames: &mut Frames, areas: Vec<Rect>| {
            let shown = frames.next(size, areas, |_, to| to.fill(color)).map(|s| (at(s, 0, 0), at(s, 50, 599), at(s, 99, 300)));
            color += 1;
            shown
        };
        const A: u32 = OPAQUE;
        assert_eq!(paint(&mut frames, vec![]), Some((A | 1, A | 1, A | 1)), "all of it at first");
        assert_eq!(paint(&mut frames, vec![]), None);
        assert_eq!(paint(&mut frames, vec![Rect::new(0, 0, 10, 10)]), Some((A | 3, A | 1, A | 1)));
        assert_eq!(paint(&mut frames, vec![Rect::new(40, 500, 200, 900)]), Some((A | 3, A | 4, A | 1)));
        assert_eq!(paint(&mut frames, vec![Rect::new(90, 290, 100, 310)]), Some((A | 3, A | 4, A | 5)));
        assert_eq!(paint(&mut frames, vec![Rect::new(0, 0, 10, 10)]), Some((A | 6, A | 4, A | 5)));
        assert!(frames.all.len() <= MOST);
        assert_eq!(paint(&mut frames, vec![size]), Some((A | 7, A | 7, A | 7)));
    }
}
