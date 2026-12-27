//! The frames of a video: pictures of the area, with the pointer, the marks of clicks and the time painted over them.

use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::click_rings::{self, ClickRings};
use snaplite_core::recording::frame;
use snaplite_core::recording::plan::VideoPlan;
use snaplite_core::stamp::{Stamp, StampPlace};
use snaplite_core::strings;
use snaplite_core::watermark::Watermark;

use super::super::local_time;
use super::super::picture::Picture;
use super::super::screen::{self, Pointer};
use super::super::x::x;
use super::gst::{Element, Pipeline, Sample};
use super::screencast::Permission;
use crate::trace;

/// How long the desktop may take for the first picture.
const PATIENCE: Duration = Duration::from_secs(5);

/// A few pictures that go around: from here to the encoder, and back when it is done with them. When none is here, it is busy.
pub struct Frames {
    all: Vec<Picture>,
    free: Receiver<usize>,
    back: Sender<usize>,
}

/// Brings a picture back when the encoder drops it.
struct Loan(Sender<usize>, usize);

impl Drop for Loan {
    fn drop(&mut self) {
        let _ = self.0.send(self.1);
    }
}

impl Frames {
    fn new(count: usize, make: impl Fn() -> Picture) -> Self {
        let (back, free) = mpsc::channel();
        (0..count).for_each(|i| _ = back.send(i));
        Self { all: (0..count).map(|_| make()).collect(), free, back }
    }

    /// One that nobody reads any more, and what to drop once it may be used again.
    pub fn next(&mut self) -> Option<(&mut Picture, Box<dyn Send>)> {
        let index = self.free.try_recv().ok()?;
        Some((&mut self.all[index], Box::new(Loan(self.back.clone(), index))))
    }
}

/// A monitor as the desktop on Wayland shows it to programs that may see it.
struct Shown {
    pipeline: Pipeline,
    pictures: Element,
    /// On the screen as X11 has it.
    monitor: Rect,
    latest: Option<Sample>,
}

impl Shown {
    fn new(file: &OwnedFd, stream: u32, monitor: Rect) -> Result<Self, String> {
        let pipeline = Pipeline::new(&format!(
            "pipewiresrc fd={} path={stream} do-timestamp=true ! videoconvert ! video/x-raw,format=BGRx \
             ! appsink name=pictures max-buffers=1 drop=true sync=false",
            file.as_raw_fd()
        ))?;
        let pictures = pipeline.element(c"pictures").ok_or("there is no way to see the screen")?;
        pipeline.play()?;
        Ok(Self { pipeline, pictures, monitor, latest: None })
    }

    /// Takes the newest picture. The desktop sends one only when something has changed.
    fn update(&mut self, patience: Duration) {
        while let Some(new) = self.pictures.pull(if self.latest.is_none() { patience } else { Duration::ZERO }) {
            self.latest = Some(new);
        }
    }

    fn size(&self) -> (i32, i32) {
        self.latest.as_ref().and_then(Sample::size).unwrap_or((self.monitor.width(), self.monitor.height()))
    }

    /// Copies what it shows of an area. `ratio` is how many pixels a picture has for each of the screen.
    fn copy(&self, area: Rect, ratio: f32, to: &mut Bitmap) {
        let ((w, h), all) = (self.size(), enlarged(self.monitor, ratio));
        let seen = all.intersect(area);
        let Some(latest) = &self.latest else { return };
        latest.read(|bytes, stride| {
            for y in seen.t..seen.b {
                let row = &bytes[((y - all.t) as i64 * h as i64 / all.height() as i64) as usize * stride..][..w as usize * 4];
                let row = row.as_chunks::<4>().0;
                let mut surface = to.surface();
                let to = surface.row(seen.l - area.l, y - area.t, seen.width());
                if w == all.width() {
                    to.iter_mut().zip(&row[(seen.l - all.l) as usize..]).for_each(|(to, &from)| *to = u32::from_le_bytes(from));
                } else {
                    // Monitors with different scales, of which one video can only have one.
                    let from = |x: i32| row[((x - all.l) as i64 * w as i64 / all.width() as i64) as usize];
                    to.iter_mut().zip(seen.l..).for_each(|(to, x)| *to = u32::from_le_bytes(from(x)));
                }
            }
        });
    }
}

fn enlarged(r: Rect, ratio: f32) -> Rect {
    let at = |v: i32| (v as f32 * ratio).round() as i32;
    Rect::new(at(r.l), at(r.t), at(r.r), at(r.b))
}

enum Screen {
    X11,
    Wayland {
        monitors: Vec<Shown>,
        ratio: f32,
        /// Closed when all of them are gone.
        _file: OwnedFd,
    },
}

/// What to paint over every picture.
pub struct Extras {
    pub pointer: bool,
    /// The clicks, if they are to be marked.
    pub rings: Option<Arc<ClickRings>>,
    /// What is all over it, if anything.
    pub watermark: Watermark,
    pub stamp: StampPlace,
}

pub struct Source {
    screen: Screen,
    /// What is recorded, in pixels of the pictures.
    pub plan: VideoPlan,
    extras: Extras,
    stamp: Stamp,
    /// The ring of a click, once for every step of its way.
    ring: Vec<Vec<u32>>,
    ring_size: i32,
    scale: f32,
}

