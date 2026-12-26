//! The date and time in a picture or a video: white on a dark plate that lets a little of what is below through, so that it can
//! be read on anything. It is drawn into pixels of its own with premultiplied alpha, because a picture takes it on the
//! processor and a video on the GPU.

use crate::geometry::Rect;
use crate::pixels::{Bitmap, Premultiplied, Surface};
use crate::strings::{self, Language};
use crate::text::{self, Font};

/// Below that nobody could read it.
const SMALLEST: i32 = 8;
const PLATE: f32 = 0.6;

/// Where the date and time go in a picture or a video. In the order of the settings: from left to right, first at the top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum StampPlace {
    #[default]
    None,
    TopLeft,
    Top,
    TopRight,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl StampPlace {
    pub const ALL: [StampPlace; 7] = [
        StampPlace::None,
        StampPlace::TopLeft,
        StampPlace::Top,
        StampPlace::TopRight,
        StampPlace::BottomLeft,
        StampPlace::Bottom,
        StampPlace::BottomRight,
    ];
}

/// Local time, as a clock on the wall shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Moment {
    /// As people write it in the language of the interface.
    pub fn text(&self) -> String {
        let Moment { year, month, day, hour, minute, second } = *self;
        let date = match strings::language() {
            Language::English => format!("{year:04}-{month:02}-{day:02}"),
            Language::Japanese => format!("{year:04}/{month:02}/{day:02}"),
            Language::Vietnamese => format!("{day:02}/{month:02}/{year:04}"),
        };
        format!("{date}  {hour:02}:{minute:02}:{second:02}")
    }

    /// For the names of files, which are sorted by it.
    pub fn file_name(&self) -> String {
        let Moment { year, month, day, hour, minute, second } = *self;
        format!("{year:04}-{month:02}-{day:02}_{hour:02}-{minute:02}-{second:02}")
    }
}

pub struct Stamp {
    place: StampPlace,
    pub time: Moment,
    rect: Rect,
    pixels: Vec<u32>,
    text: String,
    font: i32,
}

impl Stamp {
    pub fn new(place: StampPlace, time: Moment) -> Self {
        Self { place, time, rect: Rect::default(), pixels: Vec::new(), text: String::new(), font: 0 }
    }

    /// Where it is, or empty: there is to be none, or the area has no room for it.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// Moves it to its place in an area, smaller than usual where there is little room. Returns whether its pixels changed.
    pub fn fit(&mut self, area: Rect, scale: f32) -> bool {
        self.rect = Rect::default();
        if self.place == StampPlace::None || area.is_empty() {
            return false;
        }
        let text = self.time.text();
        for size in (SMALLEST..=SMALLEST.max((14.0 * scale) as i32)).rev() {
            let font = Font::typed(size);
            let margin = size * 3 / 4;
            let (w, h) = (text::width(&text, font) + size * 5 / 4, text::line_height(font) + size / 2);
            if w + 2 * margin > area.width() || h + 2 * margin > area.height() {
                continue;
            }
            let x = match self.place {
                StampPlace::TopLeft | StampPlace::BottomLeft => area.l + margin,
                StampPlace::Top | StampPlace::Bottom => area.l + (area.width() - w) / 2,
                _ => area.r - margin - w,
            };
            let top = matches!(self.place, StampPlace::TopLeft | StampPlace::Top | StampPlace::TopRight);
            self.rect = Rect::from_size(x, if top { area.t + margin } else { area.b - margin - h }, w, h);
            if text == self.text && size == self.font {
                return false;
            }
            self.pixels = render(&text, font, w, h);
            (self.text, self.font) = (text, size);
            return true;
        }
        false
    }

    pub fn draw(&self, s: &mut Surface) {
        let r = self.rect.intersect(s.area());
        for y in r.t..r.b {
            let start = ((y - self.rect.t) * self.rect.width() + r.l - self.rect.l) as usize;
            for (to, &from) in s.row(r.l, y, r.width()).iter_mut().zip(&self.pixels[start..]) {
                *to = Premultiplied(from).over(*to);
            }
        }
    }

    /// Draws it into a picture that is about to be copied or saved, and takes it out again afterwards.
    pub fn while_on<R>(&self, picture: &mut Bitmap, copy: impl FnOnce(&Bitmap) -> R) -> R {
        let r = self.rect.intersect(picture.bounds());
        let before: Vec<u32> = (r.t..r.b).flat_map(|y| picture.row(r.l, y, r.width()).to_vec()).collect();
        self.draw(&mut picture.surface());
        let result = copy(picture);
        for (y, row) in (r.t..r.b).zip(before.chunks_exact(r.width().max(1) as usize)) {
            picture.surface().row(r.l, y, r.width()).copy_from_slice(row);
        }
        result
    }
}

