//! Puts together the sound the computer plays and the microphone, each when asked, and the sound of mouse clicks. ScreenCaptureKit
//! hears both, see source.rs. A source that cannot be used is reported in the issues and the recording goes on without it.

use std::collections::VecDeque;
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, kAudioFormatFlagIsFloat, kAudioFormatFlagIsNonInterleaved,
};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMAudioFormatDescriptionGetStreamBasicDescription, CMBlockBuffer, CMSampleBuffer};
use snaplite_core::recording::clock::{RecordingClock, SECOND};
use snaplite_core::recording::mixer::{self, AudioMixer, CHANNELS, RATE};
use snaplite_core::recording::plan::RecordingIssues;

use super::super::now;
use super::converter::Converter;
use crate::{error_log, trace};

/// Sound is taken this long after it was recorded, so that what is still on its way is not cut off, also on a busy computer.
const MARGIN: i64 = SECOND / 2;

/// Takes interleaved 16-bit stereo samples and the time at which they start.
pub type WriteSamples = Box<dyn FnMut(&[i16], i64) -> Result<(), String> + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Speakers,
    Microphone,
}

/// What a device has let hear and nobody has taken yet: when each piece starts, and its samples.
#[derive(Default)]
pub struct Heard {
    pieces: Mutex<VecDeque<(i64, Vec<f32>)>>,
    /// For a device with another number of samples a second, and which that is.
    converter: Mutex<Option<(f64, Converter)>>,
}

