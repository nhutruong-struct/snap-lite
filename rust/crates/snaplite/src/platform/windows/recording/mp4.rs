//! Writes H.264 video and AAC sound into a fragmented MP4 with Media Foundation's sink writer. Video frames come from a fixed pool:
//! either Direct3D textures that go to a hardware encoder without leaving the GPU, or system memory.

use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use snaplite_core::recording::mixer::{CHANNELS, RATE};
use snaplite_core::recording::mp4_lengths;
use snaplite_core::recording::plan::{self, FrameClock};
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::{GUID, HSTRING, Interface, PWSTR, Result};

use super::super::crash;
use super::gpu::Gpu;

pub const POOL_SIZE: u32 = 6;
/// Out of 100. Text is within 1 dB of what 90 gives, while a moving picture takes a fifth of the space (4 against 21 Mbit/s at
/// 1080p30).
const QUALITY: u32 = 80;

/// Where frames are when they go to the encoder.
#[derive(Clone, Copy)]
pub enum Frames<'a> {
    OnGpu(&'a Gpu),
    InMemory,
}

/// What is written to by the threads for picture and sound.
pub struct Sink {
    inner: Mutex<Inner>,
    sound: Option<u32>,
}

struct Inner {
    /// Gone once the file is closed.
    writer: Option<IMFSinkWriter>,
    is_finished: bool,
    frames: i64,
    /// Frames that stay for more than one slot, where Media Foundation may not see to it.
    stays: Vec<(i64, i32)>,
}

// SAFETY: the threads for picture and sound live in the same apartment, that of many threads, and take turns.
unsafe impl Send for Inner {}

impl Sink {
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes interleaved 16-bit stereo samples that start at a time of the video. Those that come after the end are left out.
    pub fn write_sound(&self, samples: &[i16], time: i64) -> Result<()> {
        let Some(stream) = self.sound.filter(|_| !samples.is_empty()) else { return Ok(()) };
        let bytes = size_of_val(samples) as u32;
        // SAFETY: the memory is as large as what is copied into it.
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes)?;
            let mut data = null_mut();
            buffer.Lock(&mut data, None, None)?;
            data.cast::<i16>().copy_from_nonoverlapping(samples.as_ptr(), samples.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration((samples.len() / CHANNELS) as i64 * 10_000_000 / RATE)?;
            let inner = self.inner();
            match &inner.writer {
                Some(writer) if !inner.is_finished => writer.WriteSample(stream, &sample),
                _ => Ok(()),
            }
        }
    }
}

/// A frame from the pool.
pub struct Frame(IMFSample);

pub struct Mp4Writer {
    sink: Arc<Sink>,
    pool: IMFVideoSampleAllocatorEx,
    manager: Option<IMFDXGIDeviceManager>,
    video: u32,
    clock: FrameClock,
    path: PathBuf,
    width: i32,
    height: i32,
    is_complete: bool,
    /// What the encoder calls itself.
    pub encoder: String,
    pub is_hardware: bool,
}

fn set_pair(attributes: &IMFAttributes, key: &GUID, high: u32, low: u32) -> Result<()> {
    unsafe { attributes.SetUINT64(key, (high as u64) << 32 | low as u64) }
}

fn new_attributes() -> Result<IMFAttributes> {
    let mut made = None;
    unsafe { MFCreateAttributes(&mut made, 4)? };
    made.ok_or_else(|| windows::Win32::Foundation::E_POINTER.into())
}

fn video_type(format: &GUID, width: i32, height: i32, fps: i32) -> Result<IMFMediaType> {
    unsafe {
        let video = MFCreateMediaType()?;
        video.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        video.SetGUID(&MF_MT_SUBTYPE, format)?;
        video.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        set_pair(&video, &MF_MT_FRAME_SIZE, width as u32, height as u32)?;
        set_pair(&video, &MF_MT_FRAME_RATE, fps as u32, 1)?;
        set_pair(&video, &MF_MT_PIXEL_ASPECT_RATIO, 1, 1)?;
        Ok(video)
    }
}

