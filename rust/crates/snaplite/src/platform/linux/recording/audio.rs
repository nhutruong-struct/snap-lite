//! Records the sound the computer plays and the microphone, each when asked, from PulseAudio or from PipeWire, which speaks the same
//! language. Both convert to 48 kHz stereo. The sound of mouse clicks can be mixed in. A source that cannot be used is reported in the
//! issues and the recording goes on without it.

use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use snaplite_core::recording::clock::{RecordingClock, SECOND};
use snaplite_core::recording::mixer::{self, AudioMixer, CHANNELS, RATE};
use snaplite_core::recording::plan::RecordingIssues;

use super::super::library::library;
use super::super::{crash, now};
use crate::trace;

/// Sound is taken this long after it was recorded, so that what is still on its way is not cut off, also on a busy computer.
const MARGIN: i64 = SECOND / 2;
/// What is read at once: 10 ms.
const FRAMES: usize = RATE as usize / 100;

const RECORD: c_int = 2;
const FLOAT: c_int = 5; // 32 bits, the lowest byte first
const NOT_ALLOWED: c_int = 1;
const NOT_THERE: c_int = 5;
const NO_SERVER: c_int = 6;

#[repr(C)]
pub struct Format {
    kind: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
pub struct Buffering {
    most: u32,
    unused: [u32; 3],
    piece: u32,
}

library!(Pulse, [c"libpulse-simple.so.0"], {
    fn pa_simple_new(*const c_char, *const c_char, c_int, *const c_char, *const c_char, *const Format, *const c_void, *const Buffering, *mut c_int) -> *mut c_void;
    fn pa_simple_read(*mut c_void, *mut c_void, usize, *mut c_int) -> c_int;
    fn pa_simple_get_latency(*mut c_void, *mut c_int) -> u64;
    fn pa_simple_free(*mut c_void);
});

/// Takes interleaved 16-bit stereo samples and the time at which they start.
pub type WriteSamples = Box<dyn FnMut(&[i16], i64) -> Result<(), String> + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Device {
    Speakers,
    Microphone,
}

impl Device {
    /// As the server calls whatever the user has chosen.
    fn name(self) -> &'static CStr {
        if self == Self::Speakers { c"@DEFAULT_MONITOR@" } else { c"@DEFAULT_SOURCE@" }
    }

    fn issue(self, error: c_int) -> RecordingIssues {
        match (self, error) {
            (Self::Microphone, NOT_ALLOWED) => RecordingIssues::MICROPHONE_BLOCKED,
            (Self::Microphone, NOT_THERE) => RecordingIssues::NO_MICROPHONE,
            (Self::Speakers, NOT_ALLOWED | NOT_THERE | NO_SERVER) => RecordingIssues::NO_SPEAKERS,
            _ => RecordingIssues::AUDIO_FAILED,
        }
    }
}

/// An open stream of a device.
struct Stream {
    pulse: &'static Pulse,
    object: *mut c_void,
}

impl Stream {
    fn open(device: Device) -> Result<Self, c_int> {
        let pulse = Pulse::get().ok_or(NO_SERVER)?;
        let format = Format { kind: FLOAT, rate: RATE as u32, channels: CHANNELS as u8 };
        let buffering = Buffering { most: u32::MAX, unused: [u32::MAX; 3], piece: (FRAMES * CHANNELS * 4) as u32 };
        let mut error = 0;
        // PulseAudio changes the rights of new files for a moment. Two that do so at once leave them changed, and only the user
        // could read the video.
        static ONE_BY_ONE: Mutex<()> = Mutex::new(());
        let _turn = ONE_BY_ONE.lock().unwrap_or_else(PoisonError::into_inner);
        // SAFETY: everything that is passed lives until the call returns.
        let object = unsafe {
            (pulse.pa_simple_new)(
                null(),
                c"SnapLite".as_ptr(),
                RECORD,
                device.name().as_ptr(),
                c"Video".as_ptr(),
                &format,
                null(),
                &buffering,
                &mut error,
            )
        };
        if object.is_null() { Err(error) } else { Ok(Self { pulse, object }) }
    }

