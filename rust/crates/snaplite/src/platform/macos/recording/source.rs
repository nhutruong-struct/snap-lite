//! The frames of a video: pictures of the area as ScreenCaptureKit makes them, already as large as the video, with the marks of clicks,
//! the pointer and the time painted over them. The sound of the computer and of the microphone comes the same way.

use std::collections::VecDeque;
use std::ptr::{NonNull, null_mut};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use block2::RcBlock;
use dispatch2::{DispatchQoS, DispatchQueue, DispatchRetained, GlobalQueueIdentifier};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send};
use objc2_core_foundation::{CFDictionary, CFGetRetainCount, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::kCGColorSpaceSRGB;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVAttachmentMode, CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferPool, CVPixelBufferUnlockBaseAddress,
    kCVImageBufferCGColorSpaceKey, kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferColorPrimariesKey,
    kCVImageBufferTransferFunction_ITU_R_709_2, kCVImageBufferTransferFunctionKey, kCVPixelBufferHeightKey,
    kCVPixelBufferIOSurfacePropertiesKey, kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSArray, NSError, NSObjectProtocol};
use objc2_screen_capture_kit::{
    SCContentFilter, SCStream, SCStreamConfiguration, SCStreamDelegate, SCStreamErrorCode, SCStreamOutput, SCStreamOutputType,
};
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::pixels::{Bitmap, Premultiplied, Surface};
use snaplite_core::recording::click_rings::{self, ClickRings};
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::frame;
use snaplite_core::recording::mixer::{CHANNELS, RATE};
use snaplite_core::recording::plan::VideoPlan;
use snaplite_core::stamp::{Moment, Stamp, StampPlace};
use snaplite_core::watermark::Watermark;

use super::super::screen::{self, Display};
use super::super::{local_time, now};
use super::audio::{AudioCapture, Device, Heard};
use super::pointer::{Look, Pointer};
use crate::trace;

/// How long macOS has to begin.
const PATIENCE: Duration = Duration::from_secs(5);
/// Pictures that ScreenCaptureKit has, the most that it takes. The encoder keeps some of them for a moment.
const PICTURES: isize = 8;
/// Of those, as many wait here until it is known which of them belongs into the next frame.
const WAITING: usize = 4;
/// Pictures a second at most, more than any video has: asked for just as many as the display shows, macOS leaves some of them out.
const MOST_A_SECOND: i32 = 120;
/// So long after a moment, in 100 ns units, the picture of that moment has come. It takes up to 9 ms.
pub const LATENCY: i64 = SECOND / 50;

/// A picture that nobody changes any more.
#[derive(Clone)]
pub struct Picture(pub CFRetained<CVPixelBuffer>);

// SAFETY: its pixels are only read, or it is new and only one thread has it.
unsafe impl Send for Picture {}

impl Picture {
    /// Says that the colours are those of videos. Otherwise macOS changes them on the way into the file, and a player on another
    /// system, which takes them as they are, shows all of it too dark.
    fn new(pixels: CFRetained<CVPixelBuffer>) -> Self {
        // SAFETY: the names are those of the system, and the values belong to them.
        unsafe {
            pixels.remove_attachment(kCVImageBufferCGColorSpaceKey);
            for (name, value) in [
                (kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_709_2),
                (kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_ITU_R_709_2),
            ] {
                pixels.set_attachment(name, value, CVAttachmentMode::ShouldPropagate);
            }
        }
        Self(pixels)
    }
}

/// Why nothing comes any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    /// The user has pressed Stop in the menu bar of macOS.
    Stopped,
    Lost,
}

