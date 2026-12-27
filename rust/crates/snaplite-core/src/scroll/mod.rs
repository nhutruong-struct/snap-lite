//! Long pictures: while the user scrolls, an area of the screen is looked at again and again, and what comes into view is joined to
//! what was seen before. Nobody says how far it was scrolled; that is read from the pictures alone, so it works in every app.

pub mod bar;

use crate::pixels::Bitmap;

/// Many apps show nothing larger, and the clipboard needs memory for all of it at once.
const MAX_HEIGHT: i32 = 30_000;
const MAX_PIXELS: i32 = 90_000_000;

/// How many parts a row is told by. Enough to tell two lines of a text apart, and few enough to try every distance.
const CELLS: i32 = 64;
/// What the brightness of a part may differ by and still be the same, out of 2040.
const SAME: u16 = 4;
/// From here on a part differs so much from the one above it that it is worth looking for: a plain background is everywhere.
const EDGE: u16 = 24;
/// Of the parts worth looking for, as many are used in each picture.
const MOST_PROBES: usize = 2048;
/// Fewer are a blinking cursor or a scroll bar.
const FEWEST_PROBES: usize = 24;

/// What another look at the screen brought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing was scrolled.
    Still,
    /// It was, but only to where the picture has been already.
    Within,
    /// Something new was joined to it.
    Grown,
    /// Nothing of the last look can be found again: it was scrolled too far at once. Scrolling back mends it.
    Lost,
    /// The picture has become as long as it may be.
    Full,
}

/// The brightness of the parts of every row.
struct Traits {
    cells: usize,
    rows: Vec<u16>,
}

impl Traits {
    fn new(picture: &Bitmap) -> Self {
        let width = picture.width().max(1);
        let part = (width + CELLS - 1) / CELLS;
        let cells = ((width + part - 1) / part) as usize;
        let mut rows = Vec::with_capacity(cells * picture.height() as usize);
        for row in picture.chunks_exact(width as usize) {
            rows.extend(row.chunks(part as usize).map(|pixels| {
                let light = |p: &u32| 2 * (p >> 16 & 0xFF) + 5 * (p >> 8 & 0xFF) + (p & 0xFF);
                (pixels.iter().map(light).sum::<u32>() / pixels.len() as u32) as u16
            }));
        }
        Self { cells, rows }
    }

    fn height(&self) -> i32 {
        (self.rows.len() / self.cells) as i32
    }

    fn row(&self, y: i32) -> &[u16] {
        &self.rows[y as usize * self.cells..][..self.cells]
    }

    /// The parts between two rows that are not the same in another picture and stand out, spread over all of them.
    fn probes(&self, other: &Self, top: i32, bottom: i32) -> Vec<(i32, usize)> {
        let mut found = Vec::new();
        for y in top.max(1)..bottom {
            let (row, above, there) = (self.row(y), self.row(y - 1), other.row(y));
            let stands_out = |&c: &usize| row[c].abs_diff(above[c]) >= EDGE && row[c].abs_diff(there[c]) > SAME;
            found.extend((0..self.cells).filter(stands_out).map(|c| (y, c)));
        }
        if found.len() > MOST_PROBES {
            // Not every so-and-so-many, which could hit the same column each time.
            found = (0..MOST_PROBES).map(|i| found[i * found.len() / MOST_PROBES]).collect();
        }
        found
    }
}

/// How a picture became the next one.
#[derive(Debug, PartialEq)]
enum Change {
    Nothing,
    /// The rows from `top` to `bottom` have moved up by so many, or down if it is less than zero. What is above and below them has
    /// not changed, such as the header of a page.
    Moved {
        by: i32,
        top: i32,
        bottom: i32,
    },
    Everything,
}

