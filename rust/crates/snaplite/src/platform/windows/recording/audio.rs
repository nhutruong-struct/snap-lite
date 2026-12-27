//! Records the sound the computer plays (WASAPI loopback) and the microphone, each when asked, in 48 kHz stereo that Windows converts
//! to, and gives it to the writer on the video's clock. The sound of mouse clicks can be mixed in. A source that cannot be used is
//! reported in the issues and the recording goes on without it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use snaplite_core::recording::clock::{RecordingClock, SECOND};
use snaplite_core::recording::mixer::{self, AudioMixer, CHANNELS, RATE};
use snaplite_core::recording::plan::RecordingIssues;
use windows::Win32::Foundation::{E_ACCESSDENIED, ERROR_NOT_FOUND};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::core::{Error, GUID, Result};

use super::super::{crash, now};
use super::clicks::MouseClicks;
use crate::trace;

/// Sound is taken this long after it was recorded, so that what is still on its way is not cut off.
const MARGIN: i64 = SECOND / 5;
const FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

/// Takes interleaved 16-bit stereo samples and the time at which they start.
pub type WriteSamples = Box<dyn FnMut(&[i16], i64) -> Result<()> + Send>;

/// An open stream of the default device.
struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    /// The name of the device.
    device: String,
    is_started: bool,
}

// SAFETY: every thread that has it lives in the same apartment, that of many threads, and only one has it at a time.
unsafe impl Send for Stream {}

struct Source {
    flow: EDataFlow,
    /// `None` until it comes, and while the device is gone.
    stream: Option<Stream>,
    coming: Option<Receiver<Result<Stream>>>,
    was_there: bool,
    packets: u32,
    next_try: i64,
    next_check: i64,
}

// SAFETY: as for the stream; a flow is a number.
unsafe impl Send for Source {}

/// The default device of a flow and its name, which changes when the user picks other speakers or plugs in headphones.
fn default_device(flow: EDataFlow) -> Result<(IMMDevice, String)> {
    // SAFETY: the text is freed after it was copied.
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = all.GetDefaultAudioEndpoint(flow, eConsole)?;
        let name = device.GetId().map_or(String::new(), |id| {
            let copy = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0.cast()));
            copy
        });
        Ok((device, name))
    }
}

fn open(flow: EDataFlow) -> Result<Stream> {
    let (device, name) = default_device(flow)?;
    // Windows converts from whatever the device uses.
    let frame = CHANNELS as u16 * 4;
    let format = WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: 0xFFFE, // that it is one of these
            nChannels: CHANNELS as u16,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * frame as u32,
            nBlockAlign: frame,
            wBitsPerSample: 32,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
        dwChannelMask: 3, // front left and front right
        SubFormat: FLOAT,
    };
    let loopback = if flow == eRender { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 };
    let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | loopback;
    // SAFETY: the format lives until the call returns.
    unsafe {
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, SECOND / 5, 0, (&raw const format).cast(), None)?;
        let capture = client.GetService()?;
        Ok(Stream { client, capture, device: name, is_started: false })
    }
}

impl Source {
    /// The sound of the computer is started at once, so that it is there with the first frame. The microphone is not in use before the
    /// recording is.
    fn new(flow: EDataFlow) -> Self {
        let mut new = Self { flow, stream: None, coming: None, was_there: false, packets: 0, next_try: 0, next_check: 0 };
        new.bring(flow == eRender);
        new
    }

