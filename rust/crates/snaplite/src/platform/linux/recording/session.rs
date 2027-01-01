//! One recording, on its own thread: looks for an encoder and opens the sound as soon as it is created, waits for the area, then takes
//! a frame at every slot of the frame rate until it is stopped. Pauses are left out of the video.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use snaplite_core::geometry::Point;
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::clock::{RecordingClock, SECOND};
use snaplite_core::recording::flow::RecordingRequest;
use snaplite_core::recording::gif::GifWriter;
use snaplite_core::recording::plan::{FrameClock, RecordingEnd, RecordingIssues};
use snaplite_core::recording::session::FirstFrame;
use snaplite_core::recording::setup::RecordingSetup;
use snaplite_core::scaling::Scaler;
use snaplite_core::watermark::Watermark;

use super::super::{crash, now, screen, x};
use super::audio::AudioCapture;
use super::clicks::ClickWatch;
use super::screencast::Permission;
use super::source::{Extras, Frames, Source};
use super::writer::{self, VideoWriter};
use crate::trace;

/// Pictures on their way to the encoder. With fewer, a moment in which it is slow would already cost a frame.
const FRAMES: usize = 5;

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
    permission: Option<Permission>,
    chosen_at: i64,
    /// When the countdown ends.
    starts_at: i64,
}

#[derive(Default)]
struct Signals {
    begin: Option<Begin>,
    is_stopped: bool,
    has_paused: bool,
}

struct Shared {
    signals: Mutex<Signals>,
    changed: Condvar,
    /// The first reason to stop that came from outside.
    reason: OnceLock<RecordingEnd>,
    discard: AtomicBool,
    /// Runs from the first frame on.
    clock: OnceLock<Arc<RecordingClock>>,
    issues: AtomicU8,
    end: OnceLock<RecordingEnd>,
    tell: Box<dyn Fn(Event) + Send + Sync>,
}

impl Shared {
    fn signals(&self) -> MutexGuard<'_, Signals> {
        self.signals.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn signal(&self, change: impl FnOnce(&mut Signals)) {
        change(&mut self.signals());
        self.changed.notify_all();
    }

    fn is_stopped(&self) -> bool {
        self.signals().is_stopped
    }

    /// Waits so long, in 100 ns units, or until it is stopped or paused. Returns whether it is stopped.
    fn wait(&self, time: i64) -> bool {
        let patience = Duration::from_nanos(time.max(0) as u64 * 100);
        let (mut signals, _) = self
            .changed
            .wait_timeout_while(self.signals(), patience, |s| !s.is_stopped && !s.has_paused)
            .unwrap_or_else(PoisonError::into_inner);
        signals.has_paused = false;
        signals.is_stopped
    }

    /// Waits until the area is chosen, or it is stopped.
    fn wait_for_begin(&self) -> Option<Begin> {
        let waiting = self.changed.wait_while(self.signals(), |s| !s.is_stopped && s.begin.is_none());
        let mut signals = waiting.unwrap_or_else(PoisonError::into_inner);
        if signals.is_stopped { None } else { signals.begin.take() }
    }
}

pub struct RecordingSession {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
}