impl Heard {
    /// Takes what ScreenCaptureKit has heard.
    pub fn add(&self, sample: &CMSampleBuffer) {
        let Some((rate, mut samples)) = samples_of(sample) else { return };
        if rate != RATE as f64 {
            let mut converter = self.converter.lock().unwrap_or_else(PoisonError::into_inner);
            // Other headphones may have other rates.
            if converter.as_ref().is_none_or(|c| c.0 != rate) {
                *converter = Converter::from_rate(rate).ok().map(|c| (rate, c));
            }
            let Some((_, converter)) = &mut *converter else { return };
            let mut converted = Vec::with_capacity(samples.len() * RATE as usize / rate as usize + CHANNELS);
            let take = |bytes: &[u8]| converted.extend(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
            if converter.convert(&samples, false, take).is_err() {
                return;
            }
            samples = converted;
        }
        // SAFETY: only reads.
        let moment = (unsafe { sample.presentation_time_stamp().seconds() } * SECOND as f64) as i64;
        let mut pieces = self.pieces.lock().unwrap_or_else(PoisonError::into_inner);
        pieces.push_back((moment, samples));
        if pieces.len() > 300 {
            pieces.pop_front(); // nobody records yet
        }
    }

    fn take(&self) -> VecDeque<(i64, Vec<f32>)> {
        std::mem::take(&mut *self.pieces.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// How many samples there are a second, and all of them as interleaved stereo.
fn samples_of(sample: &CMSampleBuffer) -> Option<(f64, Vec<f32>)> {
    // One buffer for each channel, and no device has more than that many.
    const MOST: usize = 16;
    #[repr(C)]
    struct List {
        first: AudioBufferList,
        others: [AudioBuffer; MOST],
    }
    // SAFETY: only reads, and the samples are there for as long as the block that holds them.
    unsafe {
        let format = sample.format_description()?;
        let format: AudioStreamBasicDescription = *CMAudioFormatDescriptionGetStreamBasicDescription(&format).as_ref()?;
        let mut list: List = std::mem::zeroed();
        let (mut block, mut size): (*mut CMBlockBuffer, _) = (null_mut(), 0);
        // More room than needed is an error too.
        sample.audio_buffer_list_with_retained_block_buffer(&mut size, null_mut(), 0, None, None, 0, null_mut());
        if size > size_of::<List>() {
            return None;
        }
        let to = (&raw mut list).cast();
        let status = sample.audio_buffer_list_with_retained_block_buffer(null_mut(), to, size, None, None, 0, &mut block);
        let _block = NonNull::new(block).map(|b| CFRetained::from_raw(b));
        if status != 0 {
            return None;
        }
        let count = (list.first.mNumberBuffers as usize).min(MOST);
        let buffers = std::slice::from_raw_parts((&raw const list.first.mBuffers).cast::<AudioBuffer>(), count);
        Some((format.mSampleRate, interleaved(&format, buffers)?))
    }
}

/// `None` for a format that no device of macOS has.
///
/// # Safety
/// The buffers have to be what the format says.
unsafe fn interleaved(format: &AudioStreamBasicDescription, buffers: &[AudioBuffer]) -> Option<Vec<f32>> {
    let is_float = format.mFormatFlags & kAudioFormatFlagIsFloat != 0;
    let is_apart = format.mFormatFlags & kAudioFormatFlagIsNonInterleaved != 0;
    let width = match (is_float, format.mBitsPerChannel) {
        (true, 32) => 4,
        (false, 16) => 2,
        _ => return None,
    };
    let channels = if is_apart { buffers.len() } else { format.mChannelsPerFrame as usize };
    if channels == 0 || buffers.is_empty() || buffers.iter().any(|b| b.mData.is_null()) {
        return None;
    }
    let step = if is_apart { 1 } else { channels };
    let frames = buffers[0].mDataByteSize as usize / width / step;
    // One channel is heard on both sides; of more than two, the first two are.
    let side = |s: usize| {
        let channel = s.min(channels - 1);
        if is_apart { (buffers[channel].mData, 0) } else { (buffers[0].mData, channel) }
    };
    let mut samples = vec![0f32; frames * CHANNELS];
    for s in 0..CHANNELS {
        let (from, first) = side(s);
        for f in 0..frames {
            let at = f * step + first;
            // SAFETY: promised by the caller.
            samples[f * CHANNELS + s] = unsafe {
                if is_float {
                    from.cast::<f32>().add(at).read_unaligned()
                } else {
                    from.cast::<i16>().add(at).read_unaligned() as f32 / 32768.0
                }
            };
        }
    }
    Some(samples)
}

/// Whether there is a microphone that may be heard. The first time ever, macOS asks the user; `is_over` ends the wait for the answer.
fn microphone(is_over: impl Fn() -> bool) -> Result<(), RecordingIssues> {
    // SAFETY: the name is one of the system.
    let Some(sound) = (unsafe { AVMediaTypeAudio }) else { return Err(RecordingIssues::NO_MICROPHONE) };
    // SAFETY: asked for a kind that macOS knows.
    let (is_there, status) =
        unsafe { (AVCaptureDevice::defaultDeviceWithMediaType(sound).is_some(), AVCaptureDevice::authorizationStatusForMediaType(sound)) };
    if !is_there {
        return Err(RecordingIssues::NO_MICROPHONE);
    }
    let may = match status {
        AVAuthorizationStatus::Authorized => true,
        AVAuthorizationStatus::NotDetermined => {
            let (tell, answer) = mpsc::channel();
            let answered = RcBlock::new(move |may: Bool| _ = tell.send(may.as_bool()));
            // SAFETY: Info.plist says what the microphone is for, without which macOS would end the app.
            unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(sound, &answered) };
            loop {
                match answer.recv_timeout(Duration::from_millis(50)) {
                    Ok(may) => break may,
                    Err(RecvTimeoutError::Timeout) if !is_over() => {}
                    Err(_) => break false,
                }
            }
        }
        _ => false,
    };
    if may { Ok(()) } else { Err(RecordingIssues::MICROPHONE_BLOCKED) }
}

struct Source {
    device: Device,
    heard: Arc<Heard>,
    pieces: u32,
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
            error_log::log(&format!("sound: {e}"));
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
            for (moment, samples) in source.heard.take() {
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
    /// Finds out which of the sources that were asked for there are.
    pub fn new(system: bool, microphone_too: bool, is_over: impl Fn() -> bool) -> Self {
        let mut new = Self { sources: Vec::new(), issues: RecordingIssues::NONE, clicks: None, running: None };
        let mut add = |device| new.sources.push(Source { device, heard: Arc::default(), pieces: 0 });
        if system {
            add(Device::Speakers);
        }
        if microphone_too {
            match microphone(is_over) {
                Ok(()) => add(Device::Microphone),
                Err(issue) => new.issues |= issue,
            }
        }
        new
    }

    /// Where the sound of a device goes, if it is wanted.
    pub fn heard(&self, device: Device) -> Option<Arc<Heard>> {
        self.sources.iter().find(|s| s.device == device).map(|s| s.heard.clone())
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
    use objc2_core_audio_types::{kAudioFormatFlagIsSignedInteger, kAudioFormatLinearPCM};

    use super::*;

    fn read<T>(is_float: bool, is_apart: bool, channels: usize, buffers: &mut [Vec<T>]) -> Option<Vec<f32>> {
        let bytes = size_of::<T>() as u32;
        let apart = if is_apart { kAudioFormatFlagIsNonInterleaved } else { 0 };
        let format = AudioStreamBasicDescription {
            mSampleRate: 48000.0,
            mFormatID: kAudioFormatLinearPCM,
            mFormatFlags: apart | if is_float { kAudioFormatFlagIsFloat } else { kAudioFormatFlagIsSignedInteger },
            mBytesPerPacket: bytes,
            mFramesPerPacket: 1,
            mBytesPerFrame: bytes,
            mChannelsPerFrame: channels as u32,
            mBitsPerChannel: bytes * 8,
            mReserved: 0,
        };
        let list: Vec<_> = buffers
            .iter_mut()
            .map(|b| AudioBuffer { mNumberChannels: 1, mDataByteSize: size_of_val(&b[..]) as u32, mData: b.as_mut_ptr().cast() })
            .collect();
        // SAFETY: the buffers are what the format says.
        unsafe { interleaved(&format, &list) }
    }

    #[test]
    fn every_kind_of_samples_becomes_interleaved_stereo() {
        assert_eq!(read(true, true, 2, &mut [vec![0.1f32, 0.2], vec![0.3, 0.4]]), Some(vec![0.1, 0.3, 0.2, 0.4]));
        assert_eq!(read(true, false, 2, &mut [vec![0.1f32, 0.3, 0.2, 0.4]]), Some(vec![0.1, 0.3, 0.2, 0.4]));
        assert_eq!(read(true, true, 1, &mut [vec![0.5f32, -0.5]]), Some(vec![0.5, 0.5, -0.5, -0.5]));
        assert_eq!(read(false, false, 1, &mut [vec![16384i16, -32768]]), Some(vec![0.5, 0.5, -1.0, -1.0]));
        assert_eq!(read(true, false, 3, &mut [vec![0.1f32, 0.2, 0.9, 0.3, 0.4, 0.9]]), Some(vec![0.1, 0.2, 0.3, 0.4]));
        assert_eq!(read(false, false, 1, &mut [vec![1i32]]), None);
    }

    #[test]
    fn a_source_that_says_nothing_leaves_silence_and_is_reported() {
        let heard = Arc::<Heard>::default();
        let sources = vec![Source { device: Device::Speakers, heard, pieces: 0 }];
        let mut sound = AudioCapture { sources, issues: RecordingIssues::NONE, clicks: None, running: None };
        let written = Arc::new(Mutex::new(0));
        let its = written.clone();
        let write = move |samples: &[i16], _| {
            assert!(samples.iter().all(|&s| s == 0));
            *its.lock().unwrap() += samples.len() / CHANNELS;
            Ok(())
        };
        sound.start(Arc::new(RecordingClock::new(now())), Box::new(write));
        thread::sleep(Duration::from_millis(50));
        sound.finish(SECOND);
        assert_eq!((*written.lock().unwrap() as i64, sound.issues()), (RATE, RecordingIssues::AUDIO_FAILED));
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
