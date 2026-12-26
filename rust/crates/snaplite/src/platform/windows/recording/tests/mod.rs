//! Tests that need the encoders and the GPU of this computer. They read videos back with Media Foundation's source reader, as players
//! on Windows do.

mod pictures;
mod videos;
mod whole;

use std::fs;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::slice;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{GUID, HSTRING};

const FIRST_VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const FIRST_AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const ALL_STREAMS: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;

/// Media Foundation runs until the tests are over, as it does while the recorder is there.
fn start_media_foundation() {
    static ONCE: Once = Once::new();
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    ONCE.call_once(|| assert!(super::session::start_media_foundation().unwrap()));
}

/// A folder of its own for each test, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("snaplite-video-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(path: &Path, attributes: Option<&IMFAttributes>) -> IMFSourceReader {
    unsafe { MFCreateSourceReaderFromURL(&HSTRING::from(path), attributes) }.unwrap()
}

/// The next sample of a stream and when it starts, or `None` at the end.
fn next(reader: &IMFSourceReader, stream: u32) -> Option<(IMFSample, i64)> {
    loop {
        let (mut flags, mut time, mut sample) = (0, 0, None);
        unsafe { reader.ReadSample(stream, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample)) }.unwrap();
        if let Some(sample) = sample {
            return Some((sample, time));
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            return None;
        }
    }
}

fn bytes_of<R>(sample: &IMFSample, look: impl FnOnce(&[u8]) -> R) -> R {
    // SAFETY: the bytes are looked at while they are locked.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer().unwrap();
        let (mut data, mut length) = (null_mut(), 0);
        buffer.Lock(&mut data, None, Some(&mut length)).unwrap();
        let result = look(slice::from_raw_parts(data, length as usize));
        buffer.Unlock().unwrap();
        result
    }
}

#[derive(Debug, Default)]
struct Track {
    format: GUID,
    /// When each frame starts.
    starts: Vec<i64>,
    end: i64,
}

/// What a video file contains.
struct Info {
    size: (u32, u32),
    video: Track,
    sound: Option<Track>,
}

impl Info {
    /// Reads the file without decoding it.
    fn read(path: &Path) -> Self {
        let reader = open(path, None);
        let format = |stream| unsafe { reader.GetCurrentMediaType(stream).ok()?.GetGUID(&MF_MT_SUBTYPE).ok() };
        let track = |stream| Some(Track { format: format(stream)?, ..read_track(&reader, stream, 0) });
        let size = unsafe { reader.GetCurrentMediaType(FIRST_VIDEO).unwrap().GetUINT64(&MF_MT_FRAME_SIZE).unwrap() };
        Self { size: ((size >> 32) as u32, size as u32), video: track(FIRST_VIDEO).unwrap(), sound: track(FIRST_AUDIO) }
    }
}

/// From the start, or from where a player lands that seeks.
fn read_track(reader: &IMFSourceReader, stream: u32, from: i64) -> Track {
    let mut track = Track::default();
    unsafe {
        // Only this stream, so that the reader does not keep the samples of the other one waiting.
        reader.SetStreamSelection(ALL_STREAMS, false).unwrap();
        reader.SetStreamSelection(stream, true).unwrap();
        reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(from)).unwrap();
    }
    while let Some((sample, time)) = next(reader, stream) {
        track.starts.push(time);
        track.end = track.end.max(time + unsafe { sample.GetSampleDuration() }.unwrap_or(0));
    }
    track
}

/// Gives every frame, as rows of BGRX, to a function until it returns false. Returns how many there were.
fn decode(path: &Path, mut look: impl FnMut(usize, &[u8]) -> bool) -> usize {
    let mut attributes = None;
    let reader = unsafe {
        MFCreateAttributes(&mut attributes, 1).unwrap();
        attributes.as_ref().unwrap().SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).unwrap();
        let reader = open(path, attributes.as_ref());
        reader.SetCurrentMediaType(FIRST_VIDEO, None, &kind(&MFMediaType_Video, &MFVideoFormat_RGB32)).unwrap();
        reader
    };
    let mut count = 0;
    while let Some((sample, _)) = next(&reader, FIRST_VIDEO) {
        count += 1;
        if !bytes_of(&sample, |bytes| look(count - 1, bytes)) {
            break;
        }
    }
    count
}

fn kind(major: &GUID, sub: &GUID) -> IMFMediaType {
    unsafe {
        let kind = MFCreateMediaType().unwrap();
        kind.SetGUID(&MF_MT_MAJOR_TYPE, major).unwrap();
        kind.SetGUID(&MF_MT_SUBTYPE, sub).unwrap();
        kind
    }
}

/// One frame as rows of BGRX.
fn frame_of(path: &Path, number: usize) -> Vec<u8> {
    let mut found = None;
    decode(path, |n, bytes| {
        if n == number {
            found = Some(bytes.to_vec());
        }
        n < number
    });
    found.expect("there is no such frame")
}

/// When the decoded sound first gets loud.
fn sound_onset(path: &Path) -> Option<i64> {
    let reader = open(path, None);
    unsafe { reader.SetCurrentMediaType(FIRST_AUDIO, None, &kind(&MFMediaType_Audio, &MFAudioFormat_PCM)) }.unwrap();
    while let Some((sample, time)) = next(&reader, FIRST_AUDIO) {
        let loud = |f: &[u8; 4]| i16::from_le_bytes([f[0], f[1]]).unsigned_abs() > 3000;
        if let Some(at) = bytes_of(&sample, |bytes| bytes.as_chunks().0.iter().position(loud)) {
            return Some(time + at as i64 * 10_000_000 / 48000);
        }
    }
    None
}