/// What ScreenCaptureKit has sent, on threads of its own.
struct Inbox {
    /// The newest ones, each with the moment since when the display shows it. One comes only when something has changed.
    pictures: Mutex<VecDeque<(i64, Picture)>>,
    gone: OnceLock<Gone>,
    speakers: Option<Arc<Heard>>,
    microphone: Option<Arc<Heard>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Arc<Inbox>]
    #[name = "SnapLiteReceiver"]
    struct Receiver;

    unsafe impl NSObjectProtocol for Receiver {}

    unsafe impl SCStreamDelegate for Receiver {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, error: &NSError) {
            let by_user = error.code() == SCStreamErrorCode::UserStopped.0;
            trace::mark(&format!("the stream has stopped: {} ({})", error.localizedDescription(), error.code()));
            let _ = self.ivars().gone.set(if by_user { Gone::Stopped } else { Gone::Lost });
        }
    }

    unsafe impl SCStreamOutput for Receiver {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn sent(&self, _: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            let inbox = self.ivars();
            match kind {
                SCStreamOutputType::Screen => {
                    // SAFETY: only reads. When nothing has changed there is no picture in it.
                    if let Some(picture) = unsafe { sample.image_buffer() } {
                        // SAFETY: only reads.
                        let shown = (unsafe { sample.presentation_time_stamp().seconds() } * SECOND as f64) as i64;
                        let mut pictures = inbox.pictures.lock().unwrap_or_else(PoisonError::into_inner);
                        pictures.push_back((shown, Picture::new(picture)));
                        if pictures.len() > WAITING {
                            pictures.pop_front();
                        }
                    }
                }
                SCStreamOutputType::Audio => inbox.speakers.iter().for_each(|h| h.add(sample)),
                SCStreamOutputType::Microphone => inbox.microphone.iter().for_each(|h| h.add(sample)),
                _ => {}
            }
        }
    }
);

/// What to paint over every picture.
pub struct Extras {
    /// Whether the pointer is in the video.
    pub pointer: bool,
    /// Its way, if SnapLite paints it; otherwise ScreenCaptureKit puts it in.
    pub painted: Option<Arc<Pointer>>,
    /// The clicks, if they are to be marked.
    pub rings: Option<Arc<ClickRings>>,
    /// What is over the corners of a window, and where. Under everything else.
    pub covers: Vec<(Rect, Vec<u32>)>,
    /// What is all over it, if anything.
    pub watermark: Watermark,
    pub stamp: StampPlace,
}

pub struct Source {
    pub plan: VideoPlan,
    stream: Retained<SCStream>,
    inbox: Arc<Inbox>,
    // Only borrowed by the stream.
    _receiver: Retained<Receiver>,
    _queues: [DispatchRetained<DispatchQueue>; 2],
    painter: Painter,
}

/// Paints over copies of the pictures.
pub struct Painter {
    plan: VideoPlan,
    /// Pictures of its own, to paint on.
    pool: CFRetained<CVPixelBufferPool>,
    own: Vec<Own>,
    /// What the frame before showed.
    last: Option<Content>,
    extras: Extras,
    stamp: Stamp,
    /// The ring of a click, once for every step of its way.
    ring: Vec<Vec<u32>>,
    ring_size: i32,
    /// Pixels of the video for each point of the screen.
    scale: f32,
}

/// A frame for the video.
pub enum Painted {
    New(Picture),
    /// It would show exactly what the one before showed.
    Same,
}

/// What a frame shows, to know whether the next one shows the same.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Content {
    /// The picture under it, by the moment since when the display showed it.
    shown: i64,
    pointer: Option<(Rect, Look)>,
    rings: [(Point, i32); click_rings::MOST],
    time: Moment,
}

/// A picture to paint on, and what is in it. Most frames differ from the one before only where the pointer is, so only that is
/// copied anew when it comes back from the encoder: a whole picture of a Retina display took 1.2 to 2.6 ms.
struct Own {
    picture: CFRetained<CVPixelBuffer>,
    /// The picture of macOS that was copied into it, by its moment, and the parts that were painted over that since.
    from: Option<i64>,
    painted: Vec<Rect>,
}

impl Own {
    /// Whether nobody else has it: the encoder lets go of a picture once it has read it.
    fn is_free(&self) -> bool {
        CFGetRetainCount(Some(&self.picture)) == 1
    }
}

/// Pictures of its own at most, which is more than the encoder keeps; beyond that, they are not used again.
const MOST_OWN: usize = 40;