/// Pictures as they go in: rows from the top.
fn picture_type(format: &GUID, width: i32, height: i32, fps: i32) -> Result<IMFMediaType> {
    let picture = video_type(format, width, height, fps)?;
    unsafe {
        picture.SetUINT32(&MF_MT_DEFAULT_STRIDE, width as u32 * 4)?;
        picture.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
    }
    Ok(picture)
}

fn sound_type(format: &GUID, bytes_per_second: u32) -> Result<IMFMediaType> {
    unsafe {
        let sound = MFCreateMediaType()?;
        sound.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        sound.SetGUID(&MF_MT_SUBTYPE, format)?;
        sound.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        sound.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE as u32)?;
        sound.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32)?;
        sound.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes_per_second)?;
        Ok(sound)
    }
}

impl Mp4Writer {
    /// `may_use_hardware` says whether a hardware encoder may be used.
    pub fn new(path: &Path, size: (i32, i32), fps: i32, has_sound: bool, frames: Frames, may_use_hardware: bool) -> Result<Self> {
        let (width, height) = size;
        // B8G8R8A8 on the GPU, the format of captured pictures; RGB32 there is B8G8R8X8, which they cannot be copied into.
        let format = if matches!(frames, Frames::OnGpu(_)) { MFVideoFormat_ARGB32 } else { MFVideoFormat_RGB32 };
        // SAFETY: everything handed over lives until the calls return.
        unsafe {
            let about = new_attributes()?;
            about.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, may_use_hardware as u32)?;
            about.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_FMPEG4)?;
            // Memory is bounded by the pool of frames instead: a writer that blocks would stall the capture.
            about.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            // No B-frames: they delay every picture by two frames, and fragmented MP4 has no edit list to undo that, so the
            // picture would come 67 ms after the sound.
            about.SetUINT32(&MF_LOW_LATENCY, 1)?;
            let mut manager = None;
            if let Frames::OnGpu(gpu) = frames {
                let mut token = 0;
                MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
                if let Some(manager) = &manager {
                    manager.ResetDevice(&gpu.device, token)?;
                    about.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, manager)?;
                }
            }
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &about)?;

            let coded = video_type(&MFVideoFormat_H264, width, height, fps)?;
            coded.SetUINT32(&MF_MT_AVG_BITRATE, plan::bitrate(width, height, fps))?;
            coded.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            // Players guess the colours of a file that does not name them, and not all guess the same.
            coded.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            coded.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
            coded.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
            coded.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            let video = writer.AddStream(&coded)?;

            let pictures = picture_type(&format, width, height, fps)?;
            // The same quality for every picture. With a bit rate to keep instead, text turned blurry whenever the screen changed and
            // took seconds to get sharp again; that is left for encoders that offer nothing else.
            let quality = new_attributes()?;
            quality.SetUINT32(&CODECAPI_AVEncCommonRateControlMode, eAVEncCommonRateControlMode_Quality.0 as u32)?;
            quality.SetUINT32(&CODECAPI_AVEncCommonQuality, QUALITY)?;
            writer.SetInputMediaType(video, &pictures, &quality).or_else(|_| writer.SetInputMediaType(video, &pictures, None))?;

            let mut sound = None;
            if has_sound {
                let coded = sound_type(&MFAudioFormat_AAC, 20000)?; // 160 kbit/s
                coded.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
                let stream = writer.AddStream(&coded)?;
                let block = CHANNELS as u32 * 2;
                let samples = sound_type(&MFAudioFormat_PCM, RATE as u32 * block)?;
                samples.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, block)?;
                writer.SetInputMediaType(stream, &samples, None)?;
                sound = Some(stream);
            }
            writer.BeginWriting()?;
            let (encoder, is_hardware) = encoder_of(&writer, video);
            let pool = new_pool(manager.as_ref(), &pictures)?;
            let inner = Inner { writer: Some(writer), is_finished: false, frames: 0, stays: Vec::new() };
            Ok(Self {
                sink: Arc::new(Sink { inner: Mutex::new(inner), sound }),
                pool,
                manager,
                video,
                clock: FrameClock::new(fps),
                path: path.into(),
                width,
                height,
                is_complete: false,
                encoder,
                is_hardware,
            })
        }
    }

    /// Whether frames are Direct3D textures rather than memory.
    pub fn is_on_gpu(&self) -> bool {
        self.manager.is_some()
    }

    /// For the thread that records the sound.
    pub fn sink(&self) -> Arc<Sink> {
        self.sink.clone()
    }

    /// A frame from the pool to fill, or `None` when every frame is still with the encoder.
    pub fn new_frame(&self) -> Result<Option<Frame>> {
        match unsafe { self.pool.AllocateSample() } {
            Ok(sample) => Ok(Some(Frame(sample))),
            Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The Direct3D texture of a frame on the GPU, and which slice of it is the frame: the pool may keep all its frames in one
    /// array of textures.
    pub fn texture_of(&self, frame: &Frame) -> Result<(ID3D11Texture2D, u32)> {
        // SAFETY: the interface asked for is the one of the variable.
        unsafe {
            let buffer = frame.0.GetBufferByIndex(0)?;
            // Buffers of the pool come back with no length, and the sink writer refuses an empty one.
            buffer.SetCurrentLength(buffer.GetMaxLength()?)?;
            let buffer: IMFDXGIBuffer = buffer.cast()?;
            let mut texture = null_mut();
            buffer.GetResource(&ID3D11Texture2D::IID, &mut texture)?;
            Ok((ID3D11Texture2D::from_raw(texture), buffer.GetSubresourceIndex().unwrap_or(0)))
        }
    }

    /// Fills a frame in memory. `fill` gets a function that takes one row after the other: its number from the top, and its pixels.
    pub fn fill(&self, frame: &Frame, fill: impl FnOnce(&mut dyn FnMut(usize, &[u32])) -> Result<()>) -> Result<()> {
        let (width, height) = (self.width as usize, self.height as usize);
        // SAFETY: the memory has as many rows as the pictures, and is only written to while it is locked.
        unsafe {
            let buffer = frame.0.GetBufferByIndex(0)?;
            let plane = buffer.cast::<IMF2DBuffer>();
            let (mut first, mut pitch) = (null_mut(), width as i32 * 4);
            match &plane {
                Ok(plane) => plane.Lock2D(&mut first, &mut pitch)?,
                Err(_) => buffer.Lock(&mut first, None, None)?,
            }
            let filled = fill(&mut |y, pixels| {
                assert!(y < height && pixels.len() == width);
                let row = first.offset(y as isize * pitch as isize).cast::<u32>();
                row.copy_from_nonoverlapping(pixels.as_ptr(), width);
            });
            match &plane {
                Ok(plane) => plane.Unlock2D()?,
                Err(_) => buffer.Unlock()?,
            }
            filled?;
            buffer.SetCurrentLength((width * 4 * height) as u32) // buffers of the pool come back empty
        }
    }

    /// Writes a frame into a slot, where it stays for `slots` of them. With frames in memory, Media Foundation repeats it as often;
    /// with textures only some encoders do, and for the others the lengths in the file are put right at the end.
    pub fn write(&self, frame: Frame, slot: i64, slots: i32) -> Result<()> {
        // SAFETY: the frame came from the pool of this writer.
        unsafe {
            frame.0.SetSampleTime(self.clock.time_of(slot))?;
            frame.0.SetSampleDuration(self.clock.duration_of(slot, slots))?;
            let inner = self.sink.inner();
            let Some(writer) = inner.writer.as_ref().filter(|_| !inner.is_finished) else { return Ok(()) };
            writer.WriteSample(self.video, &frame.0)?;
        }
        let mut inner = self.sink.inner();
        if slots > 1 && self.is_on_gpu() {
            let number = inner.frames;
            inner.stays.push((number, slots));
        }
        inner.frames += 1;
        Ok(())
    }

    /// Writes what is still in the encoders and completes the file, which is closed when this is dropped.
    pub fn finish(&mut self) -> Result<()> {
        let mut inner = self.sink.inner();
        if std::mem::replace(&mut inner.is_finished, true) {
            return Ok(());
        }
        let finished = inner.writer.as_ref().map_or(Ok(()), |w| unsafe { w.Finalize() });
        drop(inner);
        self.is_complete = finished.is_ok();
        finished
    }

    fn put_lengths_right(&self, frames: i64, stays: &[(i64, i32)]) -> io::Result<()> {
        let mut file = OpenOptions::new().read(true).write(true).open(&self.path)?;
        mp4_lengths::apply(&mut file, self.video + 1, self.clock.fps(), frames, stays)
    }
}

impl Drop for Mp4Writer {
    fn drop(&mut self) {
        let _ = unsafe { self.pool.UninitializeSampleAllocator() };
        let mut inner = self.sink.inner();
        inner.is_finished = true;
        inner.writer = None; // closes the file
        let (frames, stays) = (inner.frames, std::mem::take(&mut inner.stays));
        drop(inner);
        if self.is_complete
            && !stays.is_empty()
            && let Err(e) = self.put_lengths_right(frames, &stays)
        {
            crash::log(&format!("the lengths in {}: {e}", self.path.display())); // it plays without
        }
    }
}

fn new_pool(manager: Option<&IMFDXGIDeviceManager>, pictures: &IMFMediaType) -> Result<IMFVideoSampleAllocatorEx> {
    // SAFETY: the interface asked for is the one of the variable.
    unsafe {
        let mut pool = null_mut();
        MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut pool)?;
        let pool = IMFVideoSampleAllocatorEx::from_raw(pool);
        let about = new_attributes()?;
        if let Some(manager) = manager {
            pool.SetDirectXManager(manager)?;
            // Drawn into by the capture and read by the video processor that converts to NV12.
            about.SetUINT32(&MF_SA_D3D11_BINDFLAGS, (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32)?;
        }
        pool.InitializeSampleAllocatorEx(2, POOL_SIZE, &about, pictures)?;
        Ok(pool)
    }
}

/// The name of the encoder that the sink writer picked, and whether it is a hardware one.
fn encoder_of(writer: &IMFSinkWriter, video: u32) -> (String, bool) {
    let mut found = (String::new(), false);
    let Ok(writer) = writer.cast::<IMFSinkWriterEx>() else { return found };
    for i in 0.. {
        let (mut category, mut transform) = (GUID::zeroed(), None);
        if unsafe { writer.GetTransformForStream(video, i, Some(&mut category), &mut transform) }.is_err() {
            break;
        }
        if category == MFT_CATEGORY_VIDEO_ENCODER {
            let about = transform.and_then(|t| unsafe { t.GetAttributes() }.ok());
            let is_hardware = about.as_ref().and_then(|a| text_of(a, &MFT_ENUM_HARDWARE_URL_Attribute)).is_some();
            let name = about.as_ref().and_then(|a| text_of(a, &MFT_FRIENDLY_NAME_Attribute));
            found = (name.unwrap_or_else(|| if is_hardware { "hardware" } else { "software" }.into()), is_hardware);
        }
    }
    found
}

fn text_of(attributes: &IMFAttributes, key: &GUID) -> Option<String> {
    let (mut text, mut length) = (PWSTR::null(), 0);
    // SAFETY: the text is freed after it was copied.
    unsafe {
        attributes.GetAllocatedString(key, &mut text, &mut length).ok()?;
        let copy = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}