impl Source {
    /// `area` is on the screen. On Wayland this waits for the first picture.
    pub fn new(area: Rect, permission: Option<Permission>, extras: Extras) -> Result<Self, String> {
        let (all, scale) = (screen::all(), x().scale);
        let (screen, plan, scale) = match permission {
            None => (Screen::X11, VideoPlan::new(area, all), scale),
            Some(Permission { file, streams }) => {
                let mut monitors = Vec::new();
                for (stream, monitor) in streams.into_iter().filter(|s| s.1.intersects(area)) {
                    let mut shown = Shown::new(&file, stream, monitor)?;
                    shown.update(PATIENCE);
                    if shown.latest.is_none() {
                        let why = shown.pipeline.error().unwrap_or_default();
                        return Err(format!("{} {why}", strings::screen_unreadable()));
                    }
                    trace::mark(&format!("pictures of {:?} for the monitor {monitor:?}", shown.size()));
                    monitors.push(shown);
                }
                let ratio = monitors.iter().map(|m| m.size().0 as f32 / m.monitor.width() as f32).fold(0.0, f32::max);
                let plan = VideoPlan::new(enlarged(area, ratio), enlarged(all, ratio));
                (Screen::Wayland { monitors, ratio, _file: file }, plan, scale * ratio)
            }
        };
        let ring_size = click_rings::size_of(scale);
        let draw = |step| {
            let mut pixels = vec![0; (ring_size * ring_size) as usize];
            click_rings::draw(&mut pixels, ring_size, step, scale);
            pixels
        };
        let ring = if extras.rings.is_some() { (0..click_rings::STEPS).map(draw).collect() } else { Vec::new() };
        let stamp = Stamp::new(extras.stamp, Default::default());
        // Every pixel costs the processor something, so nothing is enlarged.
        Ok(Self { screen, plan: plan.not_enlarged(), extras, stamp, ring, ring_size, scale })
    }

    /// Pictures of the right size for [`fill`](Self::fill).
    pub fn frames(&self, count: usize) -> Frames {
        let (w, h) = (self.plan.source.width(), self.plan.source.height());
        // Those of X11 are written by the screen itself.
        Frames::new(count, || if matches!(self.screen, Screen::X11) { Picture::new(w, h) } else { Picture::private(w, h) })
    }

    /// Takes what is new, so that nothing old is shown later. Returns false when there is nothing more to see.
    pub fn update(&mut self) -> bool {
        let Screen::Wayland { monitors, .. } = &mut self.screen else { return true };
        monitors.iter_mut().for_each(|m| m.update(Duration::ZERO));
        !monitors.iter().any(|m| m.pipeline.is_over())
    }

    /// Makes a picture show the screen as it is now. Returns false when that is not possible any more.
    pub fn fill(&mut self, picture: &mut Picture, moment: i64) -> bool {
        let area = self.plan.source;
        match &self.screen {
            Screen::X11 => {
                // Asked for before the picture, which takes longer.
                let pointer = if self.extras.pointer { Pointer::read() } else { None };
                if !picture.take(x().root, Point::new(area.l, area.t)) {
                    return false;
                }
                if let Some(pointer) = pointer {
                    pointer.draw(&mut picture.bitmap, area);
                }
            }
            Screen::Wayland { monitors, ratio, .. } => {
                if !monitors.iter().any(|m| enlarged(m.monitor, *ratio).contains_rect(area)) {
                    picture.bitmap.fill(0);
                }
                monitors.iter().for_each(|m| m.copy(area, *ratio, &mut picture.bitmap));
            }
        }
        self.draw_rings(&mut picture.bitmap, moment);
        self.extras.watermark.fit(picture.bitmap.bounds(), self.scale);
        self.extras.watermark.draw(&mut picture.bitmap.surface());
        self.draw_time(&mut picture.bitmap);
        true
    }

    fn draw_rings(&self, picture: &mut Bitmap, moment: i64) {
        let mut rings = [(Point::default(), 0); click_rings::MOST];
        let count = self.extras.rings.as_ref().map_or(0, |r| r.at(moment, &mut rings));
        let as_seen = VideoPlan { width: self.plan.source.width(), height: self.plan.source.height(), ..self.plan };
        for &(at, step) in &rings[..count] {
            screen::lay_over(picture, &self.ring[step as usize], frame::ring_rect(as_seen, at, self.ring_size));
        }
    }

    /// The time of day. Its picture is made anew once a second.
    fn draw_time(&mut self, picture: &mut Bitmap) {
        if self.extras.stamp == StampPlace::None {
            return;
        }
        let time = local_time();
        if self.stamp.time != time {
            self.stamp.time = time;
            self.stamp.fit(picture.bounds(), self.scale);
        }
        self.stamp.draw(&mut picture.surface());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_used_again_only_after_the_encoder_has_dropped_it() {
        let mut frames = Frames::new(2, || Picture::private(4, 4));
        let first = frames.next().unwrap().1;
        let second = frames.next().unwrap().1;
        assert!(frames.next().is_none());
        drop(second);
        let again = frames.next().map(|f| f.1);
        assert!(again.is_some() && frames.next().is_none());
        drop((first, again));
        assert!(frames.next().is_some());
    }
}
