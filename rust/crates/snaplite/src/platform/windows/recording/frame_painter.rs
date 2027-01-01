//! Draws the latest picture into a frame of the video on the GPU, and the mouse pointer, the marks of its clicks and the time over
//! it: every frame has the pointer in its own place, however rarely the screen itself is refreshed. A plain copy of the picture will
//! not do, although it looks the same: with NVIDIA's encoder, a frame that was copied showed what was drawn into the picture after
//! the copy, in most frames of the first 200 ms.

use std::sync::Arc;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::recording::click_rings::{self, ClickRings};
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::frame::{self, MAX_STEPS};
use snaplite_core::recording::plan::VideoPlan;
use snaplite_core::recording::pointer_path::PointerPath;
use snaplite_core::stamp::{Stamp, StampPlace};
use snaplite_core::watermark::Watermark;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Graphics::Direct3D11::{ID3D11BlendState, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11Texture2D};
use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, GetIconInfo, HICON, ICONINFO};
use windows::core::Result;

use super::super::dib::Dib;
use super::super::{moment_of, now};
use super::gpu::{self, Brush, Drawing, Gpu, View};

/// A look of the pointer, by the number that Windows has for it.
pub type Cursor = isize;

/// What to draw over every picture.
#[derive(Default)]
pub struct Extras {
    /// The way of the pointer, if it is to be drawn.
    pub path: Option<Arc<PointerPath<Cursor>>>,
    /// The clicks, if they are to be marked.
    pub rings: Option<Arc<ClickRings>>,
    /// What is over the corners of a window, and where. Under everything else.
    pub covers: Vec<(Rect, Vec<u32>)>,
    /// What is all over it, if anything.
    pub watermark: Watermark,
    /// Where the date and time go, if at all.
    pub stamp: StampPlace,
}

/// The pointer that was drawn last.
#[derive(Default)]
struct Pointer {
    cursor: Cursor,
    hotspot: Point,
    /// In the video.
    size: (i32, i32),
    /// As it looks on black and on white, once for every step of its animation.
    steps: Vec<(View, View)>,
}

pub struct FramePainter {
    gpu: Gpu,
    plan: VideoPlan,
    extras: Extras,
    drawing: Drawing,
    picture: View,
    plain: Brush,
    pointer_brush: Brush,
    exact: ID3D11SamplerState,
    sampler: ID3D11SamplerState,
    blending: ID3D11BlendState,
    pointer: Pointer,
    /// The ring of a click, once for every step of its way.
    ring: Vec<View>,
    ring_size: i32,
    covers: Vec<(Rect, View)>,
    /// All over the picture.
    watermark: Option<View>,
    stamp: Stamp,
    stamped: Option<View>,
    second: i64,
    /// What to add to a moment for the time of day.
    time_of_day: i64,
    /// Of the monitor, in the video.
    scale: f32,
}

impl FramePainter {
    /// `picture` is a texture of the video's size, `screen_scale` that of the monitor: 1.5 for 150 %.
    pub fn new(gpu: &Gpu, plan: VideoPlan, picture: &ID3D11Texture2D, mut extras: Extras, screen_scale: f32) -> Result<Self> {
        let scale = screen_scale * frame::video_scale(plan).0;
        let (mut ring, ring_size) = (Vec::new(), click_rings::size_of(scale));
        if extras.rings.is_some() {
            let mut pixels = vec![0; ring_size as usize * ring_size as usize];
            for step in 0..click_rings::STEPS {
                click_rings::draw(&mut pixels, ring_size, step, scale);
                ring.push(gpu.picture(&pixels, ring_size)?);
            }
        }
        let covers = extras.covers.iter().map(|(place, cover)| Ok((*place, gpu.picture(cover, place.width())?)));
        let covers = covers.collect::<Result<_>>()?;
        extras.watermark.fit(Rect::from_size(0, 0, plan.width, plan.height), scale);
        let watermark = (!extras.watermark.is_empty()).then(|| gpu.picture(&extras.watermark.layer(), plan.width)).transpose()?;
        Ok(Self {
            gpu: gpu.clone(),
            plan,
            drawing: Drawing::new(gpu)?,
            picture: gpu.view(picture)?,
            plain: gpu::plain(gpu)?,
            pointer_brush: gpu::pointer(gpu)?,
            exact: gpu.sampler(false)?,
            sampler: gpu.sampler(plan.is_reduced())?,
            blending: gpu.blending()?,
            pointer: Pointer::default(),
            ring,
            ring_size,
            covers,
            watermark,
            stamp: Stamp::new(extras.stamp, Default::default()),
            stamped: None,
            second: 0,
            time_of_day: local_ticks() - now(),
            scale,
            extras,
        })
    }

    /// `frame` is a texture of the video's size, or an array of them, and `moment` when the pointer was where it is drawn.
    pub fn paint(&mut self, frame: &ID3D11Texture2D, slice: u32, moment: i64) -> Result<()> {
        let target = self.gpu.target(frame, slice)?;
        let whole = Rect::from_size(0, 0, self.plan.width, self.plan.height);
        self.drawing.over(&target, whole, &[&self.picture], &self.exact, &self.plain);
        if !self.covers.is_empty() {
            self.drawing.blend(Some(&self.blending));
            for (place, cover) in &self.covers {
                self.drawing.over(&target, *place, &[cover], &self.exact, &self.plain);
            }
            self.drawing.blend(None);
        }
        self.draw_pointer(&target, moment)?;
        self.draw_rings(&target, moment);
        if let Some(watermark) = &self.watermark {
            self.drawing.blend(Some(&self.blending));
            self.drawing.over(&target, whole, &[watermark], &self.exact, &self.plain);
            self.drawing.blend(None);
        }
        self.draw_time(&target, moment)?;
        self.gpu.run(&self.drawing.finish()?);
        Ok(())
    }