fn render(text: &str, font: Font, w: i32, h: i32) -> Vec<u32> {
    let mut drawn = Bitmap::new(w, h);
    text::draw(&mut drawn.surface(), text, font.px * 5 / 8, text::centre(0, h, font), font, 0xFFFF_FFFF);
    let (width, height) = (w as f32, h as f32);
    let radius = height / 4.0;
    for (i, pixel) in drawn.iter_mut().enumerate() {
        let (x, y) = ((i as i32 % w) as f32 + 0.5, (i as i32 / w) as f32 + 0.5);
        // How far beyond the straight part of the edge, in the corners.
        let dx = ((x - width / 2.0).abs() - width / 2.0 + radius).max(0.0);
        let dy = ((y - height / 2.0).abs() - height / 2.0 + radius).max(0.0);
        let inside = (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
        let white = *pixel & 255;
        let alpha = (white as f32 + (255 - white) as f32 * inside * PLATE + 0.5) as u32;
        *pixel = (alpha << 24) | (white * 0x01_0101);
    }
    drawn.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;

    pub const TIME: Moment = Moment { year: 2026, month: 12, day: 24, hour: 9, minute: 5, second: 7 };

    #[test]
    fn date_and_time_are_written_as_the_language_does() {
        for (language, expected) in [
            (Language::Vietnamese, "24/12/2026  09:05:07"),
            (Language::English, "2026-12-24  09:05:07"),
            (Language::Japanese, "2026/12/24  09:05:07"),
        ] {
            strings::set_language(language);
            assert_eq!(TIME.text(), expected);
        }
        assert_eq!(TIME.file_name(), "2026-12-24_09-05-07");
    }

    #[test]
    fn there_are_three_places_at_the_top_and_three_at_the_bottom() {
        for scale in [1.0, 1.5, 2.25] {
            let area = Rect::new(100, 50, 1380, 770);
            let mut middles = Vec::new();
            for place in &StampPlace::ALL[1..] {
                let mut stamp = Stamp::new(*place, TIME);
                assert!(stamp.fit(area, scale));
                assert!(area.inflate(-(8.0 * scale) as i32).contains_rect(stamp.rect()), "{place:?}: {:?}", stamp.rect());
                assert_eq!(stamp.pixels().len() as i32, stamp.rect().width() * stamp.rect().height());
                middles.push(((stamp.rect().l + stamp.rect().r) / 2, (stamp.rect().t + stamp.rect().b) / 2));
            }
            for (row, three) in middles.chunks(3).enumerate() {
                assert!(three.iter().all(|m| (m.1 < 400) == (row == 0)));
                assert!(three[0].0 < 420 && (three[1].0 - 740).abs() <= 1 && three[2].0 > 1060);
            }
        }
    }

    #[test]
    fn it_gets_smaller_in_a_small_area_and_is_left_out_where_nobody_could_read_it() {
        let mut stamp = Stamp::new(StampPlace::TopLeft, TIME);
        stamp.fit(Rect::new(0, 0, 600, 400), 1.5);
        let usual = stamp.rect();
        stamp.fit(Rect::new(0, 0, 160, 60), 1.5);
        assert!(!stamp.rect().is_empty() && stamp.rect().width() < usual.width() && stamp.rect().height() < usual.height());
        for none in [Rect::new(0, 0, 60, 60), Rect::new(0, 0, 600, 12)] {
            stamp.fit(none, 1.5);
            assert!(stamp.rect().is_empty());
        }
        let mut none = Stamp::new(StampPlace::None, TIME);
        assert!(!none.fit(Rect::new(0, 0, 600, 400), 1.0) && none.rect().is_empty());
    }

    #[test]
    fn its_pixels_are_made_anew_only_when_they_look_different() {
        let mut stamp = Stamp::new(StampPlace::TopLeft, TIME);
        let area = Rect::new(0, 0, 600, 400);
        assert!(stamp.fit(area, 1.0));
        assert!(!stamp.fit(Rect::new(50, 50, 900, 400), 1.0)); // elsewhere
        stamp.time.second += 1;
        assert!(stamp.fit(area, 1.0));
        assert!(stamp.fit(area, 2.0));
    }

    /// The overlay stays open when the clipboard is busy or no file is chosen, so its picture must not keep the time.
    #[test]
    fn it_is_in_a_picture_only_while_that_is_copied() {
        let mut picture = Bitmap::new(640, 360);
        picture.iter_mut().enumerate().for_each(|(i, p)| *p = (i as u32).wrapping_mul(2_654_435_761) >> 8);
        let before = picture.to_vec();
        for place in &StampPlace::ALL[1..] {
            let mut stamp = Stamp::new(*place, TIME);
            stamp.fit(Rect::new(100, 60, 500, 300), 1.0);
            let with = stamp.while_on(&mut picture, |p| p.to_vec());
            let changed: Vec<i32> = (0..with.len() as i32).filter(|&i| with[i as usize] != before[i as usize]).collect();
            assert!(changed.iter().all(|i| stamp.rect().contains(Point::new(i % 640, i / 640))));
            assert!(changed.len() > stamp.pixels().len() * 9 / 10);
            assert!(before == picture[..]);
        }
        assert!(Stamp::new(StampPlace::None, TIME).while_on(&mut picture, |p| p.to_vec()) == before);
    }

    #[test]
    fn it_can_be_read_on_light_and_on_dark() {
        for below in [0x00FF_FFFF, 0] {
            let mut picture = Bitmap::new(420, 120);
            picture.fill(below);
            let mut stamp = Stamp::new(StampPlace::BottomRight, TIME);
            stamp.fit(picture.bounds(), 1.5);
            stamp.draw(&mut picture.surface());
            let r = stamp.rect();
            let greys = || (r.t + 3..r.b - 3).flat_map(|y| picture.row(r.l + 8, y, r.width() - 16)).map(|p| p & 255);
            assert!(greys().max().unwrap() > 240 && greys().min().unwrap() < 110);
        }
    }
}