    /// Opens the device if it is not, and starts it if asked to, on a thread of its own: with the audio service of Windows not running
    /// yet, that has taken 13 s, which neither the picture nor the other sound may wait for.
    fn bring(&mut self, start: bool) {
        let (flow, stream) = (self.flow, self.stream.take());
        let (tell, coming) = mpsc::channel();
        let work = move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let opened = stream.map_or_else(|| open(flow), Ok).and_then(|mut stream| {
                if start && !stream.is_started {
                    unsafe { stream.client.Start()? };
                    stream.is_started = true;
                }
                Ok(stream)
            });
            let result = opened.as_ref().map_or_else(|e| e.code().0, |_| 0);
            trace::mark(&format!("audio {}: 0x{result:08X}", if flow == eRender { "of the computer" } else { "of the microphone" }));
            let _ = tell.send(opened);
        };
        self.coming = thread::Builder::new().name("Sound source".into()).stack_size(256 * 1024).spawn(work).ok().map(|_| coming);
    }

    fn close(&mut self) {
        if let Some(stream) = self.stream.take() {
            let _ = unsafe { stream.client.Stop() };
        }
    }

    /// Returns whether there is something to read from. If the device is gone, a new one is looked for once a second.
    fn is_running(&mut self) -> bool {
        match self.coming.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) => return false,
            Some(Ok(Ok(stream))) => (self.stream, self.coming) = (Some(stream), None),
            _ => self.coming = None,
        }
        if self.stream.is_some() && self.has_changed() {
            self.close();
        }
        if self.stream.as_ref().is_some_and(|s| s.is_started) {
            self.was_there = true;
            return true;
        }
        let now = now();
        if self.stream.is_some() || now >= self.next_try {
            self.next_try = now + SECOND;
            self.bring(true);
        }
        false
    }

    /// A stream opened on a device stays on it when the user picks another default one: Windows routes streams only for apps that
    /// activate the default device through ActivateAudioInterfaceAsync. So the default device is checked about once a second, and a
    /// change closes the stream to be opened again on the new one.
    fn has_changed(&mut self) -> bool {
        let now = now();
        if now < self.next_check {
            return false;
        }
        self.next_check = now + SECOND;
        if default_device(self.flow).map_or(true, |(_, device)| self.stream.as_ref().is_some_and(|s| s.device == device)) {
            return false;
        }
        trace::mark("default audio device changed");
        self.next_try = 0;
        true
    }
}

/// What the thread for the sound works with.
struct Track {
    sources: Vec<Source>,
    clicks: Option<MouseClicks>,
    click: Vec<f32>,
    mixer: AudioMixer,
    clock: Arc<RecordingClock>,
    write: WriteSamples,
    chunk: Vec<i16>,
    has_failed: bool,
}

impl Track {
    /// Whatever happens to the sound, the video goes on and is finished; the rest of the sound is silence.
    fn attempt(&mut self, step: impl FnOnce(&mut Self) -> Result<()>) {
        if let Err(e) = step(self) {
            crash::log(&format!("sound: {e}"));
            self.has_failed = true;
        }
    }

