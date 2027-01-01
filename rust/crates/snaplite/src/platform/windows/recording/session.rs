//! One recording, on its own thread: prepares the GPU and Media Foundation as soon as it is created, waits for the area, then takes a
//! frame at every slot of the frame rate until it is stopped. Pauses are left out of the video.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use snaplite_core::corners::Corners;
use snaplite_core::geometry::Rect;
use snaplite_core::recording::clock::{RecordingClock, SECOND};
use snaplite_core::recording::flow::RecordingRequest;
use snaplite_core::recording::gif::GifWriter;
use snaplite_core::recording::plan::{FrameClock, RecordingEnd, RecordingIssues, VideoPlan};
use snaplite_core::recording::session::FirstFrame;
use snaplite_core::recording::setup::RecordingSetup;
use snaplite_core::strings;
use snaplite_core::watermark::Watermark;
use windows::Win32::Foundation::{E_FAIL, E_NOTIMPL, ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL, HANDLE, POINT, WAIT_OBJECT_0, WIN32_ERROR};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_NOSOCKET, MFShutdown, MFStartup};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::core::{Error, HSTRING, Result, w};

use super::super::{crash, mouse, now, screen};
use super::audio::AudioCapture;
use super::clicks::{MouseClicks, PointerWatch};
use super::frame_painter::Extras;
use super::gpu::Gpu;
use super::handles::{Handle, wait_for};
use super::mp4::{Frames, Mp4Writer};
use super::screen_source::{ScreenSource, Shown};
use crate::trace;

/// What the session tells, from its own thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The first frame is taken.
    Started,
    /// The file is complete.
    Ended,
}

struct Begin {
    request: RecordingRequest,
    chosen_at: i64,
    /// When the countdown ends.
    starts_at: i64,
}

struct Shared {
    start: Handle,
    stop: Handle,
    pause_changed: Handle,
    begin: Mutex<Option<Begin>>,
    /// The first reason to stop that came from outside.
    reason: OnceLock<RecordingEnd>,
    discard: AtomicBool,
    /// Runs from the first frame on.
    clock: OnceLock<Arc<RecordingClock>>,
    issues: AtomicU8,
    end: OnceLock<RecordingEnd>,
    tell: Box<dyn Fn(Event) + Send + Sync>,
}

pub struct RecordingSession {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

impl RecordingSession {
    /// `expected` is what the user recorded with last, to prepare for: most likely it stays the same. The recording stops when less
    /// than `min_free` bytes are left on the disk.
    pub fn new(expected: RecordingSetup, min_free: u64, tell: impl Fn(Event) + Send + Sync + 'static) -> Result<Self> {
        let shared = Arc::new(Shared {
            start: Handle::event()?,
            stop: Handle::event()?,
            pause_changed: Handle::signal()?,
            begin: Mutex::default(),
            reason: OnceLock::new(),
            discard: AtomicBool::new(false),
            clock: OnceLock::new(),
            issues: AtomicU8::new(0),
            end: OnceLock::new(),
            tell: Box::new(tell),
        });
        let its_shared = shared.clone();
        let work = move || run(its_shared, expected.effective(), min_free);
        let thread = thread::Builder::new().name("Recording".into()).stack_size(1024 * 1024).spawn(work)?;
        Ok(Self { shared, thread })
    }

    /// `starts_at` is when the countdown ends, on the clock of [`now`].
    pub fn begin(&self, request: RecordingRequest, starts_at: i64) {
        let begin = Begin { request, chosen_at: now(), starts_at };
        *self.shared.begin.lock().unwrap_or_else(PoisonError::into_inner) = Some(begin);
        self.shared.start.set();
    }

    /// Pauses, or goes on after a pause. Returns false when nothing is being recorded yet or any more.
    pub fn toggle_pause(&self) -> bool {
        let Some(clock) = self.shared.clock.get().filter(|_| !self.shared.stop.is_set()) else { return false };
        if clock.is_paused() {
            clock.resume(now());
        } else {
            clock.pause(now());
        }
        self.shared.pause_changed.set();
        true
    }