    fn draw_pointer(&mut self, target: &ID3D11RenderTargetView, moment: i64) -> Result<()> {
        let Some((at, cursor)) = self.extras.path.as_ref().and_then(|p| p.at(moment)) else { return Ok(()) };
        if cursor != self.pointer.cursor {
            self.pointer = self.load(cursor)?;
        }
        let p = &self.pointer;
        if !p.steps.is_empty() {
            let (on_black, on_white) = &p.steps[frame::animation_step(moment, p.steps.len())];
            let place = frame::pointer_rect(self.plan, at, p.hotspot, p.size);
            self.drawing.over(target, place, &[&self.picture, on_black, on_white], &self.sampler, &self.pointer_brush);
        }
        Ok(())
    }

    fn draw_rings(&self, target: &ID3D11RenderTargetView, moment: i64) {
        let mut rings = [(Point::default(), 0); click_rings::MOST];
        let count = self.extras.rings.as_ref().map_or(0, |r| r.at(moment, &mut rings));
        if count == 0 {
            return;
        }
        self.drawing.blend(Some(&self.blending));
        for &(at, step) in &rings[..count] {
            let place = frame::ring_rect(self.plan, at, self.ring_size);
            self.drawing.over(target, place, &[&self.ring[step as usize]], &self.exact, &self.plain);
        }
        self.drawing.blend(None);
    }

    /// The time of day at that moment. Its picture is made anew once a second.
    fn draw_time(&mut self, target: &ID3D11RenderTargetView, moment: i64) -> Result<()> {
        let second = (moment + self.time_of_day) / SECOND;
        if second != self.second {
            self.second = second;
            self.stamp.time = moment_of(system_time(second * SECOND));
            if self.stamp.fit(Rect::from_size(0, 0, self.plan.width, self.plan.height), self.scale) {
                self.stamped = Some(self.gpu.picture(self.stamp.pixels(), self.stamp.rect().width())?);
            }
        }
        if let Some(stamped) = &self.stamped
            && !self.stamp.rect().is_empty()
        {
            self.drawing.blend(Some(&self.blending));
            self.drawing.over(target, self.stamp.rect(), &[stamped], &self.exact, &self.plain);
            self.drawing.blend(None);
        }
        Ok(())
    }

    /// The pointer belongs to another app and may be gone by now; then there is none until the next one.
    fn load(&self, cursor: Cursor) -> Result<Pointer> {
        let mut pointer = Pointer { cursor, ..Default::default() };
        let icon = HICON(cursor as *mut _);
        let Some((width, height, hotspot)) = measure(icon) else { return Ok(pointer) };
        pointer.hotspot = hotspot;
        pointer.size = frame::pointer_size(self.plan, width, height);
        let (Some(mut black), Some(mut white)) = (Dib::new(width, height), Dib::new(width, height)) else { return Ok(pointer) };
        let draw = |on: &mut Dib, back: u32, step: usize| {
            let bounds = on.bitmap.bounds();
            on.bitmap.surface().fill(bounds, back);
            let drawn = unsafe { DrawIconEx(on.dc(), 0, 0, icon, 0, 0, step as u32, None, DI_NORMAL) }.is_ok();
            on.finish();
            drawn
        };
        let mut first = Vec::new();
        for step in 0..MAX_STEPS {
            if !draw(&mut black, 0xFF00_0000, step) || !draw(&mut white, 0xFFFF_FFFF, step) {
                break;
            }
            // Windows draws a pointer that is not animated for any step.
            if step == 0 {
                first = black.bitmap.to_vec();
            } else if step == 1 && first[..] == black.bitmap[..] {
                break;
            }
            pointer.steps.push((self.gpu.picture(&black.bitmap, width)?, self.gpu.picture(&white.bitmap, width)?));
        }
        Ok(pointer)
    }
}

/// The width and height of a pointer and its hotspot.
pub fn measure(icon: HICON) -> Option<(i32, i32, Point)> {
    let (mut info, mut bitmap) = (ICONINFO::default(), BITMAP::default());
    // SAFETY: the two pictures that come with the icon are freed.
    unsafe {
        GetIconInfo(icon, &mut info).ok()?;
        let has_color = !info.hbmColor.is_invalid();
        let picture = if has_color { info.hbmColor } else { info.hbmMask };
        let known = GetObjectW(picture.into(), size_of::<BITMAP>() as i32, Some((&raw mut bitmap).cast())) != 0;
        for part in [info.hbmMask, info.hbmColor].into_iter().filter(|p| !p.is_invalid()) {
            let _ = DeleteObject(part.into());
        }
        // Without a colour bitmap, the mask holds two pictures, one above the other.
        let (width, height) = (bitmap.bmWidth, if has_color { bitmap.bmHeight } else { bitmap.bmHeight / 2 });
        (known && width > 0 && height > 0).then(|| (width, height, Point::new(info.xHotspot as i32, info.yHotspot as i32)))
    }
}

/// The time on the clock of the user, in the units of [`now`].
fn local_ticks() -> i64 {
    let mut time = FILETIME::default();
    let _ = unsafe { SystemTimeToFileTime(&GetLocalTime(), &mut time) };
    (time.dwHighDateTime as i64) << 32 | time.dwLowDateTime as i64
}

/// The time on the clock of the user at a moment.
#[cfg(test)]
pub fn time_at(moment: i64) -> snaplite_core::stamp::Moment {
    moment_of(system_time(moment + local_ticks() - now()))
}

fn system_time(ticks: i64) -> SYSTEMTIME {
    let mut time = SYSTEMTIME::default();
    let ticks = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let _ = unsafe { FileTimeToSystemTime(&ticks, &mut time) };
    time
}
