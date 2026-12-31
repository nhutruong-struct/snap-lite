//! Writes a video: H.264 and AAC in an MP4 file, which plays everywhere. What was written before plays even when the rest is lost.

use std::ffi::c_void;
use std::fs::File;
use std::path::Path;
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMSampleBuffer, CMTime, CMTimeFlags, kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms, kCMSampleAttachmentKey_NotSync,
    kCMVideoCodecType_H264,
};
use objc2_core_video::{
    CVPixelBuffer, kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferTransferFunction_ITU_R_709_2,
    kCVImageBufferYCbCrMatrix_ITU_R_709_2,
};
use objc2_video_toolbox::{
    VTCompressionSession, VTEncodeInfoFlags, VTSessionSetProperty, kVTCompressionPropertyKey_AllowFrameReordering,
    kVTCompressionPropertyKey_AverageBitRate, kVTCompressionPropertyKey_ColorPrimaries, kVTCompressionPropertyKey_ExpectedFrameRate,
    kVTCompressionPropertyKey_MaxKeyFrameInterval, kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
    kVTCompressionPropertyKey_ProfileLevel, kVTCompressionPropertyKey_Quality, kVTCompressionPropertyKey_RealTime,
    kVTCompressionPropertyKey_TransferFunction, kVTCompressionPropertyKey_YCbCrMatrix, kVTProfileLevel_H264_High_AutoLevel,
    kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder,
};
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::mixer::{self, CHANNELS};
use snaplite_core::recording::mp4::{self, Format, Mp4Writer};
use snaplite_core::recording::plan::{VideoPlan, bitrate};
use snaplite_core::recording::session::{EncoderState, EncoderWatch};

use super::converter::{AAC_FRAMES, Converter};
use crate::{error_log, trace};

/// Pictures in the encoder at once. With fewer, a moment in which it is slow would already cost a frame; more of them would take away
/// those that ScreenCaptureKit needs for the next ones.
const MOST: usize = 4;
/// The same for the encoder that runs on the processor: it looks some 15 pictures ahead before it gives the first one back.
const MOST_ON_PROCESSOR: usize = 24;
/// How the encoder is set, as measured in `PLAN.md` ("Size of videos, measured"). Pictures are never put out of their order: the
/// encoder of the Mac made larger files that way. A limit of the bytes for each second made it give up the quality, and text was
/// blurred.
#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    /// The same quality whatever moves, so text is sharp at once and a still screen needs little room. The encoder knows only steps
    /// of it: from 0.717 to 0.73 all is the same, below that text loses 1 dB.
    pub quality: f32,
    /// A picture that needs no other one this often at least, for jumping in a player. One of a page of text in Full HD takes some
    /// 550 KB, as much as two seconds of scrolling.
    pub key_seconds: i32,
}

impl Tuning {
    pub const CHOSEN: Self = Self { quality: 0.72, key_seconds: 5 };
}
/// The usual kind of AAC with 48 kHz and two channels, as decoders want to be told.
const AAC_SETUP: [u8; 2] = [0x11, 0x90];
/// The encoder puts silence in front, 2112 frames. So many whole pieces of that are left out; what remains is 1 ms.
const SILENT_PIECES: i64 = 2;

/// Something for the file.
struct Piece {
    track: usize,
    time: i64,
    duration: i64,
    stands_alone: bool,
    data: Vec<u8>,
    /// With the first one of a track.
    format: Option<Format>,
}

/// The way into the file, for pictures and sound.
struct Port {
    file: Mutex<Option<Sender<Piece>>>,
    failure: OnceLock<String>,
}

impl Port {
    fn send(&self, piece: Piece) {
        if let Some(file) = &*self.file.lock().unwrap_or_else(PoisonError::into_inner) {
            let _ = file.send(piece);
        }
    }

    fn fail(&self, why: String) {
        let _ = self.failure.set(why);
    }
}

/// Where one encoder puts what it has done, on a thread of its own.
struct Output {
    port: Arc<Port>,
    state: Mutex<OutputState>,
    busy: AtomicUsize,
    came_out: AtomicUsize,
}