    /// Waits for the next samples. Returns when the first of them was heard.
    fn read(&self, samples: &mut [f32]) -> Result<i64, c_int> {
        let mut error = 0;
        // SAFETY: there is room for so many bytes.
        let (result, latency) = unsafe {
            let result = (self.pulse.pa_simple_read)(self.object, samples.as_mut_ptr().cast(), size_of_val(samples), &mut error);
            (result, (self.pulse.pa_simple_get_latency)(self.object, null_mut()))
        };
        if result < 0 {
            return Err(error);
        }
        let waited = if latency == u64::MAX { 0 } else { latency.min(1_000_000) as i64 * 10 };
        Ok(now() - waited - (samples.len() / CHANNELS) as i64 * SECOND / RATE)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: this was the last use.
        unsafe { (self.pulse.pa_simple_free)(self.object) };
    }
}

/// What a source has heard and nobody has taken yet: when each piece starts, and its samples.
type Heard = Arc<Mutex<VecDeque<(i64, Vec<f32>)>>>;

struct Source {
    device: Device,
    /// Tells once whether the device could be opened.
    opened: Option<Receiver<Result<(), c_int>>>,
    heard: Heard,
    /// Nothing is listened to before.
    is_wanted: Arc<AtomicBool>,
    pieces: u32,
}

impl Source {
    /// The sound of the computer is listened to at once, so that it is there with the first frame. The microphone is not in use before
    /// the recording is.
    fn new(device: Device) -> Self {
        let (tell, opened) = mpsc::channel();
        let (heard, is_wanted) = (Heard::default(), Arc::new(AtomicBool::new(device == Device::Speakers)));
        let (its_heard, its_wanted) = (heard.clone(), is_wanted.clone());
        // Nobody waits for the end of this thread: a server that hangs must not hold up the video.
        let work = move || listen(device, &tell, &its_heard, &its_wanted);
        let started = thread::Builder::new().name("Sound source".into()).stack_size(256 * 1024).spawn(work);
        Self { device, opened: started.is_ok().then_some(opened), heard, is_wanted, pieces: 0 }
    }

    fn take(&self) -> VecDeque<(i64, Vec<f32>)> {
        std::mem::take(&mut *self.heard.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn listen(device: Device, tell: &mpsc::Sender<Result<(), c_int>>, heard: &Heard, is_wanted: &AtomicBool) {
    let mut stream = Stream::open(device);
    trace::mark(&format!("sound of {device:?}: {:?}", stream.as_ref().err()));
    let _ = tell.send(stream.as_ref().map(|_| ()).map_err(|&e| e));
    if device == Device::Microphone && stream.is_ok() {
        // It was only opened to know that it is there.
        stream = Err(0);
        while !is_wanted.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(5));
        }
        stream = Stream::open(device).or(stream);
    }
    // As long as the program runs. A device that is gone is looked for again, or the one that the user has chosen instead.
    loop {
        let Ok(open) = &stream else {
            if Arc::strong_count(heard) == 1 {
                return;
            }
            thread::sleep(Duration::from_secs(1));
            stream = Stream::open(device);
            continue;
        };
        let mut samples = vec![0f32; FRAMES * CHANNELS];
        match open.read(&mut samples) {
            Ok(moment) => {
                let mut heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
                heard.push_back((moment, samples));
                if heard.len() > 300 {
                    heard.pop_front(); // nobody records yet
                }
            }
            Err(e) => {
                trace::mark(&format!("sound of {device:?} lost: {e}"));
                stream = Err(e);
            }
        }
    }
}

/// What the thread for the sound works with.
struct Track {
    sources: Vec<Source>,
    /// How often the mouse was clicked, and how many of those are heard already.
    clicks: Option<(Arc<AtomicU32>, u32)>,
    click: Vec<f32>,
    mixer: AudioMixer,
    clock: Arc<RecordingClock>,
    write: WriteSamples,
    chunk: Vec<i16>,
    has_failed: bool,
}

impl Track {
    /// Whatever happens to the sound, the video goes on and is finished; the rest of the sound is silence.
    fn attempt(&mut self, step: impl FnOnce(&mut Self) -> Result<(), String>) {
        if let Err(e) = step(self) {
            crash::log(&format!("sound: {e}"));
            self.has_failed = true;
        }
    }

