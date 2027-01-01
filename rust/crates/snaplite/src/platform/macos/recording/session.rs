//! One recording, on its own thread: waits for the area, then takes a frame at every slot of the frame rate until it is stopped. Pauses
//! are left out of the video.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use snaplite_core::corners::Corners;
use snaplite_core::recording::clock::{RecordingClock, SECOND};
use snaplite_core::recording::flow::RecordingRequest;
use snaplite_core::recording::frame;
use snaplite_core::recording::gif::GifWriter;
use snaplite_core::recording::plan::{FrameClock, RecordingEnd, RecordingIssues, VideoPlan};
use snaplite_core::recording::session::{EncoderState, FirstFrame};
use snaplite_core::recording::setup::RecordingSetup;
use snaplite_core::strings;
use snaplite_core::watermark::Watermark;

use super::super::now;
use super::super::screen::{self, Display, Displays};
use super::audio::AudioCapture;
use super::clicks::Clicks;
use super::pointer::PointerWatch;
use super::source::{self, Extras, Gone, Painted, Picture, Source};
use super::writer::VideoWriter;
use crate::{error_log, trace};

/// What the session tells, from its own thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The first frame is taken.
    Started,
    /// The file is complete.
    Ended,
}

/// What the recorder knows that the thread cannot ask for.
pub struct Begin {
    pub request: RecordingRequest,
    pub display: Display,
    /// All of them, to know where the pointer is.
    pub displays: Displays,
    /// The numbers of the windows that must not be in the video.
    pub left_out: Vec<isize>,
    /// Where the mouse is clicked, if that is to be seen or heard.
    pub clicks: Option<Clicks>,
    pub chosen_at: i64,
    /// When the countdown ends, on the clock of [`now`].
    pub starts_at: i64,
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
    /// The recording stops when less than `min_free` bytes are left on the disk.
    pub fn new(min_free: u64, tell: impl Fn(Event) + Send + Sync + 'static) -> io::Result<Self> {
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
        let work = move || run(its_shared, min_free);
        let thread = thread::Builder::new().name("Recording".into()).stack_size(1024 * 1024).spawn(work)?;
        Ok(Self { shared, thread })
    }