fn compare(old: &Traits, new: &Traits) -> Change {
    let height = new.height();
    let differs = |&y: &i32| old.row(y).iter().zip(new.row(y)).any(|(a, b)| a.abs_diff(*b) > SAME);
    let (Some(top), Some(last)) = ((0..height).find(differs), (0..height).rev().find(differs)) else { return Change::Nothing };
    let bottom = last + 1;
    // What stands out in the new picture has to be found in the old one, and the other way round.
    let (from_new, from_old) = (new.probes(old, top, bottom), old.probes(new, top, bottom));
    let all = from_new.len() + from_old.len();
    if all < FEWEST_PROBES {
        return Change::Nothing;
    }
    let room = bottom - top;
    let is_inside = |y: i32| y >= top && y < bottom;
    // Returns how many of them were looked for, and how many found.
    let look = |by: i32| {
        let (mut sought, mut found) = (0, 0);
        for (probes, here, there, by) in [(&from_new, new, old, by), (&from_old, old, new, -by)] {
            for &(y, c) in probes {
                if is_inside(y + by) {
                    sought += 1;
                    found += usize::from(here.row(y)[c].abs_diff(there.row(y + by)[c]) <= SAME);
                }
            }
        }
        (sought, found)
    };
    let most = room - (room / 10).max(8);
    let mut best = (0.0, 0);
    for by in (-most..=most).filter(|&by| by != 0) {
        let (sought, found) = look(by);
        if sought < FEWEST_PROBES.max(all / 16) {
            continue;
        }
        let share = found as f32 / sought as f32;
        // Where the same comes again and again, the shortest way is the likely one.
        let score = share - 0.05 * by.abs() as f32 / room as f32;
        if share >= 0.6 && score > best.0 {
            best = (score, by);
        }
    }
    if best.1 != 0 && is_moved(old, new, best.1, top, bottom) {
        return Change::Moved { by: best.1, top, bottom };
    }
    // Something plays or blinks in a picture that stands still otherwise.
    let stands_out = |t: &Traits, y: i32| t.row(y).iter().zip(t.row(y - 1)).filter(|(a, b)| a.abs_diff(**b) >= EDGE).count();
    let unchanged = |y: &i32| !differs(y);
    let (still, whole) = (1..height).fold((0, 0), |(still, whole), y| {
        let count = stands_out(new, y);
        (still + if unchanged(&y) { count } else { 0 }, whole + count)
    });
    if still * 2 > whole { Change::Nothing } else { Change::Everything }
}

/// Whether most of what changed is explained by that, also what does not stand out.
fn is_moved(old: &Traits, new: &Traits, by: i32, top: i32, bottom: i32) -> bool {
    let (mut all, mut same) = (0, 0);
    for y in top.max(top - by)..bottom.min(bottom - by) {
        for ((now, from), before) in new.row(y).iter().zip(old.row(y + by)).zip(old.row(y)) {
            if now.abs_diff(*before) > SAME {
                all += 1;
                same += usize::from(now.abs_diff(*from) <= SAME);
            }
        }
    }
    same * 10 >= all * 7
}

/// Joins looks at an area to one long picture.
pub struct Stitcher {
    width: i32,
    height: i32,
    /// All that was seen so far, row by row.
    pixels: Vec<u32>,
    last: Traits,
    /// Which row of the long picture the last look begins with.
    at: i32,
}

impl Stitcher {
    pub fn new(first: &Bitmap) -> Self {
        Self { width: first.width(), height: first.height(), pixels: first.to_vec(), last: Traits::new(first), at: 0 }
    }

    /// Of the long picture.
    pub fn height(&self) -> i32 {
        (self.pixels.len() / self.width.max(1) as usize) as i32
    }

    /// Another look at the same area.
    pub fn add(&mut self, look: &Bitmap) -> Step {
        if (look.width(), look.height()) != (self.width, self.height) {
            return Step::Lost;
        }
        let traits = Traits::new(look);
        let (by, top, bottom) = match compare(&self.last, &traits) {
            Change::Nothing => return Step::Still,
            Change::Everything => return Step::Lost,
            Change::Moved { by, top, bottom } => (by, top, bottom),
        };
        let at = self.at + by;
        let step = if at + self.height > self.height() {
            self.grow_down(look, at, top, bottom)
        } else if at < 0 {
            self.grow_up(look, at, top, bottom)
        } else {
            Step::Within
        };
        if step == Step::Full && at < 0 {
            return step; // nothing of it was taken
        }
        self.at = at.max(0);
        self.last = traits;
        step
    }