    fn run(&mut self, stop: &AtomicBool) -> Result<(), String> {
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(10));
            self.add_click();
            self.read();
            self.write_up_to(mixer::frame_at(self.clock.time_at(now() - MARGIN)))?;
        }
        Ok(())
    }

    /// Clicks are the last source of the mixer.
    fn add_click(&mut self) {
        let Some((count, heard)) = &mut self.clicks else { return };
        let count = count.load(Ordering::Acquire);
        if std::mem::replace(heard, count) != count && !self.clock.is_paused() {
            self.mixer.add(self.sources.len(), mixer::frame_at(self.clock.time_at(now())), &self.click);
        }
    }

    fn read(&mut self) {
        for (i, source) in self.sources.iter_mut().enumerate() {
            for (moment, samples) in source.take() {
                source.pieces += 1;
                // What was recorded during a pause is not part of the video.
                if !self.clock.was_paused_at(moment) {
                    self.mixer.add(i, mixer::frame_at(self.clock.time_at(moment)), &samples);
                }
            }
        }
    }

    fn write_up_to(&mut self, end: i64) -> Result<(), String> {
        loop {
            let from = self.mixer.taken();
            let frames = self.mixer.take(end, &mut self.chunk);
            if frames == 0 {
                return Ok(());
            }
            (self.write)(&self.chunk[..frames * CHANNELS], mixer::time_of(from))?;
        }
    }
}

struct Running {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Track>,
}

pub struct AudioCapture {
    sources: Vec<Source>,
    issues: RecordingIssues,
    /// Set before the start to have the clicks heard: how many there were so far.
    pub clicks: Option<Arc<AtomicU32>>,
    running: Option<Running>,
}

impl AudioCapture {
    /// Begins to open the sources that were asked for.
    pub fn new(system: bool, microphone: bool) -> Self {
        let devices = [(system, Device::Speakers), (microphone, Device::Microphone)];
        let sources = devices.into_iter().filter(|d| d.0).map(|d| Source::new(d.1)).collect();
        Self { sources, issues: RecordingIssues::NONE, clicks: None, running: None }
    }

    /// Waits until it is known which sources there are, but not for long: one that takes its time comes later.
    pub fn settle(&mut self, patience: Duration) {
        let until = Instant::now() + patience;
        self.sources.retain_mut(|source| {
            let answer = source.opened.as_ref().map(|c| c.recv_timeout(until.saturating_duration_since(Instant::now())));
            let issue = match answer {
                Some(Ok(Ok(())) | Err(RecvTimeoutError::Timeout)) => return true,
                Some(Ok(Err(error))) => source.device.issue(error),
                _ => RecordingIssues::AUDIO_FAILED,
            };
            self.issues |= issue;
            false
        });
    }

    pub fn issues(&self) -> RecordingIssues {
        self.issues
    }

    pub fn has_sound(&self) -> bool {
        !self.sources.is_empty() || self.clicks.is_some()
    }