    fn run(&mut self, stop: &AtomicBool) -> Result<()> {
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(10));
            self.add_click();
            self.read()?;
            self.write_up_to(mixer::frame_at(self.clock.time_at(now() - MARGIN)))?;
        }
        Ok(())
    }

    /// Clicks are the last source of the mixer.
    fn add_click(&mut self) {
        if self.clicks.as_mut().and_then(MouseClicks::poll).is_some() && !self.clock.is_paused() {
            self.mixer.add(self.sources.len(), mixer::frame_at(self.clock.time_at(now())), &self.click);
        }
    }

    fn read(&mut self) -> Result<()> {
        for (i, source) in self.sources.iter_mut().enumerate() {
            if !source.is_running() {
                continue;
            }
            let Some(stream) = &source.stream else { continue };
            loop {
                let (mut data, mut frames, mut flags, mut moment) = (std::ptr::null_mut(), 0, 0, 0);
                // SAFETY: the samples are there until they are given back.
                unsafe {
                    match stream.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut moment)) {
                        Err(e) if e.code() == AUDCLNT_E_DEVICE_INVALIDATED => {
                            // Unplugged, or the default device changed: carry on with the new default one.
                            trace::mark("audio device lost");
                            source.close();
                            break;
                        }
                        result => result?,
                    }
                    if frames == 0 {
                        break;
                    }
                    let moment = moment as i64;
                    // What was recorded during a pause is not part of the video.
                    if !self.clock.was_paused_at(moment) {
                        let at = mixer::frame_at(self.clock.time_at(moment));
                        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                            add_silence(&mut self.mixer, i, at, frames as usize);
                        } else {
                            let samples = std::slice::from_raw_parts(data.cast::<f32>(), frames as usize * CHANNELS);
                            self.mixer.add(i, at, samples);
                        }
                    }
                    let _ = stream.capture.ReleaseBuffer(frames);
                }
                source.packets += 1;
            }
        }
        Ok(())
    }

    fn write_up_to(&mut self, end: i64) -> Result<()> {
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

fn add_silence(mixer: &mut AudioMixer, source: usize, at: i64, frames: usize) {
    const SILENCE: [f32; 512 * CHANNELS] = [0.0; 512 * CHANNELS];
    for done in (0..frames).step_by(512) {
        mixer.add(source, at + done as i64, &SILENCE[..(frames - done).min(512) * CHANNELS]);
    }
}

fn issue_of(flow: EDataFlow, error: &Error) -> RecordingIssues {
    let is_microphone = flow == eCapture;
    match error.code() {
        c if c == ERROR_NOT_FOUND.to_hresult() && is_microphone => RecordingIssues::NO_MICROPHONE,
        E_ACCESSDENIED if is_microphone => RecordingIssues::MICROPHONE_BLOCKED,
        c if c == ERROR_NOT_FOUND.to_hresult() || c == E_ACCESSDENIED => RecordingIssues::NO_SPEAKERS,
        _ => RecordingIssues::AUDIO_FAILED,
    }
}

struct Running {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Track>,
}

pub struct AudioCapture {
    sources: Vec<Source>,
    issues: RecordingIssues,
    /// Set before the start to have the clicks heard.
    pub clicks: Option<MouseClicks>,
    running: Option<Running>,
}

impl AudioCapture {
    /// Begins to open the sources that were asked for. For a thread with COM.
    pub fn new(system: bool, microphone: bool) -> Self {
        let flows = [(system, eRender), (microphone, eCapture)];
        let sources = flows.into_iter().filter(|f| f.0).map(|f| Source::new(f.1)).collect();
        Self { sources, issues: RecordingIssues::NONE, clicks: None, running: None }
    }

    /// Waits until it is known which sources there are, but not for long: one that takes its time comes later.
    pub fn settle(&mut self, patience: Duration) {
        let until = Instant::now() + patience;
        self.sources.retain_mut(|source| {
            let answer = source.coming.as_ref().map(|c| c.recv_timeout(until.saturating_duration_since(Instant::now())));
            match answer {
                Some(Err(RecvTimeoutError::Timeout)) => return true,
                Some(Ok(Ok(stream))) => (source.stream, source.coming) = (Some(stream), None),
                Some(Ok(Err(e))) => self.issues |= issue_of(source.flow, &e),
                _ if source.stream.is_none() => self.issues |= RecordingIssues::AUDIO_FAILED,
                _ => {}
            }
            source.stream.is_some()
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
        let (sources, mut clicks) = (std::mem::take(&mut self.sources), self.clicks.take());
        if let Some(clicks) = &mut clicks {
            clicks.poll(); // a button that is down already is not a click in the video
        }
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
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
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
        track.attempt(Track::read);
        track.attempt(|t| t.write_up_to(mixer::frame_at(video_end))); // silence at least, where reading failed
        track.sources.iter_mut().for_each(Source::close);
        if track.has_failed || track.sources.iter().any(|s| !s.was_there) {
            self.issues |= RecordingIssues::AUDIO_FAILED;
        }
        let packets: Vec<u32> = track.sources.iter().map(|s| s.packets).collect();
        let (dropped, taken) = (track.mixer.dropped(), track.mixer.taken());
        trace::mark(&format!("sound: {packets:?} packets, {dropped} frames dropped, {taken} written"));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// The audio service of Windows can take many seconds. Neither the start of the video nor its end waits for that.
    #[test]
    fn a_source_that_does_not_come_in_time_leaves_silence() {
        let (_tell, coming) = mpsc::channel();
        let never = Source { flow: eRender, stream: None, coming: Some(coming), was_there: false, packets: 0, next_try: 0, next_check: 0 };
        let mut sound = AudioCapture { sources: vec![never], issues: RecordingIssues::NONE, clicks: None, running: None };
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
        let (tell, coming) = mpsc::channel();
        tell.send(Err(ERROR_NOT_FOUND.to_hresult().into())).unwrap();
        let missing =
            Source { flow: eCapture, stream: None, coming: Some(coming), was_there: false, packets: 0, next_try: 0, next_check: 0 };
        let mut sound = AudioCapture { sources: vec![missing], issues: RecordingIssues::NONE, clicks: None, running: None };
        sound.settle(Duration::from_secs(5));
        assert!(!sound.has_sound());
        assert_eq!(sound.issues(), RecordingIssues::NO_MICROPHONE);
    }
}