impl RecordingSession {
    /// `expected` is what the user recorded with last, to prepare for: most likely it stays the same. The recording stops when less
    /// than `min_free` bytes are left on the disk.
    pub fn new(expected: RecordingSetup, min_free: u64, tell: impl Fn(Event) + Send + Sync + 'static) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            signals: Mutex::default(),
            changed: Condvar::new(),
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

    /// `starts_at` is when the countdown ends, on the clock of [`now`]. `permission` is what the desktop allowed on Wayland.
    pub fn begin(&self, request: RecordingRequest, permission: Option<Permission>, starts_at: i64) {
        let begin = Begin { request, permission, chosen_at: now(), starts_at };
        self.shared.signal(|s| s.begin = Some(begin));
    }

    /// Pauses, or goes on after a pause. Returns false when nothing is being recorded yet or any more.
    pub fn toggle_pause(&self) -> bool {
        let Some(clock) = self.shared.clock.get().filter(|_| !self.shared.is_stopped()) else { return false };
        if clock.is_paused() {
            clock.resume(now());
        } else {
            clock.pause(now());
        }
        self.shared.signal(|s| s.has_paused = true);
        true
    }

    pub fn stop(&self) {
        self.shared.signal(|s| s.is_stopped = true);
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
    pub fn wait(&self, patience: Duration) -> bool {
        let until = Instant::now() + patience;
        while !self.thread.is_finished() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        self.thread.is_finished()
    }
}

fn run(shared: Arc<Shared>, setup: RecordingSetup, min_free: u64) {
    trace::start("recording");
    let mut recording = Recording { shared: shared.clone(), min_free, setup, path: PathBuf::new(), end: RecordingEnd::NothingRecorded };
    if let Err(e) = recording.prepare_and_record() {
        crash::log(&format!("recording: {e}"));
        recording.end = RecordingEnd::after_error(recording.is_disk_full(), shared.clock.get().is_some());
    }
    if shared.discard.load(Ordering::Acquire) {
        let _ = fs::remove_file(&recording.path);
        recording.end = RecordingEnd::NothingRecorded;
    }
    let _ = shared.end.set(recording.end);
    trace::flush();
    (shared.tell)(Event::Ended);
}

/// Where the frames go: into a video or into a GIF.
enum Target {
    Video(VideoWriter),
    Gif {
        gif: Box<GifWriter<BufWriter<File>>>,
        /// Where the GIF is smaller than the area.
        reduced: Option<(Scaler, Bitmap)>,
    },
}

struct Recording {
    shared: Arc<Shared>,
    min_free: u64,
    /// As expected before the user has chosen, then as chosen.
    setup: RecordingSetup,
    path: PathBuf,
    end: RecordingEnd,
}

impl Recording {
    fn note(&self, issues: RecordingIssues) {
        self.shared.issues.fetch_or(issues.bits(), Ordering::AcqRel);
    }

    fn prepare_and_record(&mut self) -> Result<(), String> {
        x::connect()?;
        let expected = self.setup;
        let mut sound = AudioCapture::new(expected.system_sound, expected.microphone);
        if !expected.gif {
            // Not waited for: whoever needs it first does.
            let _ = thread::Builder::new().name("Encoder".into()).spawn(|| _ = writer::encoder());
        }
        let Some(begin) = self.shared.wait_for_begin() else {
            self.end = self.shared.reason.get().copied().filter(|r| *r == RecordingEnd::Failed).unwrap_or(self.end);
            return Ok(());
        };
        let RecordingRequest { area, setup, watermark, path, .. } = begin.request.clone();
        (self.setup, self.path) = (setup.effective(), path);
        if (self.setup.system_sound, self.setup.microphone) != (expected.system_sound, expected.microphone) {
            sound = AudioCapture::new(self.setup.system_sound, self.setup.microphone);
        }
        if (!self.setup.gif || begin.permission.is_some()) && writer::encoder().is_none() {
            self.end = RecordingEnd::NoMediaFoundation;
            return Ok(());
        }
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        if self.is_disk_full() {
            self.end = RecordingEnd::DiskFull;
            return Ok(());
        }
        let needs_clicks = (self.setup.click_mark || self.setup.click_sound) && !screen::is_wayland();
        let clicks = needs_clicks.then(|| ClickWatch::new(area)).transpose().map_err(|e| e.to_string())?;
        let rings = clicks.as_ref().filter(|_| self.setup.click_mark).map(|c| c.rings.clone());
        sound.clicks = clicks.as_ref().filter(|_| self.setup.click_sound).map(|c| c.count.clone());
        let extras = Extras { pointer: self.setup.pointer, rings, watermark: Watermark::new(&watermark), stamp: self.setup.stamp };
        let source = Source::new(area, begin.permission, extras)?;
        self.record(source, sound, (begin.chosen_at, begin.starts_at))
    }

    fn is_disk_full(&self) -> bool {
        let folder = self.path.parent().filter(|f| !f.as_os_str().is_empty());
        folder.is_some_and(|f| free_space(f) < self.min_free)
    }

    fn record(&mut self, mut source: Source, mut sound: AudioCapture, first_frame: (i64, i64)) -> Result<(), String> {
        if self.setup.gif {
            source.plan = source.plan.for_gif();
        } else if source.plan.is_reduced() {
            self.note(RecordingIssues::REDUCED);
        }
        let plan = source.plan;
        trace::mark(&format!("area {:?}, {:?}", plan.source, self.setup));
        sound.settle(Duration::from_secs(2));
        self.note(sound.issues());
        if self.shared.is_stopped() {
            return Ok(()); // while the area was on its way: no file at all
        }
        // Dropped last, as the encoder reads from them.
        let mut frames = source.frames(if self.setup.gif { 1 } else { FRAMES });
        let mut target = if self.setup.gif {
            let file = File::create(&self.path).map_err(|e| e.to_string())?;
            let file = BufWriter::with_capacity(256 * 1024, file);
            let from = (plan.source.width(), plan.source.height());
            let reduced = || (Scaler::new(from, (plan.width, plan.height)), Bitmap::new(plan.width, plan.height));
            Target::Gif {
                gif: Box::new(GifWriter::new(file, plan.width, plan.height).map_err(|e| e.to_string())?),
                reduced: plan.is_reduced().then(reduced),
            }
        } else {
            let writer = VideoWriter::new(&self.path, plan, self.setup.fps, sound.has_sound())?;
            self.path = writer.path.clone();
            if sound.has_sound() && !writer.has_sound() {
                self.note(RecordingIssues::AUDIO_FAILED);
            }
            Target::Video(writer)
        };

        let result = self.wait_and_capture(&mut source, &mut frames, &mut target, &mut sound, first_frame);
        trace::mark("frames done");
        let video_end = *result.as_ref().unwrap_or(&0);
        sound.finish(video_end);
        self.note(sound.issues());
        let finished = match target {
            Target::Video(writer) => writer.finish(),
            Target::Gif { gif, .. } => gif.finish(video_end).and_then(|mut f| f.flush()).map_err(|e| e.to_string()),
        };
        trace::mark(&format!("finished: {finished:?}"));
        // A file without a single frame is of no use, also when the app is not there to clean up. The end of the countdown had come,
        // but the recording was stopped before the frame.
        if self.shared.clock.get().is_none() {
            let _ = fs::remove_file(&self.path);
            self.end = self.end.without_a_frame();
        }
        result?;
        // What was written before still plays.
        if let Err(e) = finished
            && self.end == RecordingEnd::Saved
        {
            self.end = RecordingEnd::after_error(self.is_disk_full(), true);
            crash::log(&format!("the end of the video: {e}"));
        }
        Ok(())
    }

    /// Returns how long the video is.
    fn wait_and_capture(
        &mut self,
        source: &mut Source,
        frames: &mut Frames,
        target: &mut Target,
        sound: &mut AudioCapture,
        (chosen_at, starts_at): (i64, i64),
    ) -> Result<i64, String> {
        let first = FirstFrame::new(now(), chosen_at, starts_at);
        while !first.is_over(now(), true, !source.update()) {
            if self.shared.wait(SECOND / 200) {
                return Ok(0);
            }
        }
        self.end = RecordingEnd::Saved;
        let captured = self.capture(source, frames, target, sound);
        if self.end == RecordingEnd::Saved
            && let Some(&reason) = self.shared.reason.get()
        {
            self.end = reason;
        }
        captured
    }

    fn capture(&mut self, source: &mut Source, frames: &mut Frames, target: &mut Target, sound: &mut AudioCapture) -> Result<i64, String> {
        let mut slots = FrameClock::new(self.setup.fps);
        let clock = Arc::new(RecordingClock::new(now()));
        let (mut written, mut latest, mut busy) = (0i64, 0, None);
        let result = loop {
            if clock.is_paused() {
                // Pictures are still taken, or an old one would be shown when the recording goes on.
                if self.shared.wait(SECOND / 10) {
                    break Ok(());
                }
                if !source.update() {
                    self.end = RecordingEnd::DisplayChanged;
                    break Ok(());
                }
                continue;
            }
            let moment = now();
            let time = clock.time_at(moment);
            let wait = slots.wait(time);
            if wait > 0 {
                if self.shared.wait(wait) {
                    break Ok(());
                }
                continue;
            }
            if self.shared.is_stopped() {
                break Ok(());
            }
            let Some((picture, owner)) = frames.next() else {
                // The encoder still holds them all. The slot stays due, to be made up for.
                busy.get_or_insert(moment);
                if let Target::Video(writer) = target
                    && let Some(e) = writer.error()
                {
                    break Err(e);
                }
                self.shared.wait(SECOND / 500);
                continue;
            };
            if let Some(since) = busy.take() {
                trace::mark(&format!("encoder was busy for {} ms", (moment - since) / 10_000));
            }
            let (slot, stays) = slots.take(time);
            latest = latest.max(time - slots.time_of(slot));
            if !source.update() || !source.fill(picture, moment) {
                self.end = RecordingEnd::DisplayChanged;
                break Ok(());
            }
            let written_so = match target {
                // SAFETY: the picture is not touched again before its owner is dropped, and it is there for longer than the writer.
                Target::Video(writer) => unsafe {
                    writer.write(&picture.bitmap, owner, slots.time_of(slot), slots.duration_of(slot, stays))
                },
                Target::Gif { gif, reduced } => {
                    let picture = match reduced {
                        Some((scaler, to)) => {
                            let all = to.bounds();
                            scaler.scale(&picture.bitmap, Point::default(), all, to);
                            &*to
                        }
                        None => &picture.bitmap,
                    };
                    gif.write(slots.time_of(slot), |pixels| pixels.copy_from_slice(picture)).map_err(|e| e.to_string())
                }
            };
            if let Err(e) = written_so {
                break Err(e);
            }
            if written == 0 {
                // Sound starts with the first frame, on the same clock.
                if let Target::Video(writer) = target {
                    sound.start(clock.clone(), Box::new(writer.sound_sink()));
                }
                let _ = self.shared.clock.set(clock.clone());
                (self.shared.tell)(Event::Started);
            }
            written += 1;
            if written % (self.setup.fps as i64 * 2) == 0 && self.is_disk_full() {
                self.end = RecordingEnd::DiskFull;
                break Ok(());
            }
        };
        let (skipped, all) = (slots.skipped(), slots.next_slot());
        trace::mark(&format!("{written} frames, {skipped} slots skipped of {all}, up to {} ms late", latest / 10_000));
        result.map(|()| slots.time_of(all))
    }
}

/// So many bytes can be written there.
fn free_space(folder: &Path) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else { return u64::MAX };
    // SAFETY: the answer is written before it is read.
    unsafe {
        let mut about: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(path.as_ptr(), &mut about) != 0 {
            return u64::MAX;
        }
        about.f_bavail as u64 * about.f_frsize as u64
    }
}