    pub fn stop(&self) {
        self.shared.stop.set();
    }

    /// Stops because something outside changed; the reason is reported if the recording was going well.
    pub fn stop_because(&self, reason: RecordingEnd) {
        let _ = self.shared.reason.set(reason);
        self.stop();
    }

    /// Stops and leaves no file behind.
    pub fn discard(&self) {
        self.shared.discard.store(true, Ordering::Release);
        self.stop();
    }

    /// How long the video is so far, without the pauses; `None` before the first frame.
    pub fn elapsed(&self) -> Option<Duration> {
        let time = self.shared.clock.get()?.time_at(now());
        Some(Duration::from_nanos(time.max(0) as u64 * 100))
    }

    pub fn is_paused(&self) -> bool {
        self.shared.clock.get().is_some_and(|c| c.is_paused())
    }

    pub fn issues(&self) -> RecordingIssues {
        RecordingIssues::from_bits(self.shared.issues.load(Ordering::Acquire))
    }

    pub fn end(&self) -> RecordingEnd {
        self.shared.end.get().copied().unwrap_or(RecordingEnd::NothingRecorded)
    }

    /// Waits until everything is closed, but not longer than that. Returns whether it is.
    pub fn wait(&self, ms: u32) -> bool {
        // SAFETY: the thread is there until its handle is closed.
        unsafe { WaitForSingleObject(HANDLE(self.thread.as_raw_handle()), ms) == WAIT_OBJECT_0 }
    }
}

fn run(shared: Arc<Shared>, setup: RecordingSetup, min_free: u64) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }; // as Windows.Graphics.Capture and Media Foundation prefer
    trace::start("recording");
    let mut recording = Recording::new(shared.clone(), setup, min_free);
    let has_started = start_media_foundation();
    match &has_started {
        Ok(true) => {
            if let Err(e) = recording.prepare_and_record() {
                crash::log(&format!("recording: {e}"));
                recording.end = RecordingEnd::after_error(recording.is_disk_full(Some(&e)), shared.clock.get().is_some());
            }
        }
        Ok(false) => recording.end = RecordingEnd::NoMediaFoundation,
        Err(e) => {
            crash::log(&format!("MFStartup: {e}"));
            recording.end = RecordingEnd::Failed;
        }
    }
    if shared.discard.load(Ordering::Acquire) {
        let _ = fs::remove_file(&recording.path);
        recording.end = RecordingEnd::NothingRecorded;
    }
    let _ = shared.end.set(recording.end);
    // The file is complete: the app can go on while the capture and the devices close, which takes up to a second.
    (shared.tell)(Event::Ended);
    recording.close();
    if has_started == Ok(true) {
        let _ = unsafe { MFShutdown() };
    }
    trace::flush();
}

/// Returns false where Windows has none: in its N editions, which come without anything for media.
pub fn start_media_foundation() -> Result<bool> {
    for library in [w!("mfplat.dll"), w!("mfreadwrite.dll")] {
        if unsafe { LoadLibraryExW(library, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_err() {
            return Ok(false);
        }
    }
    match unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) } {
        Err(e) if e.code() == E_NOTIMPL => Ok(false), // what they say there, according to its documentation
        result => result.map(|()| true),
    }
}

type Gif = GifWriter<BufWriter<File>>;

struct Recording {
    shared: Arc<Shared>,
    min_free: u64,
    /// As expected before the user has chosen, then as chosen.
    setup: RecordingSetup,
    corners: Corners,
    watermark: String,
    area: Rect,
    path: PathBuf,
    first_frame: (i64, i64),
    end: RecordingEnd,
    gpu: Option<Gpu>,
    warm_up: Option<JoinHandle<()>>,
    sound: Option<AudioCapture>,
    source: Option<ScreenSource>,
    /// One of the two, for a video or for a GIF.
    writer: Option<Mp4Writer>,
    gif: Option<Gif>,
    video_end: i64,
}