impl Source {
    /// Begins to look at the display. `left_out` are the numbers of windows that must not be in the pictures.
    pub fn new(plan: VideoPlan, display: Display, left_out: &[isize], extras: Extras, sound: &AudioCapture) -> Result<Self, String> {
        let content = screen::content()?;
        let shown = screen::display_in(&content, display.id).ok_or("ScreenCaptureKit does not have the display")?;
        // The windows, not the app: macOS tells apps apart by their bundle id, so leaving out this process would leave out everything
        // of SnapLite, and pins belong into the video.
        // SAFETY: only reads.
        let windows: Vec<_> = unsafe { content.windows().iter().filter(|w| left_out.contains(&(w.windowID() as isize))).collect() };
        trace::mark(&format!("{} of {} windows are left out", windows.len(), left_out.len()));
        let inbox = Arc::new(Inbox {
            pictures: Mutex::default(),
            gone: OnceLock::new(),
            speakers: sound.heard(Device::Speakers),
            microphone: sound.heard(Device::Microphone),
        });
        let at_once = DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(DispatchQoS::UserInteractive));
        let queue = |name| DispatchQueue::new_with_target(name, None, Some(&at_once));
        let queues = [queue("SnapLite pictures"), queue("SnapLite sound")];

        // SAFETY: all values are of the kinds that macOS wants, and what the stream borrows is kept next to it.
        let (stream, receiver) = unsafe {
            let windows = NSArray::from_retained_slice(&windows);
            let filter = SCContentFilter::initWithDisplay_excludingWindows(SCContentFilter::alloc(), &shown, &windows);
            let how = how_to_record(plan, display, extras.pointer && extras.painted.is_none(), &inbox);
            let receiver: Retained<Receiver> = msg_send![super(Receiver::alloc().set_ivars(inbox.clone())), init];
            let to = ProtocolObject::from_ref(&*receiver);
            let hears = ProtocolObject::from_ref(&*receiver);
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &how, Some(to));
            let kinds = [
                (true, SCStreamOutputType::Screen, &queues[0]),
                (inbox.speakers.is_some(), SCStreamOutputType::Audio, &queues[1]),
                (inbox.microphone.is_some(), SCStreamOutputType::Microphone, &queues[1]),
            ];
            for (_, kind, queue) in kinds.iter().filter(|k| k.0) {
                let added = stream.addStreamOutput_type_sampleHandlerQueue_error(hears, *kind, Some(queue));
                added.map_err(|e| e.localizedDescription().to_string())?;
            }
            (stream, receiver)
        };
        begin(&stream)?;

        let painter = Painter::new(plan, display.scale as f32, extras)?;
        Ok(Self { plan, stream, inbox, _receiver: receiver, _queues: queues, painter })
    }

    pub fn has_picture(&self) -> bool {
        !self.inbox.pictures.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
    }

    /// Whether nothing more comes, and why.
    pub fn is_gone(&self) -> Option<Gone> {
        self.inbox.gone.get().copied()
    }

    /// The moment for the first frame: about [`LATENCY`] ago, and in the middle between two refreshes of the display. Frames that fall
    /// together with them would show now the picture before and now the one after, by chance.
    pub fn first_moment(&self) -> i64 {
        const REFRESH: i64 = SECOND / MOST_A_SECOND as i64;
        let about = now() - LATENCY;
        let shown = self.inbox.pictures.lock().unwrap_or_else(PoisonError::into_inner).back().map_or(about, |p| p.0);
        about - (about - shown - REFRESH / 2).rem_euclid(REFRESH)
    }

    /// What the display showed at a moment, and since when. By their own times, and not by when they come, the pictures make an
    /// even movement.
    fn shown_at(&self, moment: i64) -> Option<(i64, Picture)> {
        let mut pictures = self.inbox.pictures.lock().unwrap_or_else(PoisonError::into_inner);
        while pictures.get(1).is_some_and(|next| next.0 <= moment) {
            pictures.pop_front();
        }
        pictures.front().cloned()
    }

    /// The screen at a moment that is [`LATENCY`] ago, if it differs from the frame before or is `fresh`. `None` before the first
    /// picture, or when it cannot be painted on. `copy` is for somebody who keeps many of them: macOS has only a few.
    pub fn picture(&mut self, moment: i64, copy: bool, fresh: bool) -> Option<Painted> {
        let latest = self.shown_at(moment)?;
        self.painter.paint(latest, moment, copy, fresh)
    }
}

impl Painter {
    /// `scale` is that of the display: pixels for each point.
    pub fn new(plan: VideoPlan, scale: f32, extras: Extras) -> Result<Self, String> {
        let scale = scale * frame::video_scale(plan).0;
        let ring_size = click_rings::size_of(scale);
        let draw = |step| {
            let mut pixels = vec![0; (ring_size * ring_size) as usize];
            click_rings::draw(&mut pixels, ring_size, step, scale);
            pixels
        };
        let ring = if extras.rings.is_some() { (0..click_rings::STEPS).map(draw).collect() } else { Vec::new() };
        let stamp = Stamp::new(extras.stamp, Default::default());
        Ok(Self { plan, pool: pool_for(plan)?, own: Vec::new(), last: None, extras, stamp, ring, ring_size, scale })
    }