struct OutputState {
    /// The size of the picture, until that is told.
    size: Option<(u16, u16)>,
    /// Nobody wants anything from this encoder any more.
    is_over: bool,
    /// What the encoder of the Mac has done, until it has given back [`EncoderWatch::PROVEN`] pictures. Then all of it goes into the
    /// file and this becomes `None`; before, the encoder on the processor can still begin anew.
    on_trial: Option<Vec<Piece>>,
}

impl Output {
    fn state(&self) -> MutexGuard<'_, OutputState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn came_out(&self) -> usize {
        self.came_out.load(Ordering::Acquire)
    }

    fn take(&self, sample: &CMSampleBuffer, state: &mut OutputState) -> Option<()> {
        let format = match state.size {
            Some((width, height)) => Some(Format::H264 { width, height, setup: setup_of(sample)? }),
            None => None,
        };
        // SAFETY: only reads, and there is room for so many bytes.
        let (data, time, duration) = unsafe {
            let from = sample.data_buffer()?;
            let mut data = vec![0u8; from.data_length()];
            if from.copy_data_bytes(0, data.len(), NonNull::new(data.as_mut_ptr())?.cast()) != 0 {
                return None;
            }
            (data, sample.presentation_time_stamp().value, sample.duration().value)
        };
        state.size = None;
        let piece = Piece { track: mp4::VIDEO, time, duration, stands_alone: stands_alone(sample), data, format };
        match &mut state.on_trial {
            None => self.port.send(piece),
            Some(pieces) => {
                pieces.push(piece);
                if pieces.len() >= EncoderWatch::PROVEN {
                    self.trust(state);
                }
            }
        }
        Some(())
    }

    /// From now on what it does goes into the file, which can have the pictures of one encoder only.
    fn trust(&self, state: &mut OutputState) {
        state.on_trial.take().into_iter().flatten().for_each(|piece| self.port.send(piece));
    }
}

/// What stands in the `avcC` box.
fn setup_of(sample: &CMSampleBuffer) -> Option<Vec<u8>> {
    // SAFETY: only reads; the names are those of the system, and what is found is looked at before it is used.
    unsafe {
        let atoms = sample.format_description()?.extension(kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms)?;
        let atoms = atoms.downcast::<CFDictionary>().ok()?;
        let atoms: CFRetained<CFDictionary<CFString, CFType>> = CFRetained::cast_unchecked(atoms);
        let setup = atoms.get(&CFString::from_static_str("avcC"))?.downcast::<CFData>().ok()?;
        Some(setup.to_vec())
    }
}

/// Whether nothing before it is needed to show it.
fn stands_alone(sample: &CMSampleBuffer) -> bool {
    // SAFETY: only reads; it is a list of dictionaries, one for each picture.
    let about = unsafe { sample.sample_attachments_array(false) }.and_then(|all| {
        let all: CFRetained<objc2_core_foundation::CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::cast_unchecked(all) };
        all.get(0)
    });
    // SAFETY: the name is one of the system.
    let depends = about.and_then(|a| a.get(unsafe { kCMSampleAttachmentKey_NotSync })).and_then(|v| v.downcast::<CFBoolean>().ok());
    !depends.is_some_and(|d| d.as_bool())
}

unsafe extern "C-unwind" fn encoded(output: *mut c_void, _: *mut c_void, status: i32, _: VTEncodeInfoFlags, sample: *mut CMSampleBuffer) {
    // SAFETY: the encoder keeps this until it is closed.
    let output = unsafe { &*output.cast::<Output>() };
    let mut state = output.state();
    if !state.is_over {
        // SAFETY: it is null or lives as long as this call.
        match unsafe { sample.as_ref() } {
            _ if status != 0 => output.port.fail(format!("a picture was not encoded ({status})")),
            // Without a sample, macOS has left the picture out: the one before stays for longer.
            Some(sample) if output.take(sample, &mut state).is_none() => output.port.fail("an encoded picture cannot be read".into()),
            _ => {}
        }
        output.came_out.fetch_add(1, Ordering::AcqRel);
    }
    output.busy.fetch_sub(1, Ordering::AcqRel);
}