    /// Starts recording, with the first video frame.
    pub fn start(&mut self, clock: Arc<RecordingClock>, write: WriteSamples) {
        if !self.has_sound() || self.running.is_some() {
            return;
        }
        let (sources, clicks) = (std::mem::take(&mut self.sources), self.clicks.take());
        for source in &sources {
            source.take(); // from before the first frame
            source.is_wanted.store(true, Ordering::Release);
        }
        let clicks = clicks.map(|count| (count.clone(), count.load(Ordering::Acquire)));
        let mut track = Track {
            mixer: AudioMixer::new(sources.len() + clicks.is_some() as usize),
            click: if clicks.is_some() { mixer::click() } else { Vec::new() },
            sources,
            clicks,
            clock,
            write,
            chunk: vec![0; RATE as usize / 10 * CHANNELS],
            has_failed: false,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let its_stop = stop.clone();
        let work = move || {
            track.attempt(|t| t.run(&its_stop));
            track
        };
        match thread::Builder::new().name("Sound".into()).stack_size(256 * 1024).spawn(work) {
            Ok(thread) => self.running = Some(Running { stop, thread }),
            Err(_) => self.issues |= RecordingIssues::AUDIO_FAILED,
        }
    }

    /// Stops and writes the sound up to the end of the video, silence where there was none.
    pub fn finish(&mut self, video_end: i64) {
        let Some(running) = self.running.take() else { return };
        running.stop.store(true, Ordering::Relaxed);
        let Ok(mut track) = running.thread.join() else { return };
        track.read();
        track.attempt(|t| t.write_up_to(mixer::frame_at(video_end)));
        if track.has_failed || track.sources.iter().any(|s| s.pieces == 0) {
            self.issues |= RecordingIssues::AUDIO_FAILED;
        }
        let pieces: Vec<u32> = track.sources.iter().map(|s| s.pieces).collect();
        let (dropped, taken) = (track.mixer.dropped(), track.mixer.taken());
        trace::mark(&format!("sound: {pieces:?} pieces, {dropped} frames dropped, {taken} written"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(device: Device, opened: Receiver<Result<(), c_int>>) -> Source {
        Source { device, opened: Some(opened), heard: Heard::default(), is_wanted: Arc::default(), pieces: 0 }
    }

    /// Neither the start of the video nor its end waits for a server that hangs.
    #[test]
    fn a_source_that_does_not_come_in_time_leaves_silence() {
        let (_tell, opened) = mpsc::channel();
        let mut sound =
            AudioCapture { sources: vec![source(Device::Speakers, opened)], issues: RecordingIssues::NONE, clicks: None, running: None };
        let begin = Instant::now();
        sound.settle(Duration::from_millis(50));
        assert!(sound.has_sound());
        let written = Arc::new(Mutex::new(0));
        let its = written.clone();
        let write = move |samples: &[i16], _| {
            assert!(samples.iter().all(|&s| s == 0));
            *its.lock().unwrap() += samples.len() / CHANNELS;
            Ok(())
        };
        sound.start(Arc::new(RecordingClock::new(now())), Box::new(write));
        thread::sleep(Duration::from_millis(300));
        sound.finish(SECOND);
        assert!(begin.elapsed() < Duration::from_secs(2));
        assert_eq!((*written.lock().unwrap() as i64, sound.issues()), (RATE, RecordingIssues::AUDIO_FAILED));
    }

    #[test]
    fn a_source_that_is_not_there_is_named() {
        for (device, error, issue) in [
            (Device::Microphone, NOT_THERE, RecordingIssues::NO_MICROPHONE),
            (Device::Microphone, NOT_ALLOWED, RecordingIssues::MICROPHONE_BLOCKED),
            (Device::Speakers, NO_SERVER, RecordingIssues::NO_SPEAKERS),
        ] {
            let (tell, opened) = mpsc::channel();
            tell.send(Err(error)).unwrap();
            let mut sound =
                AudioCapture { sources: vec![source(device, opened)], issues: RecordingIssues::NONE, clicks: None, running: None };
            sound.settle(Duration::from_secs(5));
            assert!(!sound.has_sound());
            assert_eq!(sound.issues(), issue);
        }
    }

    #[test]
    fn a_click_is_heard_once() {
        let count = Arc::new(AtomicU32::new(3));
        let mut sound = AudioCapture { sources: vec![], issues: RecordingIssues::NONE, clicks: Some(count.clone()), running: None };
        let loud = Arc::new(Mutex::new(Vec::new()));
        let its = loud.clone();
        let write = move |samples: &[i16], _| {
            its.lock().unwrap().extend(samples.iter().map(|s| s.unsigned_abs() > 500));
            Ok(())
        };
        sound.start(Arc::new(RecordingClock::new(now())), Box::new(write));
        thread::sleep(Duration::from_millis(100));
        count.fetch_add(1, Ordering::AcqRel);
        thread::sleep(Duration::from_millis(100));
        sound.finish(SECOND / 2);
        let loud = loud.lock().unwrap();
        let first = loud.iter().position(|&l| l).expect("no click");
        let last = loud.iter().rposition(|&l| l).unwrap();
        assert!((last - first) / CHANNELS < RATE as usize / 20, "{first} to {last}");
        assert_eq!(sound.issues(), RecordingIssues::NONE);
    }
}
