//! What the long pictures of every system have in common: the picture that grows, and the bar that says so. Taking looks at the
//! screen and showing the bar are left to the system.

use std::time::{Duration, Instant};

use snaplite_core::geometry::Point;
use snaplite_core::pixels::{Bitmap, Surface};
use snaplite_core::scroll::Stitcher;
use snaplite_core::scroll::bar::{Progress, ScrollBar, ScrollButton};
use snaplite_core::stamp::Stamp;

use crate::platform::local_time;
use crate::state::settings;

/// How long the overlay takes to be gone from the screen, in milliseconds.
pub const FIRST_LOOK_MS: u32 = 250;
/// From one look to the next. The user scrolls less than the area is high in this time, or is told to be slower.
pub const NEXT_LOOK_MS: u32 = 80;

/// The bar comes where the button that began it was: the second half of a double click there must not end it.
const TOO_SOON: Duration = Duration::from_millis(500);

pub struct Scrolling {
    long: Option<Stitcher>,
    pub bar: ScrollBar,
    progress: Progress,
    hover: Option<ScrollButton>,
    pressed: Option<ScrollButton>,
    since: Instant,
}

impl Scrolling {
    pub fn new(scale: f32) -> Self {
        let bar = ScrollBar::new(scale);
        Self { long: None, bar, progress: Progress::default(), hover: None, pressed: None, since: Instant::now() }
    }

    /// Another look at the area. Returns whether the bar says something else now.
    pub fn look(&mut self, picture: &Bitmap) -> bool {
        let Some(long) = &mut self.long else {
            self.long = Some(Stitcher::new(picture));
            return false;
        };
        let step = long.add(picture);
        let progress = self.progress.after(step, long.height());
        std::mem::replace(&mut self.progress, progress) != progress
    }

    /// Whether there is no room for more.
    pub fn is_full(&self) -> bool {
        matches!(self.progress, Progress::Full(_))
    }

    pub fn paint(&self, s: &mut Surface) {
        self.bar.paint(s, self.progress, self.hover);
    }

    /// The mouse is at a point of the bar, or gone from it. Returns whether another button is lit now.
    pub fn hover(&mut self, at: Option<Point>) -> bool {
        let over = at.and_then(|p| self.bar.button_at(p));
        std::mem::replace(&mut self.hover, over) != over
    }

    pub fn is_over_button(&self) -> bool {
        self.hover.is_some()
    }

    pub fn press(&mut self, at: Point) {
        self.pressed = if self.since.elapsed() < TOO_SOON { None } else { self.bar.button_at(at) };
    }

    /// Returns the button that was clicked.
    pub fn release(&mut self, at: Point) -> Option<ScrollButton> {
        self.pressed.take().filter(|&button| self.bar.button_at(at) == Some(button))
    }

    /// The long picture, with the date and the watermark that every picture gets. `None` before the first look.
    pub fn finish(self) -> Option<Bitmap> {
        let mut picture = self.long?.finish();
        let (all, scale) = (picture.bounds(), self.bar.scale);
        let (place, mut watermark) = settings(|s| (s.image_stamp, s.watermark()));
        let mut stamp = Stamp::new(place, local_time());
        stamp.fit(all, scale);
        watermark.fit(all, scale);
        watermark.draw(&mut picture.surface());
        stamp.draw(&mut picture.surface());
        Some(picture)
    }
}