    fn most(&self) -> i32 {
        MAX_HEIGHT.min(MAX_PIXELS / self.width.max(1)).max(self.height)
    }

    /// The new look takes over in the middle of what both show: far from a header at its top, and from a footer or a button that
    /// floats at the bottom of the look before.
    fn grow_down(&mut self, look: &Bitmap, at: i32, top: i32, bottom: i32) -> Step {
        let end = self.height();
        if at > end {
            return Step::Full; // only once it is full can a look begin below it, and nothing of it is taken
        }
        let seam = ((at + top + end - (self.height - bottom)) / 2).clamp(at, end);
        let new_end = (at + self.height).min(self.most());
        let width = self.width as usize;
        self.pixels.truncate(seam as usize * width);
        self.pixels.extend_from_slice(&look[(seam - at) as usize * width..(new_end - at) as usize * width]);
        if new_end < at + self.height { Step::Full } else { Step::Grown }
    }

    /// The same the other way round.
    fn grow_up(&mut self, look: &Bitmap, at: i32, top: i32, bottom: i32) -> Step {
        if self.height() - at > self.most() {
            return Step::Full;
        }
        let seam = ((top + at + bottom) / 2).clamp(0, at + self.height);
        let width = self.width as usize;
        self.pixels.splice(..seam as usize * width, look[..(seam - at) as usize * width].iter().copied());
        Step::Grown
    }