    /// What `latest`, which the display showed since `shown`, looks like with everything over it that belongs in the frame of a
    /// moment. [`Painted::Same`] unless it is `fresh` or differs from the frame before. `None` if it cannot be painted on.
    pub fn paint(&mut self, (shown, latest): (i64, Picture), moment: i64, copy: bool, fresh: bool) -> Option<Painted> {
        let mut rings = [(Point::default(), 0); click_rings::MOST];
        let count = self.extras.rings.as_ref().map_or(0, |r| r.at(moment, &mut rings));
        let pointer = self.extras.painted.as_ref().and_then(|p| p.in_frame(self.plan, moment));
        let has_stamp = self.extras.stamp != StampPlace::None;
        let content = Content {
            shown,
            pointer: pointer.as_ref().map(|p| (p.0, p.1)),
            rings,
            time: if has_stamp { local_time() } else { Moment::default() },
        };
        if !fresh && self.last == Some(content) {
            return Some(Painted::Same);
        }
        self.last = Some(content);
        let watermark = &mut self.extras.watermark;
        watermark.fit(Rect::new(0, 0, self.plan.width, self.plan.height), self.scale);
        if !copy && count == 0 && pointer.is_none() && !has_stamp && watermark.is_empty() && self.extras.covers.is_empty() {
            return Some(Painted::New(latest));
        }
        // The one of macOS stays as it is: it may be the next one too.
        let index = self.free_own()?;
        let own = &mut self.own[index];
        if own.from == Some(shown) {
            for &part in &own.painted {
                copy_part(&latest.0, &own.picture, part)?;
            }
        } else {
            own.from = None;
            copy_part(&latest.0, &own.picture, Rect::new(0, 0, self.plan.width, self.plan.height))?;
            own.from = Some(shown);
        }
        own.painted.clear();
        let (picture, painted) = (&own.picture, &mut own.painted);
        for (place, cover) in &self.extras.covers {
            painted.push(*place);
            paint_on(picture, *place, |s| lay_over(s, cover, *place))?;
        }
        // Under the pointer, which shows where it was clicked.
        for &(at, step) in &rings[..count] {
            let place = frame::ring_rect(self.plan, at, self.ring_size);
            let ring = &self.ring[step as usize];
            painted.push(place);
            paint_on(picture, place, |s| lay_over(s, ring, place))?;
        }
        if let Some((place, _, shape)) = &pointer {
            painted.push(*place);
            paint_on(picture, *place, |s| lay_over(s, &shape.pixels, *place))?;
        }
        if !self.extras.watermark.is_empty() {
            painted.push(self.extras.watermark.area());
            paint_on(picture, self.extras.watermark.area(), |s| self.extras.watermark.draw(s))?;
        }
        if has_stamp {
            // Its picture is made anew once a second.
            if self.stamp.time != content.time {
                self.stamp.time = content.time;
                self.stamp.fit(Rect::new(0, 0, self.plan.width, self.plan.height), self.scale);
            }
            painted.push(self.stamp.rect());
            paint_on(picture, self.stamp.rect(), |s| self.stamp.draw(s))?;
        }
        Some(Painted::New(Picture::new(picture.clone())))
    }

    /// One of its own pictures that nobody uses now.
    fn free_own(&mut self) -> Option<usize> {
        if let Some(free) = self.own.iter().position(Own::is_free) {
            return Some(free);
        }
        let mut made = null_mut();
        // SAFETY: there is room for the answer, which is made for whoever asked.
        let picture = unsafe {
            CVPixelBufferPool::create_pixel_buffer(None, &self.pool, NonNull::from(&mut made));
            CFRetained::from_raw(NonNull::new(made)?)
        };
        if self.own.len() >= MOST_OWN {
            // An encoder that keeps them all: this one goes after its frame.
            self.own.swap_remove(0);
        }
        self.own.push(Own { picture, from: None, painted: Vec::new() });
        Some(self.own.len() - 1)
    }
}