/// Sound on its way into the file.
struct Sound {
    encoder: Converter,
    port: Arc<Port>,
    /// Pieces that have come out, also those that are left out, and frames that went in.
    pieces: i64,
    frames: i64,
}

impl Sound {
    fn write(&mut self, samples: &[i16], is_last: bool) -> Result<(), String> {
        self.frames += (samples.len() / CHANNELS) as i64;
        let (port, pieces, frames) = (&self.port, &mut self.pieces, self.frames);
        self.encoder.convert(samples, is_last, |data| {
            let start = (*pieces - SILENT_PIECES) * AAC_FRAMES as i64;
            // At the end there is silence too.
            if start >= 0 && start < frames {
                port.send(Piece {
                    track: mp4::SOUND,
                    time: mixer::time_of(start),
                    duration: mixer::time_of(AAC_FRAMES as i64),
                    stands_alone: true,
                    data: data.to_vec(),
                    format: (start == 0).then(|| Format::Aac { setup: AAC_SETUP.to_vec() }),
                });
            }
            *pieces += 1;
        })
    }
}

/// The encoder of the Mac, or the one that runs on its processor.
struct Encoder {
    session: Session,
    output: Arc<Output>,
    is_on_processor: bool,
}

struct Session(CFRetained<VTCompressionSession>);

// SAFETY: a session can be used on every thread.
unsafe impl Send for Session {}

impl Encoder {
    fn open(plan: VideoPlan, fps: i32, tuning: Tuning, port: &Arc<Port>, is_on_processor: bool) -> Result<Self, String> {
        let on_trial = (!is_on_processor).then(Vec::new);
        let state = OutputState { size: Some((plan.width as u16, plan.height as u16)), is_over: false, on_trial };
        let output = Output { port: port.clone(), state: Mutex::new(state), busy: AtomicUsize::new(0), came_out: AtomicUsize::new(0) };
        let output = Arc::new(output);
        let session = Session(open_session(plan, fps, tuning, &output, is_on_processor)?);
        Ok(Self { session, output, is_on_processor })
    }

    fn is_full(&self) -> bool {
        self.output.busy.load(Ordering::Acquire) >= if self.is_on_processor { MOST_ON_PROCESSOR } else { MOST }
    }

    fn is_on_trial(&self) -> bool {
        self.output.state().on_trial.is_some()
    }

    fn encode(&self, picture: &CVPixelBuffer, time: i64, duration: i64) -> Result<(), String> {
        let units = |value| CMTime { value, timescale: SECOND as i32, flags: CMTimeFlags::Valid, epoch: 0 };
        self.output.busy.fetch_add(1, Ordering::AcqRel);
        // SAFETY: the encoder keeps the picture for as long as it needs it.
        let status = unsafe { self.session.0.encode_frame(picture, units(time), units(duration), None, null_mut(), null_mut()) };
        if status != 0 {
            self.output.busy.fetch_sub(1, Ordering::AcqRel);
            return Err(format!("the encoder takes nothing more ({status})"));
        }
        Ok(())
    }

    /// Closes it on a thread of its own, because an encoder that is stuck lets nobody go. What it has not given back within that time
    /// is lost, and then this returns `None`.
    fn close(self, gives_back: bool, patience: Duration) -> Option<i32> {
        const ALL: CMTime = CMTime { value: 0, timescale: 0, flags: CMTimeFlags::empty(), epoch: 0 };
        let (tell, answer) = mpsc::channel();
        let (session, output) = (self.session, self.output.clone());
        let close = move || {
            let session = session;
            // SAFETY: afterwards nothing comes out of the encoder any more, so the output may go.
            let status = unsafe {
                let status = if gives_back { session.0.complete_frames(ALL) } else { 0 };
                session.0.invalidate();
                status
            };
            drop(output);
            let _ = tell.send(status);
        };
        let closing = thread::Builder::new().name("Encoder closes".into()).stack_size(256 * 1024).spawn(close);
        let status = closing.ok().and_then(|_| answer.recv_timeout(patience).ok());
        self.output.state().is_over = true;
        status
    }
}