impl Recording {
    fn new(shared: Arc<Shared>, setup: RecordingSetup, min_free: u64) -> Self {
        Self {
            shared,
            min_free,
            setup,
            corners: Corners::default(),
            watermark: String::new(),
            area: Rect::default(),
            path: PathBuf::new(),
            first_frame: (0, 0),
            end: RecordingEnd::NothingRecorded,
            gpu: None,
            warm_up: None,
            sound: None,
            source: None,
            writer: None,
            gif: None,
            video_end: 0,
        }
    }

    fn is_stopped(&self) -> bool {
        self.shared.stop.is_set()
    }

    fn note(&self, issues: RecordingIssues) {
        self.shared.issues.fetch_or(issues.bits(), Ordering::AcqRel);
    }

    fn close(&mut self) {
        if let Some(warm_up) = self.warm_up.take() {
            let _ = warm_up.join(); // it uses the device
        }
        self.source = None;
        trace::mark("capture closed");
        (self.sound, self.gpu) = (None, None);
    }

    fn prepare_and_record(&mut self) -> Result<()> {
        // Prepared before the area is known: the overlay, and so most likely the area, is where the mouse is.
        let at = mouse();
        let gpu = Gpu::new(unsafe { MonitorFromPoint(POINT { x: at.x, y: at.y }, MONITOR_DEFAULTTONEAREST) })?;
        trace::mark(&format!("ready on {}", gpu.name()));
        self.gpu = Some(gpu.clone());
        let expected = self.setup;
        self.sound = Some(AudioCapture::new(expected.system_sound, expected.microphone));
        // Not when the area is already there: the real encoder would only have to wait for it.
        if !expected.gif && !self.shared.start.is_set() {
            let builder = thread::Builder::new().name("Warm-up".into()).stack_size(256 * 1024);
            self.warm_up = builder.spawn(move || warm_up(gpu)).ok();
        }
        if wait_for([&self.shared.start, &self.shared.stop], None) != Some(0) {
            return Ok(());
        }
        let Some(begin) = self.shared.begin.lock().unwrap_or_else(PoisonError::into_inner).take() else { return Ok(()) };
        let RecordingRequest { area, setup, corners, watermark, path } = begin.request;
        (self.area, self.setup, self.corners, self.watermark, self.path) = (area, setup.effective(), corners, watermark, path);
        self.first_frame = (begin.chosen_at, begin.starts_at);
        if (self.setup.system_sound, self.setup.microphone) != (expected.system_sound, expected.microphone) {
            self.sound = Some(AudioCapture::new(self.setup.system_sound, self.setup.microphone));
        }
        self.record()
    }

    /// `error` is what went wrong, if that is what says so.
    fn is_disk_full(&self, error: Option<&Error>) -> bool {
        let codes = [ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL].map(WIN32_ERROR::to_hresult);
        error.is_some_and(|e| codes.contains(&e.code())) || self.free_space() < self.min_free
    }