/// Copies a part of one picture into the same place of another one of the same size.
fn copy_part(from: &CVPixelBuffer, to: &CVPixelBuffer, part: Rect) -> Option<()> {
    with_rows(from, true, |from| {
        with_rows(to, false, |to| {
            let part = part.intersect(Rect::new(0, 0, to.width.min(from.width) as i32, to.height.min(from.height) as i32));
            let (l, r) = (part.l.max(0) as usize, part.r.max(0) as usize);
            for y in part.t.max(0) as usize..part.b.max(0) as usize {
                // SAFETY: these rows are there, and they are in two different pictures.
                unsafe { to.row(y)[l..r].copy_from_slice(&from.row(y)[l..r]) };
            }
        })
    })?
}

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: nobody waits for the answer. What still comes goes into the inbox, which the receiver keeps.
        unsafe { self.stream.stopCaptureWithCompletionHandler(None) };
    }
}

/// # Safety
/// The values of the plan have to be those of a video.
unsafe fn how_to_record(plan: VideoPlan, display: Display, pointer: bool, inbox: &Inbox) -> Retained<SCStreamConfiguration> {
    // The area is in points, from the top left corner of the display.
    let mut area = display.to_points(plan.source);
    area.origin.x -= display.points.origin.x;
    area.origin.y -= display.points.origin.y;
    // SAFETY: all values are of the kinds that macOS wants.
    unsafe {
        let how = SCStreamConfiguration::new();
        how.setSourceRect(area);
        how.setWidth(plan.width as usize);
        how.setHeight(plan.height as usize);
        how.setScalesToFit(true);
        how.setPreservesAspectRatio(false);
        how.setMinimumFrameInterval(CMTime::new(1, MOST_A_SECOND));
        how.setPixelFormat(kCVPixelFormatType_32BGRA);
        how.setColorSpaceName(kCGColorSpaceSRGB);
        how.setQueueDepth(PICTURES);
        how.setShowsCursor(pointer);
        how.setCapturesAudio(inbox.speakers.is_some());
        how.setSampleRate(RATE as isize);
        how.setChannelCount(CHANNELS as isize);
        how.setExcludesCurrentProcessAudio(true);
        how.setCaptureMicrophone(inbox.microphone.is_some());
        how
    }
}

fn begin(stream: &SCStream) -> Result<(), String> {
    let (tell, answer) = mpsc::channel();
    let begun = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: it is null or lives as long as this call.
        let why = unsafe { error.as_ref() }.map(|e| format!("{} ({})", e.localizedDescription(), e.code()));
        let _ = tell.send(why.map_or(Ok(()), Err));
    });
    // SAFETY: the block takes what macOS hands over.
    unsafe { stream.startCaptureWithCompletionHandler(Some(&begun)) };
    answer.recv_timeout(PATIENCE).map_err(|_| "the stream does not begin")?
}

pub fn pool_for(plan: VideoPlan) -> Result<CFRetained<CVPixelBufferPool>, String> {
    let (width, height) = (CFNumber::new_i32(plan.width), CFNumber::new_i32(plan.height));
    let format = CFNumber::new_i32(kCVPixelFormatType_32BGRA as i32);
    // With this the encoder can take them without a copy.
    let surface = CFDictionary::<CFString, CFType>::empty();
    let mut pool = null_mut();
    // SAFETY: the names are those of the system, every value is of the kind that its name wants, and there is room for the answer.
    unsafe {
        let about = CFDictionary::<CFString, CFType>::from_slices(
            &[kCVPixelBufferWidthKey, kCVPixelBufferHeightKey, kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferIOSurfacePropertiesKey],
            &[width.as_ref(), height.as_ref(), format.as_ref(), surface.as_ref()],
        );
        CVPixelBufferPool::create(None, None, Some(about.as_opaque()), NonNull::from(&mut pool));
        NonNull::new(pool).map(|p| CFRetained::from_raw(p)).ok_or_else(|| "no pictures can be made".into())
    }
}

/// The pixels of a picture while they are locked.
pub struct Rows {
    start: *mut u8,
    length: usize,
    pub width: usize,
    pub height: usize,
}

impl Rows {
    /// # Safety
    /// Nobody else may have the same row, and only rows of a picture that is locked for writing may be changed.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn row(&self, y: usize) -> &mut [u32] {
        assert!(y < self.height);
        // SAFETY: the row is inside of the picture, whose rows begin at whole pixels.
        unsafe { std::slice::from_raw_parts_mut(self.start.add(y * self.length).cast(), self.width) }
    }
}