pub struct VideoWriter {
    plan: VideoPlan,
    fps: i32,
    tuning: Tuning,
    /// `None` only in between.
    encoder: Option<Encoder>,
    /// Since when pictures have been asked for.
    begun: Option<i64>,
    watch: EncoderWatch,
    /// What went into the encoder of the Mac while it is on trial, for the other one.
    held: Vec<(CFRetained<CVPixelBuffer>, i64, i64)>,
    port: Arc<Port>,
    sound: Option<Arc<Mutex<Sound>>>,
    file: JoinHandle<Result<(), String>>,
}

impl VideoWriter {
    pub fn new(path: &Path, plan: VideoPlan, fps: i32, has_sound: bool) -> Result<Self, String> {
        Self::tuned(path, plan, fps, has_sound, Tuning::CHOSEN)
    }

    pub fn tuned(path: &Path, plan: VideoPlan, fps: i32, has_sound: bool, tuning: Tuning) -> Result<Self, String> {
        let (sender, pieces) = mpsc::channel();
        let port = Arc::new(Port { file: Mutex::new(Some(sender)), failure: OnceLock::new() });
        let encoder = Encoder::open(plan, fps, tuning, &port, false)?;
        let sound = Converter::to_aac().map(|encoder| Sound { encoder, port: port.clone(), pieces: 0, frames: 0 });
        let sound = has_sound.then_some(sound).transpose().unwrap_or_else(|why| {
            error_log::log(&format!("recording: {why}"));
            None
        });
        let file = File::create(path).map_err(|e| e.to_string())?;
        let file = Mp4Writer::new(file, sound.is_some());
        let its_port = port.clone();
        let write = move || store(file, &pieces, &its_port);
        let file = thread::Builder::new().name("Video file".into()).stack_size(256 * 1024).spawn(write).map_err(|e| e.to_string())?;
        let sound = sound.map(|s| Arc::new(Mutex::new(s)));
        let encoder = Some(encoder);
        Ok(Self { plan, fps, tuning, encoder, begun: None, watch: EncoderWatch::default(), held: Vec::new(), port, sound, file })
    }

    pub fn has_sound(&self) -> bool {
        self.sound.is_some()
    }

    fn encoder(&self) -> Result<&Encoder, String> {
        self.encoder.as_ref().ok_or_else(|| "there is no encoder".into())
    }

    /// Whether it keeps so many pictures that those of ScreenCaptureKit would run out.
    pub fn wants_copies(&self) -> bool {
        self.encoder.as_ref().is_some_and(|e| e.is_on_processor || e.is_on_trial())
    }

    /// Whether it takes another picture now. Changes to the other encoder if that of the Mac does next to nothing.
    pub fn look(&mut self, now: i64) -> Result<EncoderState, String> {
        // A still screen gives it a picture a second: it has proven itself when it has done all it got by then.
        const LONG: i64 = SECOND;
        let begun = *self.begun.get_or_insert(now);
        let encoder = self.encoder()?;
        if !self.held.is_empty() && now - begun >= LONG && encoder.output.busy.load(Ordering::Acquire) == 0 {
            encoder.output.trust(&mut encoder.output.state());
        }
        let state = self.watch.look(now, encoder.is_full(), encoder.output.came_out());
        if state != EncoderState::Ready {
            self.error()?;
        }
        if state == EncoderState::Silent && self.change_encoder()? { Ok(EncoderState::Ready) } else { Ok(state) }
    }

    /// While another program records, macOS may give its encoder to that one, and SnapLite gets nothing or a picture a second. Then the
    /// processor has to do it. That is possible as long as nothing is in the file, which cannot have the pictures of two encoders.
    /// Returns whether it has changed.
    fn change_encoder(&mut self) -> Result<bool, String> {
        {
            let old = self.encoder()?;
            let mut state = old.output.state();
            if state.on_trial.is_none() {
                return Ok(false);
            }
            state.is_over = true;
        }
        trace::mark("the encoder of the Mac does next to nothing, so the processor encodes the video");
        let encoder = Encoder::open(self.plan, self.fps, self.tuning, &self.port, true)?;
        if let Some(old) = self.encoder.replace(encoder) {
            old.close(false, Duration::ZERO);
        }
        self.watch = EncoderWatch::default();
        let encoder = self.encoder()?;
        self.held.iter().try_for_each(|(picture, time, duration)| encoder.encode(picture, *time, *duration))?;
        self.held.clear();
        Ok(true)
    }