    fn free_space(&self) -> u64 {
        let Some(folder) = self.path.parent().filter(|f| !f.as_os_str().is_empty()) else { return u64::MAX };
        let mut free = 0;
        match unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), None, None) } {
            Ok(()) => free,
            Err(_) => u64::MAX,
        }
    }

    fn record(&mut self) -> Result<()> {
        let Some(gpu) = self.gpu.clone() else { return Ok(()) };
        // Any selection of the overlay can be recorded, including one across monitors: each is captured on its own.
        let mut plan = VideoPlan::new(self.area, screen::all());
        let monitors = monitors_under(plan.source);
        if self.setup.gif {
            plan = plan.for_gif();
        } else if plan.is_reduced() {
            self.note(RecordingIssues::REDUCED);
        }
        trace::mark(&format!("area {:?} on {} monitor(s), {:?}", plan.source, monitors.len(), self.setup));
        if self.setup.click_sound
            && let Some(sound) = &mut self.sound
        {
            sound.clicks = Some(MouseClicks::new(plan.source));
        }
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        if self.free_space() < self.min_free {
            self.end = RecordingEnd::DiskFull;
            return Ok(());
        }

        // Two encoders are never opened at once on the device: the real one waits for the small one to close.
        while !self.setup.gif && self.warm_up.as_ref().is_some_and(|w| !w.is_finished()) {
            if self.shared.stop.wait(10) {
                return Ok(());
            }
        }
        if let Some(sound) = &mut self.sound {
            sound.settle(Duration::from_secs(2));
            let issues = sound.issues();
            self.note(issues);
        }
        if self.is_stopped() {
            return Ok(()); // while the area was on its way: no file at all
        }
        if self.setup.gif {
            let file = BufWriter::with_capacity(256 * 1024, File::create(&self.path)?);
            self.gif = Some(GifWriter::new(file, plan.width, plan.height)?.with_holes(self.corners.holes(plan)));
        } else {
            self.writer = Some(self.open_writer(&mut plan, true)?);
        }
        let mut result = self.wait_and_capture(&gpu, monitors, &mut plan);
        trace::mark("frames done");
        if let Some(sound) = &mut self.sound {
            sound.finish(self.video_end);
            let issues = sound.issues();
            self.note(issues);
        }
        let finished = self.finish_file();
        trace::mark(&format!("finished: {finished:?}"));
        // A file without a single frame is of no use, also when the app is not there to clean up. The end of the countdown had come,
        // but the recording was stopped before the frame.
        if self.shared.clock.get().is_none() {
            let _ = fs::remove_file(&self.path);
            self.end = self.end.without_a_frame();
        }
        // The fragments written before still play.
        if let Err(e) = finished
            && self.end == RecordingEnd::Saved
            && result.is_ok()
        {
            self.end = RecordingEnd::after_error(self.is_disk_full(Some(&e)), true);
            crash::log(&format!("the end of the video: {e}"));
            result = Ok(());
        }
        result
    }

    fn wait_and_capture(&mut self, gpu: &Gpu, monitors: Vec<Shown>, plan: &mut VideoPlan) -> Result<()> {
        if self.is_stopped() {
            return Ok(());
        }
        // Started after the encoder, which takes a while: pictures that arrive meanwhile would be stale.
        let is_drawn = self.setup.pointer && PointerWatch::can_read(&monitors);
        let clicks = self.setup.click_mark.then(|| MouseClicks::new(plan.source));
        let watch = (is_drawn || clicks.is_some()).then(|| PointerWatch::new(clicks)).transpose()?;
        let extras = Extras {
            path: watch.as_ref().filter(|_| is_drawn).map(|w| w.path.clone()),
            rings: watch.as_ref().and_then(|w| w.rings.clone()),
            covers: if self.setup.gif { Vec::new() } else { self.corners.covers(*plan) },
            watermark: Watermark::new(&self.watermark),
            stamp: self.setup.stamp,
        };
        let mut source = ScreenSource::new(gpu, &monitors, *plan, self.setup.fps, self.setup.pointer && !is_drawn, extras)?;
        trace::mark(&format!("capture started, pointer drawn by {}", if is_drawn { "SnapLite" } else { "Windows, if at all" }));
        // Pictures are taken during the countdown already, so that the pool keeps the newest.
        let (chosen_at, starts_at) = self.first_frame;
        let first = FirstFrame::new(now(), chosen_at, starts_at);
        loop {
            source.update()?;
            if first.is_over(now(), source.has_picture(), source.is_lost()) {
                break;
            }
            if self.shared.stop.wait(5) {
                return Ok(());
            }
        }
        if !source.has_picture() {
            return Err(Error::new(E_FAIL, strings::screen_unreadable()));
        }
        self.end = RecordingEnd::Saved;
        let captured = self.capture(&mut source, plan);
        self.source = Some(source);
        if self.end == RecordingEnd::Saved
            && let Some(&reason) = self.shared.reason.get()
        {
            self.end = reason;
        }
        captured
    }

    /// Writes what is left and closes the file; what was written before plays without that.
    fn finish_file(&mut self) -> Result<()> {
        if let Some(mut writer) = self.writer.take() {
            return writer.finish();
        }
        let Some(gif) = self.gif.take() else { return Ok(()) };
        gif.finish(self.video_end)?.flush()?;
        Ok(())
    }

    /// Hardware encoding of textures first; then frames in memory, with a hardware or the software encoder. An area is enlarged only
    /// where that costs the processor nothing; `plan` becomes the size in use.
    fn open_writer(&self, plan: &mut VideoPlan, on_gpu: bool) -> Result<Mp4Writer> {
        let mut attempts = Vec::new();
        if let Some(gpu) = self.gpu.as_ref().filter(|_| on_gpu) {
            attempts.push((Frames::OnGpu(gpu), true, *plan));
            if plan.is_enlarged() {
                attempts.push((Frames::OnGpu(gpu), true, plan.not_enlarged()));
            }
            *plan = plan.not_enlarged();
        }
        attempts.extend([(Frames::InMemory, true, *plan), (Frames::InMemory, false, *plan)]);
        let has_sound = self.sound.as_ref().is_some_and(|s| s.has_sound());
        let mut last = Error::from(E_FAIL);
        for (frames, may_use_hardware, size) in attempts {
            match Mp4Writer::new(&self.path, (size.width, size.height), self.setup.fps, has_sound, frames, may_use_hardware) {
                Ok(writer) => {
                    trace::mark(&format!(
                        "encoder: {} ({}, frames {}), video {}x{}",
                        writer.encoder,
                        if writer.is_hardware { "hardware" } else { "software" },
                        if writer.is_on_gpu() { "on the GPU" } else { "in memory" },
                        size.width,
                        size.height
                    ));
                    if !(on_gpu && size.is_enlarged() && !writer.is_hardware) {
                        *plan = size;
                        return Ok(writer);
                    }
                }
                Err(e) => {
                    trace::mark(&format!("writer failed: {e}"));
                    last = e;
                }
            }
            let _ = fs::remove_file(&self.path);
        }
        Err(last)
    }

    fn capture(&mut self, source: &mut ScreenSource, plan: &mut VideoPlan) -> Result<()> {
        let mut slots = FrameClock::new(self.setup.fps);
        let mut clock = Arc::new(RecordingClock::new(now()));
        let timer = Handle::timer()?; // keeps the slots even
        let (mut written, mut latest, mut busy) = (0, 0, None);
        // Whether the last frame had a picture of its own.
        let mut is_moving = false;
        let result = loop {
            if clock.is_paused() {
                // Pictures are still taken, or the pool would hold an old one when the recording goes on.
                if wait_for([&self.shared.stop, &self.shared.pause_changed], Some(100)) == Some(0) {
                    break Ok(());
                }
                if let Err(e) = source.update() {
                    break Err(e);
                }
                if source.is_lost() {
                    self.end = RecordingEnd::DisplayChanged;
                    break Ok(());
                }
                continue;
            }
            let moment = now();
            let time = clock.time_at(moment);
            let mut wait = slots.wait(time);
            let mut frame = None;
            if wait == 0 {
                if self.is_stopped() {
                    break Ok(());
                }
                if let Err(e) = source.update() {
                    break Err(e);
                }
                if source.is_lost() {
                    self.end = RecordingEnd::DisplayChanged;
                    break Ok(());
                }
                // Windows delivers pictures as often as there are slots, but not in step with them: one comes just after a slot, the
                // next one just before the next. Taken at once, a frame would repeat the last one, and the next one would leave one
                // out, which looks like a stutter. While the screen moves, a picture that is about to come is waited for.
                let due_for = time - slots.time_of(slots.next_slot());
                if is_moving && !source.is_fresh() && due_for < slots.time_of(1) / 3 {
                    wait = SECOND / 1000;
                } else if let Some(writer) = &self.writer {
                    match writer.new_frame() {
                        Ok(Some(new)) => frame = Some(new),
                        Ok(None) => {
                            // The encoder still holds them all. The slot stays due, to be made up for with the pointer where it was.
                            busy.get_or_insert(moment);
                            wait = SECOND / 500;
                        }
                        Err(e) => break Err(e),
                    }
                }
            }
            if wait > 0 {
                timer.set_off_after(wait, 0);
                if wait_for([&self.shared.stop, &timer], None) == Some(0) {
                    break Ok(());
                }
                continue;
            }
            if let Some(since) = busy.take() {
                trace::mark(&format!("encoder was busy for {} ms", (moment - since) / 10_000));
            }
            let (slot, stays) = slots.take(time);
            is_moving = source.is_fresh();
            source.used();
            let late = time - slots.time_of(slot);
            latest = latest.max(late);
            // Where the pointer was when the frame was due, not when this thread got to it.
            let result = match (frame, &self.writer, &mut self.gif) {
                (Some(frame), Some(writer), _) => write_frame(writer, source, frame, moment - late, slot, stays),
                (_, _, Some(gif)) => write_gif(gif, source, plan.width, moment - late, slots.time_of(slot)),
                _ => Ok(()),
            };
            if let Err(e) = result {
                if written > 0 || !self.writer.as_ref().is_some_and(Mp4Writer::is_on_gpu) {
                    break Err(e);
                }
                // Some drivers accept the textures but fail on the first one: start again with frames in memory.
                trace::mark(&format!("textures refused: {e}"));
                self.writer = None;
                let _ = fs::remove_file(&self.path);
                match self.open_writer(plan, false) {
                    Ok(writer) => self.writer = Some(writer),
                    Err(e) => break Err(e),
                }
                (clock, slots) = (Arc::new(RecordingClock::new(now())), FrameClock::new(self.setup.fps));
                continue;
            }
            if written == 0 {
                // Sound starts with the first frame, on the same clock.
                if let (Some(writer), Some(sound)) = (&self.writer, &mut self.sound) {
                    let sink = writer.sink();
                    sound.start(clock.clone(), Box::new(move |samples, time| sink.write_sound(samples, time)));
                }
                let _ = self.shared.clock.set(clock.clone());
                (self.shared.tell)(Event::Started);
            }
            written += 1;
            if written % (self.setup.fps as i64 * 2) == 0 && self.free_space() < self.min_free {
                self.end = RecordingEnd::DiskFull;
                break Ok(());
            }
        };
        self.video_end = slots.time_of(slots.next_slot());
        let (skipped, all) = (slots.skipped(), slots.next_slot());
        trace::mark(&format!("{written} frames, {skipped} slots skipped of {all}, up to {} ms late", latest / 10_000));
        result
    }
}