/// `None` if the pixels cannot be reached.
pub fn with_rows<R>(picture: &CVPixelBuffer, only_reads: bool, use_them: impl FnOnce(&Rows) -> R) -> Option<R> {
    let how = if only_reads { CVPixelBufferLockFlags::ReadOnly } else { CVPixelBufferLockFlags::empty() };
    // SAFETY: it is unlocked the same way as it was locked, after the last use.
    unsafe {
        if CVPixelBufferLockBaseAddress(picture, how) != 0 {
            return None;
        }
        let rows = Rows {
            start: CVPixelBufferGetBaseAddress(picture).cast(),
            length: CVPixelBufferGetBytesPerRow(picture),
            width: CVPixelBufferGetWidth(picture),
            height: CVPixelBufferGetHeight(picture),
        };
        let result = (!rows.start.is_null()).then(|| use_them(&rows));
        CVPixelBufferUnlockBaseAddress(picture, how);
        result
    }
}

/// Paints on a part of a picture.
fn paint_on(picture: &CVPixelBuffer, area: Rect, paint: impl FnOnce(&mut Surface)) -> Option<()> {
    with_rows(picture, false, |rows| {
        let area = area.intersect(Rect::new(0, 0, rows.width as i32, rows.height as i32));
        if area.is_empty() {
            return;
        }
        let (l, r) = (area.l as usize, area.r as usize);
        let mut part = Bitmap::new(area.width(), area.height());
        for y in area.t..area.b {
            // SAFETY: only this function has the picture, and one row at a time.
            let row = unsafe { rows.row(y as usize) };
            part.surface().row(0, y - area.t, area.width()).copy_from_slice(&row[l..r]);
        }
        paint(&mut part.surface_for(area));
        for y in area.t..area.b {
            // SAFETY: as above.
            let row = unsafe { rows.row(y as usize) };
            row[l..r].copy_from_slice(part.row(0, y - area.t, area.width()));
        }
    })
}

/// Lays pixels with alpha over what is there, as large as their place.
fn lay_over(s: &mut Surface, pixels: &[u32], place: Rect) {
    let seen = place.intersect(s.area());
    for y in seen.t..seen.b {
        let from = &pixels[((y - place.t) * place.width() + seen.l - place.l) as usize..];
        let row = s.row(seen.l, y, seen.width());
        row.iter_mut().zip(from).for_each(|(to, &over)| *to = Premultiplied(over).over(*to));
    }
}

#[cfg(test)]
mod tests {
    use snaplite_core::corners::Corners;

    use super::*;