    /// What went wrong, if anything did.
    fn error(&self) -> Result<(), String> {
        self.port.failure.get().cloned().map_or(Ok(()), Err)
    }

    /// The times are in 100 ns units. Nobody may paint on the picture any more.
    pub fn write(&mut self, picture: &CFRetained<CVPixelBuffer>, time: i64, duration: i64) -> Result<(), String> {
        let encoder = self.encoder()?;
        encoder.encode(picture, time, duration)?;
        if encoder.is_on_trial() {
            self.held.push((picture.clone(), time, duration));
        } else {
            self.held = Vec::new();
        }
        self.error()
    }

    /// Takes the sound, from any thread: interleaved samples without a gap, the first of them heard with the first picture.
    pub fn sound_sink(&self) -> impl FnMut(&[i16], i64) -> Result<(), String> + Send + 'static {
        let sound = self.sound.clone();
        move |samples, _| match &sound {
            Some(sound) => sound.lock().unwrap_or_else(PoisonError::into_inner).write(samples, false),
            None => Ok(()),
        }
    }

    /// Writes what is left and closes the file. Returns whether everything has come out of the encoder.
    pub fn finish(mut self) -> Result<bool, String> {
        // Longer than it takes for the few pictures in there, even when others use the encoder too.
        const MAC: Duration = Duration::from_secs(2);
        const PROCESSOR: Duration = Duration::from_secs(10);
        // It was stopped so early that nobody has noticed yet.
        if !self.held.is_empty() {
            let until = Instant::now() + Duration::from_secs(1);
            while self.encoder()?.output.busy.load(Ordering::Acquire) > 0 && Instant::now() < until {
                thread::sleep(Duration::from_millis(5));
            }
            let output = &self.encoder()?.output;
            if output.busy.load(Ordering::Acquire) == 0 {
                output.trust(&mut output.state()); // a short one, of which it has done everything
            }
            self.change_encoder()?;
        }
        let status = self.encoder.take().and_then(|e| {
            let patience = if e.is_on_processor { PROCESSOR } else { MAC };
            e.close(true, patience)
        });
        let sound = self.sound.map_or(Ok(()), |sound| sound.lock().unwrap_or_else(PoisonError::into_inner).write(&[], true));
        self.port.file.lock().unwrap_or_else(PoisonError::into_inner).take();
        let stored = self.file.join().unwrap_or_else(|_| Err("the file was not written".into()));
        let failure = self.port.failure.get().cloned().map_or(Ok(()), Err);
        let encoded = match status {
            None | Some(0) => Ok(()),
            Some(status) => Err(format!("the last pictures were not encoded ({status})")),
        };
        stored.and(failure).and(encoded).and(sound).map(|()| status.is_some())
    }
}

/// On its own thread, so that a slow disk holds up neither the encoder nor the sound.
fn store(mut file: Mp4Writer<File>, pieces: &Receiver<Piece>, port: &Port) -> Result<(), String> {
    for piece in pieces {
        if let Some(format) = piece.format {
            file.describe(piece.track, format);
        }
        if let Err(e) = file.add(piece.track, piece.time, piece.duration, piece.stands_alone, &piece.data) {
            port.fail(e.to_string());
            break;
        }
    }
    let finished = file.finish();
    let cut = file.file.set_len(file.length());
    finished.and(cut).map_err(|e| e.to_string())
}