fn write_frame(writer: &Mp4Writer, source: &mut ScreenSource, frame: super::mp4::Frame, moment: i64, slot: i64, stays: i32) -> Result<()> {
    if writer.is_on_gpu() {
        let (texture, slice) = writer.texture_of(&frame)?;
        source.paint(&texture, slice, moment)?;
    } else {
        writer.fill(&frame, |row| source.paint_rows(moment, row))?;
    }
    writer.write(frame, slot, stays)
}

fn write_gif(gif: &mut Gif, source: &mut ScreenSource, width: i32, moment: i64, time: i64) -> Result<()> {
    let mut painted = Ok(());
    gif.write(time, |pixels| {
        painted = source.paint_rows(moment, |y, row| pixels[y * width as usize..][..row.len()].copy_from_slice(row));
    })?;
    painted
}

fn monitors_under(area: Rect) -> Vec<Shown> {
    let shown = |handle| {
        let about = screen::about(handle, Rect::default())?;
        about.bounds.intersects(area).then_some(Shown { handle, bounds: about.bounds, scale: about.scale })
    };
    screen::monitor_handles().into_iter().filter_map(shown).collect()
}

/// Opens and closes a small encoder while the area is chosen. The first encoder of a process loads the DLLs of Media Foundation and
/// the driver; the real one opened after it took 0.3 s here, against 0.7–1.2 s without. A failure here is left to the real one to
/// report.
fn warm_up(gpu: Gpu) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let path: &Path = &std::env::temp_dir().join(format!("SnapLite-{}.mp4", std::process::id()));
    if Mp4Writer::new(path, (640, 360), 30, true, Frames::OnGpu(&gpu), true).is_ok() {
        trace::mark("encoder warmed up");
    }
    let _ = fs::remove_file(path);
}