    pub fn finish(self) -> Bitmap {
        let height = self.height();
        Bitmap::from_pixels(self.width, height, self.pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;

    const WIDTH: i32 = 640;

    /// Numbers that look like chance and are the same every time.
    fn noise(seed: u32) -> u32 {
        let mut x = seed.wrapping_mul(0x9E37_79B9) ^ 0x5BD1_E995;
        x ^= x >> 15;
        x = x.wrapping_mul(0x85EB_CA6B);
        x ^ x >> 13
    }

    /// Lines of words on white, as most pages are, with empty space between some of them.
    fn page(height: i32) -> Bitmap {
        let mut page = Bitmap::new(WIDTH, height);
        let mut s = page.surface();
        s.fill(Rect::new(0, 0, WIDTH, height), 0xFFFFFF);
        for line in 0..height / 20 {
            if line / 3 % 2 == 0 && noise(line as u32 / 6).is_multiple_of(3) {
                continue;
            }
            let mut x = 20;
            while x < WIDTH - 40 {
                let n = noise((line * 1000 + x) as u32);
                // A letter: a stem and a bar somewhere.
                let (y, w) = (line * 20 + 4, 4 + (n % 5) as i32);
                s.fill(Rect::new(x, y, x + 1, y + 11), 0x202020);
                s.fill(Rect::new(x, y + (n >> 8) as i32 % 11, x + w, y + (n >> 8) as i32 % 11 + 1), 0x202020);
                x += w + 2 + if n >> 16 & 7 == 0 { 6 } else { 0 };
            }
        }
        page
    }

    fn part(page: &Bitmap, y: i32, height: i32) -> Bitmap {
        let rows = &page[(y * WIDTH) as usize..((y + height) * WIDTH) as usize];
        Bitmap::from_pixels(WIDTH, height, rows.to_vec())
    }

    #[track_caller]
    fn assert_same(got: &Bitmap, expected: &Bitmap) {
        assert_eq!((got.width(), got.height()), (expected.width(), expected.height()));
        let wrong = (0..got.height()).find(|&y| got.row(0, y, WIDTH) != expected.row(0, y, WIDTH));
        assert_eq!(wrong, None, "the first row that differs");
    }

    #[test]
    fn what_was_scrolled_through_becomes_one_picture_whatever_the_steps_were() {
        let page = page(3000);
        let mut long = Stitcher::new(&part(&page, 0, 400));
        let mut y = 0;
        for step in [1, 3, 17, 60, 120, 250, 330, 2, 340, 200, 300, 311] {
            y += step;
            assert_eq!(long.add(&part(&page, y, 400)), Step::Grown, "{step} to {y}");
            assert_eq!(long.add(&part(&page, y, 400)), Step::Still);
        }
        assert_same(&long.finish(), &part(&page, 0, y + 400));
    }

    #[test]
    fn where_only_empty_space_is_left_of_the_look_before_it_does_not_guess() {
        let mut page = page(1200);
        page.surface().fill(Rect::new(0, 300, WIDTH, 700), 0xFFFFFF);
        let mut long = Stitcher::new(&part(&page, 0, 400));
        assert_eq!(long.add(&part(&page, 310, 400)), Step::Lost);
        assert_eq!(long.add(&part(&page, 200, 400)), Step::Grown);
        assert_eq!(long.height(), 600);
    }

    #[test]
    fn it_may_go_back_and_begin_in_the_middle() {
        let page = page(3000);
        let mut long = Stitcher::new(&part(&page, 1000, 400));
        assert_eq!(long.add(&part(&page, 1200, 400)), Step::Grown);
        assert_eq!(long.add(&part(&page, 1100, 400)), Step::Within);
        assert_eq!(long.add(&part(&page, 900, 400)), Step::Grown);
        assert_eq!(long.add(&part(&page, 650, 400)), Step::Grown);
        assert_eq!(long.add(&part(&page, 950, 400)), Step::Within);
        assert_eq!(long.add(&part(&page, 1250, 400)), Step::Grown);
        assert_same(&long.finish(), &part(&page, 650, 1000));
    }

    #[test]
    fn a_step_that_was_too_large_is_mended_by_scrolling_back() {
        let page = page(4000);
        let mut long = Stitcher::new(&part(&page, 0, 400));
        assert_eq!(long.add(&part(&page, 1500, 400)), Step::Lost);
        assert_eq!(long.add(&part(&page, 700, 400)), Step::Lost);
        assert_eq!(long.height(), 400);
        assert_eq!(long.add(&part(&page, 250, 400)), Step::Grown);
        assert_eq!(long.add(&part(&page, 500, 400)), Step::Grown);
        assert_same(&long.finish(), &part(&page, 0, 900));
    }

    /// A look at a page with things around it that stay where they are.
    fn framed(page: &Bitmap, y: i32) -> Bitmap {
        let mut look = part(page, y, 400);
        let mut s = look.surface();
        let mut fixed = |r: Rect, color: u32| {
            s.fill(r, color);
            for x in (r.l + 6..r.r - 6).step_by(9) {
                s.fill(Rect::from_size(x, r.t + 6 + (noise(x as u32) % 6) as i32, 5, 3), 0xE0E0E0);
            }
        };
        fixed(Rect::new(0, 0, WIDTH, 50), 0x103060);
        fixed(Rect::new(0, 370, WIDTH, 400), 0x404040);
        // A button that floats above the page, and the thumb of the scroll bar.
        s.fill(Rect::new(WIDTH - 60, 330, WIDTH - 30, 360), 0xFF4040);
        s.fill(Rect::new(WIDTH - 8, y / 10, WIDTH - 2, y / 10 + 40), 0x909090);
        look
    }

    #[test]
    fn headers_and_footers_are_in_the_picture_once() {
        let page = page(3000);
        let mut long = Stitcher::new(&framed(&page, 0));
        let mut y = 0;
        for step in [40, 150, 200, 90, 230, 10] {
            y += step;
            assert_eq!(long.add(&framed(&page, y)), Step::Grown, "{step}");
        }
        let (long, last) = (long.finish(), framed(&page, y));
        assert_eq!(long.height(), y + 400);
        let middle = WIDTH - 70;
        for row in 0..long.height() {
            let expected = match row {
                _ if row < 50 => framed(&page, 0).row(0, row, middle).to_vec(),
                _ if row >= y + 370 => last.row(0, row - y, middle).to_vec(),
                _ => page.row(0, row, middle).to_vec(),
            };
            assert!(long.row(0, row, middle) == expected, "row {row}");
        }
        // The button is only where it was at last.
        let has_button = |&row: &i32| long.row(WIDTH - 50, row, 1)[0] == 0xFF4040;
        assert_eq!((0..long.height()).filter(has_button).count(), 30);
    }

    #[test]
    fn what_plays_or_blinks_while_nothing_is_scrolled_changes_nothing() {
        let page = page(1000);
        let mut long = Stitcher::new(&part(&page, 0, 400));
        for frame in 1..4 {
            let mut look = part(&page, 0, 400);
            for y in 100..200 {
                for x in 400..500 {
                    look.surface().row(x, y, 1)[0] = noise((frame * 1_000_000 + y * 1000 + x) as u32) & 0xFFFFFF;
                }
            }
            assert_eq!(long.add(&look), Step::Still);
        }
        let mut cursor = part(&page, 0, 400);
        cursor.surface().fill(Rect::new(300, 200, 302, 216), 0);
        assert_eq!(long.add(&cursor), Step::Still);
        assert_eq!(long.height(), 400);
        // It goes on from there.
        assert_eq!(long.add(&part(&page, 200, 400)), Step::Grown);
    }

    #[test]
    fn a_list_at_the_side_that_stays_does_not_hide_that_the_page_moved() {
        let (page, side) = (page(2000), page(2000));
        let look = |y: i32| {
            let mut look = part(&page, y, 400);
            for row in 0..400 {
                look.surface().row(0, row, 300).copy_from_slice(side.row(100, 1000 + row, 300));
            }
            look
        };
        let mut long = Stitcher::new(&look(0));
        for y in [70, 260, 500] {
            assert_eq!(long.add(&look(y)), Step::Grown, "{y}");
        }
        let long = long.finish();
        assert_eq!(long.height(), 900);
        assert!((0..900).all(|y| long.row(300, y, 340) == page.row(300, y, 340)));
    }

    #[test]
    fn it_ends_where_no_app_could_show_it_any_more() {
        let page = page(MAX_HEIGHT + 2000);
        let mut long = Stitcher::new(&part(&page, 0, 1000));
        let mut y = 0;
        let last = loop {
            y += 700;
            let step = long.add(&part(&page, y, 1000));
            if step != Step::Grown {
                break step;
            }
        };
        assert_eq!((last, long.height()), (Step::Full, MAX_HEIGHT));
        // The look goes on while the user decides, for example after a cancelled dialog for saving, and may be scrolled further.
        assert_eq!(long.add(&part(&page, y + 700, 1000)), Step::Full);
        assert_same(&long.finish(), &part(&page, 0, MAX_HEIGHT));
    }

    /// While the user scrolls it is done several times a second, also on large screens.
    #[test]
    #[ignore = "measures time"]
    fn a_look_at_a_whole_screen_is_quick() {
        let large = |shift: i32| {
            let mut b = Bitmap::new(3024, 1964);
            for (i, p) in b.iter_mut().enumerate() {
                let (x, y) = (i as i32 % 3024, i as i32 / 3024 + shift);
                *p = if y % 40 < 24 && noise((y / 3 * 5000 + x / 6) as u32).is_multiple_of(3) { 0x202020 } else { 0xFFFFFF };
            }
            b
        };
        let (first, second) = (large(0), large(900));
        let mut long = Stitcher::new(&first);
        let from = std::time::Instant::now();
        assert_eq!(long.add(&second), Step::Grown);
        eprintln!("{:?}", from.elapsed());
    }
}