    #[test]
    fn what_is_painted_on_a_picture_changes_only_its_place() {
        let plan = VideoPlan { source: Rect::new(0, 0, 40, 30), width: 40, height: 30 };
        let pool = pool_for(plan).unwrap();
        let mut picture = null_mut();
        // SAFETY: there is room for the answer.
        let picture = unsafe {
            CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut picture));
            CFRetained::from_raw(NonNull::new(picture).unwrap())
        };
        let all = || with_rows(&picture, true, |rows| (0..30).flat_map(|y| unsafe { rows.row(y) }.to_vec()).collect::<Vec<_>>()).unwrap();
        paint_on(&picture, Rect::new(0, 0, 40, 30), |s| s.fill(Rect::new(0, 0, 40, 30), 0xFF00_0000)).unwrap();
        // Over the edge, as a click near it is.
        let place = Rect::new(35, 25, 45, 35);
        paint_on(&picture, place, |s| lay_over(s, &[0xFFFF_FFFF; 100], place)).unwrap();
        for (i, pixel) in all().into_iter().enumerate() {
            let is_inside = i % 40 >= 35 && i / 40 >= 25;
            assert_eq!(pixel & 0xFF_FFFF, if is_inside { 0xFF_FFFF } else { 0 });
        }
    }

    fn picture_of(pool: &CVPixelBufferPool, colour: u32) -> Picture {
        let mut made = null_mut();
        // SAFETY: there is room for the answer.
        let picture = unsafe {
            CVPixelBufferPool::create_pixel_buffer(None, pool, NonNull::from(&mut made));
            CFRetained::from_raw(NonNull::new(made).unwrap())
        };
        let all = Rect::new(0, 0, 40, 30);
        paint_on(&picture, all, |s| s.fill(all, colour)).unwrap();
        Picture(picture)
    }

    fn pixels(picture: &Picture) -> Vec<u32> {
        with_rows(&picture.0, true, |rows| (0..rows.height).flat_map(|y| unsafe { rows.row(y) }.to_vec()).collect()).unwrap()
    }

    #[test]
    fn the_corners_of_a_window_are_black_in_every_frame() {
        let plan = VideoPlan { source: Rect::new(0, 0, 40, 30), width: 40, height: 30 };
        let covers = Corners::round(plan.source, 8.0).covers(plan);
        let extras = Extras { pointer: false, painted: None, rings: None, covers, watermark: Watermark::new(""), stamp: StampPlace::None };
        let mut painter = Painter::new(plan, 1.0, extras).unwrap();
        let screen = picture_of(&pool_for(plan).unwrap(), 0xFFFF_FFFF);
        for shown in 1..4 {
            let Some(Painted::New(frame)) = painter.paint((shown, screen.clone()), shown, false, false) else { panic!("it is new") };
            let pixels = pixels(&frame);
            for corner in [0, 39, 29 * 40, 29 * 40 + 39] {
                assert_eq!(pixels[corner] & 0xFF_FFFF, 0);
            }
            assert_eq!(pixels[15 * 40 + 20] & 0xFF_FFFF, 0xFF_FFFF);
            assert_eq!(pixels[20] & 0xFF_FFFF, 0xFF_FFFF);
        }
    }

    #[test]
    fn the_pointer_moves_over_a_picture_that_stays_and_a_frame_like_the_one_before_is_not_made() {
        use snaplite_core::recording::pointer_path::{PointerPath, Timing};

        use super::super::pointer::{Looks, Shape};
        let plan = VideoPlan { source: Rect::new(0, 0, 40, 30), width: 40, height: 30 };
        let pointer = Arc::new(Pointer { path: PointerPath::new(Timing::LOCAL), looks: Looks::default() });
        let look = pointer.looks.add(Shape { width: 2, height: 2, hotspot: Point::new(0, 0), pixels: vec![0xFFFF_FFFF; 4] });
        let extras = Extras {
            pointer: true,
            painted: Some(pointer.clone()),
            rings: None,
            covers: Vec::new(),
            watermark: Watermark::new(""),
            stamp: StampPlace::None,
        };
        let mut painter = Painter::new(plan, 1.0, extras).unwrap();
        let pool = pool_for(plan).unwrap();
        let screen = picture_of(&pool, 0xFF00_0000);
        let delay = Timing::LOCAL.delay();
        let frame = |painter: &mut Painter, moment: i64, fresh: bool| painter.paint((7, screen.clone()), moment, false, fresh).unwrap();
        // White where the pointer is, black elsewhere.
        let only = |at: (usize, usize)| {
            move |pixels: Vec<u32>| {
                pixels.iter().enumerate().all(|(i, &p)| {
                    let is_under = (at.0..at.0 + 2).contains(&(i % 40)) && (at.1..at.1 + 2).contains(&(i / 40));
                    p & 0xFF_FFFF == if is_under { 0xFF_FFFF } else { 0 }
                })
            }
        };
        pointer.path.add(0, Point::new(5, 5), Some(look));
        let Painted::New(first) = frame(&mut painter, 0, false) else { panic!("the first frame is new") };
        assert!(only((5, 5))(pixels(&first)));
        // Nothing has changed: the frame before stays, unless one is wanted all the same.
        assert!(matches!(frame(&mut painter, SECOND / 60, false), Painted::Same));
        assert!(matches!(frame(&mut painter, SECOND / 30, true), Painted::New(_)));
        drop(first);
        // It has moved: the same picture of its own is used again, and where the pointer was, it is black again.
        pointer.path.add(SECOND, Point::new(20, 10), Some(look));
        let Painted::New(moved) = frame(&mut painter, SECOND + delay, false) else { panic!("it has moved") };
        assert!(only((20, 10))(pixels(&moved)));
        assert!(painter.own.len() <= 2, "{}", painter.own.len());
        // The picture of macOS itself was never painted on.
        assert!(pixels(&screen).iter().all(|&p| p & 0xFF_FFFF == 0));
    }
}