fn open_session(
    plan: VideoPlan,
    fps: i32,
    tuning: Tuning,
    output: &Arc<Output>,
    on_processor: bool,
) -> Result<CFRetained<VTCompressionSession>, String> {
    let mut session: *mut VTCompressionSession = null_mut();
    // SAFETY: the name is one of the system, with the kind of value that it wants.
    let no_hardware = CFDictionary::<CFString, CFType>::from_slices(
        &[unsafe { kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder }],
        &[CFBoolean::new(false).as_ref()],
    );
    // SAFETY: the output is kept until the encoder is closed, and there is room for the answer.
    let status = unsafe {
        VTCompressionSession::create(
            None,
            plan.width,
            plan.height,
            kCMVideoCodecType_H264,
            on_processor.then_some(no_hardware.as_opaque()),
            None,
            None,
            Some(encoded),
            Arc::as_ptr(output).cast_mut().cast(),
            NonNull::from(&mut session),
        )
    };
    // SAFETY: it is null or made for whoever asked.
    let session = NonNull::new(session).map(|s| unsafe { CFRetained::from_raw(s) });
    let session = session.filter(|_| status == 0).ok_or_else(|| format!("there is no encoder for this size ({status})"))?;
    let set = |name: &CFString, value: &CFType| {
        // SAFETY: every value below is of the kind that its name wants.
        let status = unsafe { VTSessionSetProperty(&session, name, Some(value)) };
        if status != 0 {
            trace::mark(&format!("the encoder does not know {name} ({status})"));
        }
        status == 0
    };
    let (yes, no) = (CFBoolean::new(true), CFBoolean::new(false));
    // SAFETY: the names are those of the system.
    unsafe {
        set(kVTCompressionPropertyKey_RealTime, yes);
        set(kVTCompressionPropertyKey_AllowFrameReordering, no);
        set(kVTCompressionPropertyKey_ProfileLevel, kVTProfileLevel_H264_High_AutoLevel);
        set(kVTCompressionPropertyKey_ExpectedFrameRate, &CFNumber::new_i32(fps));
        set(kVTCompressionPropertyKey_MaxKeyFrameInterval, &CFNumber::new_i32(fps * tuning.key_seconds));
        set(kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration, &CFNumber::new_i32(tuning.key_seconds));
        set(kVTCompressionPropertyKey_ColorPrimaries, kCVImageBufferColorPrimaries_ITU_R_709_2);
        set(kVTCompressionPropertyKey_TransferFunction, kCVImageBufferTransferFunction_ITU_R_709_2);
        set(kVTCompressionPropertyKey_YCbCrMatrix, kCVImageBufferYCbCrMatrix_ITU_R_709_2);
        if !set(kVTCompressionPropertyKey_Quality, &CFNumber::new_f32(tuning.quality)) {
            // Some Macs with Intel.
            set(kVTCompressionPropertyKey_AverageBitRate, &CFNumber::new_i32(bitrate(plan.width, plan.height, fps) as i32));
        }
        session.prepare_to_encode_frames();
    }
    Ok(session)
}

#[cfg(test)]
mod tests {
    use std::ptr::NonNull;

    use objc2_core_video::CVPixelBufferPool;
    use snaplite_core::geometry::Rect;

    use super::super::source;
    use super::*;