    pub fn begin(&self, begin: Begin) {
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

fn run(shared: Arc<Shared>, min_free: u64) {
    be_on_time();
    trace::start("recording");
    let mut recording = Recording {
        shared: shared.clone(),
        min_free,
        setup: RecordingSetup::default(),
        path: PathBuf::new(),
        end: RecordingEnd::NothingRecorded,
    };
    if let Err(e) = recording.prepare_and_record() {
        error_log::log(&format!("recording: {e}"));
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
    Gif(Box<GifWriter<BufWriter<File>>>),
}

impl Target {
    fn write(&mut self, picture: &Picture, time: i64, duration: i64) -> Result<(), String> {
        match self {
            Self::Video(writer) => writer.write(&picture.0, time, duration),
            Self::Gif(gif) => {
                let copied = source::with_rows(&picture.0, true, |rows| {
                    gif.write(time, |pixels| {
                        for (y, to) in pixels.chunks_exact_mut(rows.width).enumerate().take(rows.height) {
                            // SAFETY: the row is only read.
                            to.copy_from_slice(unsafe { rows.row(y) });
                        }
                    })
                });
                copied.ok_or("a picture cannot be read")?.map_err(|e| e.to_string())
            }
        }
    }
}

struct Recording {
    shared: Arc<Shared>,
    min_free: u64,
    setup: RecordingSetup,
    path: PathBuf,
    end: RecordingEnd,
}

impl Recording {
    fn note(&self, issues: RecordingIssues) {
        self.shared.issues.fetch_or(issues.bits(), Ordering::AcqRel);
    }

    fn prepare_and_record(&mut self) -> Result<(), String> {
        // The first question takes long. Asked while the user chooses, it costs nothing.
        let _ = screen::content();
        let Some(begin) = self.shared.wait_for_begin() else {
            self.end = self.shared.reason.get().copied().filter(|r| *r == RecordingEnd::Failed).unwrap_or(self.end);
            return Ok(());
        };
        let RecordingRequest { area, setup, corners, watermark, path } = begin.request.clone();
        (self.setup, self.path) = (setup.effective(), path);
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        if self.is_disk_full() {
            self.end = RecordingEnd::DiskFull;
            return Ok(());
        }
        let mut plan = VideoPlan::new(area, begin.display.pixels);
        if self.setup.gif {
            plan = plan.for_gif();
        } else if plan.is_reduced() {
            self.note(RecordingIssues::REDUCED);
        }
        trace::mark(&format!("area {:?}, {} x {}, {:?}", plan.source, plan.width, plan.height, self.setup));
        let clicks = begin.clicks.as_ref();
        let mut sound = AudioCapture::new(self.setup.system_sound, self.setup.microphone, || self.shared.is_stopped());
        self.note(sound.issues());
        sound.clicks = clicks.filter(|_| self.setup.click_sound).map(|c| c.count.clone());
        let rings = clicks.filter(|_| self.setup.click_mark).map(|c| c.rings.clone());
        // Followed until the recording ends.
        let pixels = begin.display.scale * frame::video_scale(plan).0 as f64;
        let follow = self.setup.pointer.then(|| PointerWatch::new(begin.displays.clone(), pixels)).flatten();
        let extras = Extras {
            pointer: self.setup.pointer,
            painted: follow.as_ref().map(|f| f.pointer.clone()),
            rings,
            covers: if self.setup.gif { Vec::new() } else { corners.covers(plan) },
            watermark: Watermark::new(&watermark),
            stamp: self.setup.stamp,
        };
        if self.shared.is_stopped() {
            return Ok(());
        }
        let source = Source::new(plan, begin.display, &begin.left_out, extras, &sound)?;
        trace::mark("the stream has begun");
        self.record(source, sound, &corners, (begin.chosen_at, begin.starts_at))
    }

    fn is_disk_full(&self) -> bool {
        let folder = self.path.parent().filter(|f| !f.as_os_str().is_empty());
        folder.is_some_and(|f| free_space(f) < self.min_free)
    }

    fn record(&mut self, mut source: Source, mut sound: AudioCapture, corners: &Corners, first_frame: (i64, i64)) -> Result<(), String> {
        let plan = source.plan;
        if self.shared.is_stopped() {
            return Ok(()); // while the area was on its way: no file at all
        }
        let mut target = if self.setup.gif {
            let file = File::create(&self.path).map_err(|e| e.to_string())?;
            let file = BufWriter::with_capacity(256 * 1024, file);
            let gif = GifWriter::new(file, plan.width, plan.height).map_err(|e| e.to_string())?;
            Target::Gif(Box::new(gif.with_holes(corners.holes(plan))))
        } else {
            let writer = VideoWriter::new(&self.path, plan, self.setup.fps, sound.has_sound())?;
            if sound.has_sound() && !writer.has_sound() {
                self.note(RecordingIssues::AUDIO_FAILED);
            }
            Target::Video(writer)
        };

        let result = self.wait_and_capture(&mut source, &mut target, &mut sound, first_frame);
        trace::mark("frames done");
        let video_end = *result.as_ref().unwrap_or(&0);
        sound.finish(video_end);
        self.note(sound.issues());
        let finished = match target {
            Target::Video(writer) => writer.finish().map(|has_all| {
                if !has_all && self.end == RecordingEnd::Saved {
                    self.end = RecordingEnd::EncoderBusy;
                }
            }),
            Target::Gif(gif) => gif.finish(video_end).and_then(|mut f| f.flush()).map_err(|e| e.to_string()),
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
            error_log::log(&format!("the end of the video: {e}"));
        }
        Ok(())
    }

    /// Returns how long the video is.
    fn wait_and_capture(
        &mut self,
        source: &mut Source,
        target: &mut Target,
        sound: &mut AudioCapture,
        (chosen_at, starts_at): (i64, i64),
    ) -> Result<i64, String> {
        let first = FirstFrame::new(now(), chosen_at, starts_at);
        while !first.is_over(now(), source.has_picture(), source.is_gone().is_some()) {
            if self.shared.wait(SECOND / 200) {
                return Ok(0);
            }
        }
        if source.is_gone() == Some(Gone::Stopped) {
            return Ok(0);
        }
        if !source.has_picture() {
            return Err(strings::screen_unreadable().into());
        }
        self.end = RecordingEnd::Saved;
        let captured = self.capture(source, target, sound);
        if self.end == RecordingEnd::Saved
            && let Some(&reason) = self.shared.reason.get()
        {
            self.end = reason;
        }
        captured
    }

    fn capture(&mut self, source: &mut Source, target: &mut Target, sound: &mut AudioCapture) -> Result<i64, String> {
        let mut slots = FrameClock::new(self.setup.fps);
        // The video is made a little later than what it shows, so that the pictures of every moment are there.
        let clock = Arc::new(RecordingClock::new(source.first_moment()));
        let (mut written, mut latest, mut busy) = (0i64, 0, None);
        // Frames that were the same as the one before, the last of them if no other one came after it, and when the last one was
        // written.
        let (mut unchanged, mut left_out, mut last_written) = (0, None, i64::MIN / 2);
        // When the free space on the disk is looked at next.
        let mut next_check = 2 * SECOND;
        let result = loop {
            match source.is_gone() {
                Some(Gone::Stopped) => break Ok(()), // as if by the bar
                Some(Gone::Lost) => {
                    self.end = RecordingEnd::DisplayChanged;
                    break Ok(());
                }
                None => {}
            }
            if clock.is_paused() {
                if self.shared.wait(SECOND / 10) {
                    break Ok(());
                }
                continue;
            }
            let moment = now() - source::LATENCY;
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
            let (state, copy) = match target {
                Target::Video(writer) => (writer.look(moment), writer.wants_copies()),
                Target::Gif(_) => (Ok(EncoderState::Ready), false),
            };
            match state {
                Ok(EncoderState::Ready) => {}
                Ok(EncoderState::Busy | EncoderState::Silent) => {
                    // The slot stays due, to be made up for.
                    busy.get_or_insert(moment);
                    self.shared.wait(SECOND / 500);
                    continue;
                }
                Ok(EncoderState::Stuck) => {
                    self.end = RecordingEnd::EncoderBusy;
                    break Ok(());
                }
                Err(e) => break Err(e),
            }
            if let Some(since) = busy.take() {
                trace::mark(&format!("encoder was busy for {} ms", (moment - since) / 10_000));
            }
            let (slot, stays) = slots.take(time);
            latest = latest.max(time - slots.time_of(slot));
            if slots.time_of(slot) >= next_check {
                next_check = slots.time_of(slot) + 2 * SECOND;
                if written > 0 && self.is_disk_full() {
                    self.end = RecordingEnd::DiskFull;
                    break Ok(());
                }
            }
            // A frame that shows what the one before did only makes that one stay longer, but every second has one of its own, so
            // that the end of the file is never far back.
            let fresh = slots.time_of(slot) - last_written >= SECOND;
            let picture = match source.picture(moment, copy, fresh) {
                Some(Painted::New(picture)) => picture,
                Some(Painted::Same) => {
                    (unchanged, left_out) = (unchanged + 1, Some((slot, stays)));
                    continue;
                }
                None => break Err("a picture cannot be painted on".into()),
            };
            if let Err(e) = target.write(&picture, slots.time_of(slot), slots.duration_of(slot, stays)) {
                break Err(e);
            }
            (last_written, left_out) = (slots.time_of(slot), None);
            if written == 0 {
                // Sound starts with the first frame, on the same clock.
                if let Target::Video(writer) = target {
                    sound.start(clock.clone(), Box::new(writer.sound_sink()));
                }
                let _ = self.shared.clock.set(clock.clone());
                (self.shared.tell)(Event::Started);
            }
            written += 1;
        };
        // The last frame stays until the end.
        if let (Ok(()), Some((slot, stays))) = (&result, left_out) {
            let (moment, copy) = (now() - source::LATENCY, matches!(target, Target::Video(w) if w.wants_copies()));
            if let Some(Painted::New(picture)) = source.picture(moment, copy, true) {
                let _ = target.write(&picture, slots.time_of(slot), slots.duration_of(slot, stays));
            }
        }
        let (skipped, all) = (slots.skipped(), slots.next_slot());
        trace::mark(&format!(
            "{written} frames, {unchanged} the same, {skipped} slots skipped of {all}, up to {} ms late",
            latest / 10_000
        ));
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
        about.f_bavail as u64 * about.f_frsize
    }
}

/// Asks macOS to wake this thread when it wants to, not a few milliseconds later to save power: every frame has its time.
fn be_on_time() {
    const USER_INTERACTIVE: u32 = 0x21;
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }
    // SAFETY: this only concerns the thread that calls it.
    unsafe { pthread_set_qos_class_self_np(USER_INTERACTIVE, 0) };
}