    /// What a box holds, found by the kinds of the boxes around it.
    fn find<'a>(mut data: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
        while data.len() >= 8 {
            let (mut size, mut head) = (u32::from_be_bytes(data[..4].try_into().ok()?) as usize, 8);
            if size == 1 {
                // A long size follows.
                (size, head) = (u64::from_be_bytes(data.get(8..16)?.try_into().ok()?) as usize, 16);
            }
            let (kind, inside) = (&data[4..8], data.get(head..size)?);
            if kind == path[0] {
                return if path.len() == 1 { Some(inside) } else { find(inside, &path[1..]) };
            }
            data = &data[size..];
        }
        None
    }

    fn number(data: &[u8], at: usize) -> u32 {
        u32::from_be_bytes(data[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn a_video_has_a_key_frame_every_five_seconds_its_frames_in_order_and_those_left_out_in_the_one_before() {
        let plan = VideoPlan { source: Rect::from_size(0, 0, 320, 192), width: 320, height: 192 };
        let path = std::env::temp_dir().join(format!("snaplite-writer-{}.mp4", std::process::id()));
        let mut writer = VideoWriter::new(&path, plan, 30, false).unwrap();
        let pool = source::pool_for(plan).unwrap();
        // Six seconds at 30 frames a second, of a box that moves. From frame 40 to 100 nothing changes: only the one of 70 is
        // written, as one is every second.
        let written: Vec<i64> = (0..180).filter(|&i| !(40..100).contains(&i) || i == 70).collect();
        for &i in &written {
            while writer.look(i * SECOND / 30).unwrap() != EncoderState::Ready {
                thread::sleep(Duration::from_millis(2));
            }
            let mut made = null_mut();
            // SAFETY: there is room for the answer, which is made for whoever asked.
            let picture = unsafe {
                CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut made));
                CFRetained::from_raw(NonNull::new(made).unwrap())
            };
            let x = i.min(40) as usize * 6;
            source::with_rows(&picture, false, |rows| {
                for y in 0..rows.height {
                    // SAFETY: only this thread has the picture.
                    let row = unsafe { rows.row(y) };
                    row.iter_mut().enumerate().for_each(|(at, p)| *p = if (x..x + 40).contains(&at) { 0xFFFF_2000 } else { 0xFF20_4080 });
                }
            })
            .unwrap();
            writer.write(&picture, i * SECOND / 30, SECOND / 30).unwrap();
        }
        assert!(writer.finish().unwrap());
        let file = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let table = |kind: &[u8; 4]| find(&file, &[b"moov", b"trak", b"mdia", b"minf", b"stbl", kind]);
        // In the order in which they are shown: without a table of other times for them.
        assert!(table(b"ctts").is_none());
        let sizes = table(b"stsz").unwrap();
        assert_eq!(number(sizes, 8) as usize, written.len());
        // How long each stays, in 90 000ths of a second: those left out make the one before them stay longer.
        let times = table(b"stts").unwrap();
        let mut lengths = Vec::new();
        for entry in 0..number(times, 4) as usize {
            lengths.extend(std::iter::repeat_n(number(times, 8 + entry * 8 + 4), number(times, 8 + entry * 8) as usize));
        }
        let expected: Vec<u32> = written.iter().zip(written.iter().skip(1).chain([&180])).map(|(a, b)| (b - a) as u32 * 3000).collect();
        assert_eq!(lengths, expected);
        // A picture that needs no other one at the start, and the next one five seconds later.
        let keys = table(b"stss").unwrap();
        let keys: Vec<i64> = (0..number(keys, 4) as usize).map(|k| written[number(keys, 8 + k * 4) as usize - 1]).collect();
        assert_eq!(keys.first(), Some(&0));
        assert!(keys.windows(2).all(|k| (5 * 30 - 1..=5 * 30 + 1).contains(&(k[1] - k[0]))), "{keys:?}");
        assert!(keys.len() == 2, "{keys:?}");
    }

    #[test]
    fn a_short_video_and_a_still_one_are_in_the_file_although_the_encoder_has_proven_little() {
        let plan = VideoPlan { source: Rect::from_size(0, 0, 320, 192), width: 320, height: 192 };
        let pool = source::pool_for(plan).unwrap();
        // Three frames in a tenth of a second; then three, one a second, of which the last look finds all done.
        for step in [SECOND / 30, SECOND] {
            let path = std::env::temp_dir().join(format!("snaplite-short-{}-{step}.mp4", std::process::id()));
            let mut writer = VideoWriter::new(&path, plan, 30, false).unwrap();
            for i in 0..3 {
                while writer.look(i * step).unwrap() != EncoderState::Ready {
                    thread::sleep(Duration::from_millis(2));
                }
                let mut made = null_mut();
                // SAFETY: there is room for the answer, which is made for whoever asked.
                let picture = unsafe {
                    CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut made));
                    CFRetained::from_raw(NonNull::new(made).unwrap())
                };
                writer.write(&picture, i * step, step).unwrap();
                let until = Instant::now() + Duration::from_secs(2);
                while step == SECOND && writer.encoder().unwrap().output.busy.load(Ordering::Acquire) > 0 && Instant::now() < until {
                    thread::sleep(Duration::from_millis(2));
                }
            }
            writer.look(3 * step).unwrap();
            assert_eq!(writer.wants_copies(), step != SECOND, "only the still one is trusted by now");
            assert!(writer.finish().unwrap());
            let file = std::fs::read(&path).unwrap();
            let _ = std::fs::remove_file(&path);
            let sizes = find(&file, &[b"moov", b"trak", b"mdia", b"minf", b"stbl", b"stsz"]).unwrap();
            assert_eq!(number(sizes, 8), 3);
        }
    }
}
