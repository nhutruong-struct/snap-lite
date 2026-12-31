//! Writes a video: H.264 and AAC in an MP4 file, which plays everywhere, where the desktop has an encoder for that. Those that may not
//! bring one along still have VP8 and Opus, in a WebM file. What was written before plays even when the rest is lost.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::mixer::{CHANNELS, RATE};
use snaplite_core::recording::mp4::{self, Format, Mp4Writer};
use snaplite_core::recording::plan::{VideoPlan, bitrate};

use super::gst::{self, Element, Pipeline, Sample};
use crate::recording_control::OTHER_VIDEO;
use crate::trace;

/// Pixels in a second of Full HD with 60 frames.
const FAST: i64 = 1920 * 1080 * 60;

/// How to encode a picture of this size so many times a second.
#[derive(Clone, Copy)]
struct Load {
    width: i32,
    height: i32,
    fps: i32,
}

impl Load {
    fn pixels(self) -> i64 {
        self.width as i64 * self.height as i64 * self.fps as i64
    }

    fn bitrate(self) -> u32 {
        bitrate(self.width, self.height, self.fps)
    }

    /// Few, because every one of them holds pictures of its own, but as many as it takes to keep up.
    fn threads(self) -> usize {
        let processors = thread::available_parallelism().map_or(4, |n| n.get());
        let needed = (2 + 4 * self.pixels() / FAST) as usize;
        needed.min(processors).min(16)
    }
}

pub struct Encoder {
    name: &'static str,
    is_hardware: bool,
    is_h264: bool,
    /// The colours that it takes.
    format: &'static str,
    settings: fn(Load) -> String,
}

/// Seconds between pictures that need no other one, for jumping in a player. One of a page of text costs as much as seconds of it
/// scrolling, so a still screen took mostly those with one every two seconds (`PLAN.md`, "Size of videos, measured"). The file is
/// written in pieces of a second whatever the distance.
const KEY_SECONDS: i32 = 5;

/// The better ones first. The quality stays the same whatever moves, so text is sharp at once and a still screen needs little room.
/// A static and not a constant: an encoder is found in it again by its address, and each use of a constant may be another copy.
static ENCODERS: [Encoder; 6] = [
    Encoder {
        name: "nvh264enc",
        is_hardware: true,
        is_h264: true,
        format: "NV12",
        settings: |load| format!("rc-mode=constqp qp-const=22 bframes=0 gop-size={}", load.fps * KEY_SECONDS),
    },
    Encoder { name: "vah264enc", is_hardware: true, is_h264: true, format: "NV12", settings: by_va },
    Encoder { name: "vah264lpenc", is_hardware: true, is_h264: true, format: "NV12", settings: by_va },
    Encoder {
        name: "x264enc",
        is_hardware: false,
        is_h264: true,
        format: "I420",
        settings: |load| {
            let preset = match load.pixels() {
                p if p <= FAST => "veryfast",
                p if p <= 2 * FAST => "superfast",
                _ => "ultrafast",
            };
            let (rate, threads, distance) = (load.bitrate() / 1000 * 2, load.threads(), load.fps * KEY_SECONDS);
            format!(
                "pass=qual quantizer=21 bitrate={rate} speed-preset={preset} threads={threads} key-int-max={distance} bframes=0 rc-lookahead=0 sync-lookahead=0 mb-tree=false sliced-threads=true"
            )
        },
    },
    Encoder {
        name: "openh264enc",
        is_hardware: false,
        is_h264: true,
        format: "I420",
        settings: |load| {
            let (rate, threads, distance) = (load.bitrate(), load.threads(), load.fps * KEY_SECONDS);
            format!(
                "usage-type=screen complexity=low rate-control=quality qp-max=30 bitrate={rate} multi-thread={threads} gop-size={distance}"
            )
        },
    },
    Encoder {
        name: "vp8enc",
        is_hardware: false,
        is_h264: false,
        format: "I420",
        settings: |load| {
            let (rate, threads, distance) = (load.bitrate(), load.threads(), load.fps * 4);
            let quality = "end-usage=cq cq-level=12 min-quantizer=4 max-quantizer=44";
            format!("deadline=1 cpu-used=8 {quality} target-bitrate={rate} threads={threads} keyframe-max-dist={distance}")
        },
    },
];

fn by_va(load: Load) -> String {
    format!("rate-control=cqp qpi=21 qpp=23 b-frames=0 key-int-max={}", load.fps * KEY_SECONDS)
}

impl Encoder {
    fn describe(&self, load: Load) -> String {
        let more = if self.is_h264 { " ! h264parse" } else { "" };
        format!(
            "videoconvert n-threads={} ! video/x-raw,format={},colorimetry=bt709 ! queue max-size-buffers=2 max-size-bytes=0 max-size-time=0 ! {} {}{more}",
            load.threads().min(4),
            self.format,
            self.name,
            (self.settings)(load)
        )
    }

    /// Whether it can really encode that here: an element may be there without the hardware, or the hardware may refuse the size.
    fn works(&self, load: Load) -> bool {
        let Load { width, height, fps } = load;
        let test = format!(
            "videotestsrc num-buffers=3 ! video/x-raw,format=BGRx,width={width},height={height},framerate={fps}/1 ! {} ! fakesink sync=false",
            self.describe(load)
        );
        let started = Instant::now();
        let result = Pipeline::new(&test).and_then(|p| p.play().and_then(|()| p.finish(Duration::from_secs(5))));
        trace::mark(&format!("{} {width} x {height}: {result:?} after {} ms", self.name, started.elapsed().as_millis()));
        result.is_ok()
    }
}

/// The first encoder that works, or `None` where there is none at all. Finding it takes a moment, the first time ever even seconds,
/// so that is done while the user chooses an area.
pub fn encoder() -> Option<&'static Encoder> {
    static FOUND: OnceLock<Option<&'static Encoder>> = OnceLock::new();
    const SMALL: Load = Load { width: 640, height: 360, fps: 30 };
    *FOUND.get_or_init(|| {
        let can_write = |e: &&Encoder| gst::has(e.name) && gst::has(if e.is_h264 { "h264parse" } else { "webmmux" });
        ENCODERS.iter().filter(can_write).find(|e| e.works(SMALL))
    })
}

/// The first of these that is there, with its settings.
fn sound_encoder(is_h264: bool) -> Option<&'static str> {
    const OPUS: &str = "opusenc bitrate=160000";
    let all: &[&str] = if is_h264 {
        &["fdkaacenc bitrate=192000", "avenc_aac bitrate=192000", "voaacenc bitrate=192000", "faac bitrate=192000", OPUS]
    } else {
        &[OPUS, "vorbisenc"]
    };
    all.iter().copied().find(|e| gst::has(e.split(' ').next().unwrap_or(e)))
}

/// Puts what comes out of the encoders into an MP4 file, on a thread for each of them.
struct Storage {
    file: Arc<Mutex<Mp4Writer<File>>>,
    failure: Arc<OnceLock<String>>,
    threads: Vec<JoinHandle<()>>,
}

impl Storage {
    fn new(path: &Path, has_sound: bool) -> Result<Self, String> {
        let file = File::create(path).map_err(|e| e.to_string())?;
        Ok(Self { file: Arc::new(Mutex::new(Mp4Writer::new(file, has_sound))), failure: Arc::default(), threads: Vec::new() })
    }

    /// `format` is made of the first thing that comes.
    fn take_from(
        &mut self,
        sink: Element,
        track: usize,
        format: impl Fn(&Sample) -> Option<Format> + Send + 'static,
    ) -> Result<(), String> {
        let (file, failure) = (self.file.clone(), self.failure.clone());
        let work = move || {
            while let Some(sample) = sink.next() {
                let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
                if !file.is_described(track)
                    && let Some(format) = format(&sample)
                {
                    file.describe(track, format);
                }
                let (time, duration) = sample.time();
                if let Some(Err(e)) = sample.bytes(|bytes| file.add(track, time, duration, sample.stands_alone(), bytes)) {
                    let _ = failure.set(e.to_string());
                    break;
                }
            }
        };
        let thread = thread::Builder::new().name("Video file".into()).stack_size(256 * 1024).spawn(work);
        self.threads.push(thread.map_err(|e| e.to_string())?);
        Ok(())
    }

    /// Waits until the encoders have nothing more.
    fn finish(self) -> Result<(), String> {
        for thread in self.threads {
            let _ = thread.join();
        }
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let finished = file.finish();
        let cut = file.file.set_len(file.length());
        self.failure.get().cloned().map_or(Ok(()), Err).and(finished.and(cut).map_err(|e| e.to_string()))
    }
}

pub struct VideoWriter {
    pipeline: Pipeline,
    video: Element,
    sound: Option<Element>,
    /// `None` where the pipeline writes the file itself.
    storage: Option<Storage>,
    pub path: PathBuf,
}

impl VideoWriter {
    /// `path` gets another ending where the file is of another kind. The pictures are as large as the area of the plan, and reduced
    /// here where the video is smaller.
    pub fn new(path: &Path, plan: VideoPlan, fps: i32, has_sound: bool) -> Result<Self, String> {
        let load = Load { width: plan.width, height: plan.height, fps };
        let best = encoder().ok_or("there is no encoder")?;
        let all = ENCODERS.iter().skip_while(|e| !std::ptr::eq(*e, best));
        let chosen =
            all.filter(|e| gst::has(e.name)).find(|e| !e.is_hardware || e.works(load)).ok_or("there is no encoder for this size")?;
        let path = if chosen.is_h264 { path.to_owned() } else { path.with_extension(OTHER_VIDEO) };

        let (width, height) = (plan.source.width(), plan.source.height());
        let reduced = if plan.is_reduced() {
            format!("videoscale n-threads={} ! video/x-raw,width={},height={} ! ", load.threads().min(4), plan.width, plan.height)
        } else {
            String::new()
        };
        let sound = sound_encoder(chosen.is_h264).filter(|_| has_sound);
        let is_aac = sound.is_some_and(|s| !s.starts_with("opus"));
        // Whatever comes out waits as long as it takes to write it.
        let (before, pictures, pieces) = if chosen.is_h264 {
            const SINK: &str = "appsink sync=false async=false wait-on-eos=false";
            let sound = if is_aac { "audio/mpeg,mpegversion=4,stream-format=raw" } else { "audio/x-opus" };
            let pictures = format!("video/x-h264,stream-format=avc,alignment=au ! {SINK} name=pictures");
            (String::new(), pictures, format!("{sound} ! {SINK} name=pieces"))
        } else {
            let waiting = "queue max-size-buffers=0 max-size-bytes=0 max-size-time=0 ! file.";
            ("webmmux name=file ! filesink name=target buffer-mode=unbuffered ".into(), waiting.into(), waiting.into())
        };
        let mut all = format!(
            "{before}appsrc name=video format=time max-bytes=0 caps=video/x-raw,format=BGRx,width={width},height={height},framerate={fps}/1,colorimetry=sRGB \
             ! {reduced}{} ! {pictures} ",
            chosen.describe(load)
        );
        if let Some(encoder) = sound {
            all += &format!(
                "appsrc name=sound format=time max-bytes=0 caps=audio/x-raw,format=S16LE,rate={RATE},channels={CHANNELS},layout=interleaved \
                 ! audioconvert ! audioresample ! {encoder} ! {pieces} "
            );
        }
        trace::mark(&format!("encoder: {} and {sound:?}, video {} x {}", chosen.name, plan.width, plan.height));
        let pipeline = Pipeline::new(&all)?;
        let part = |name| pipeline.element(name).ok_or("a part of the pipeline is missing");
        let (video, sound) = (part(c"video")?, sound.is_some().then(|| part(c"sound")).transpose()?);
        let mut storage = None;
        if chosen.is_h264 {
            let storage = storage.insert(Storage::new(&path, sound.is_some())?);
            // From here on something comes; before, it would look as if nothing more did.
            pipeline.play()?;
            let (width, height) = (plan.width as u16, plan.height as u16);
            storage.take_from(part(c"pictures")?, mp4::VIDEO, move |s| Some(Format::H264 { width, height, setup: s.setup()? }))?;
            if sound.is_some() {
                let format = move |s: &Sample| if is_aac { Some(Format::Aac { setup: s.setup()? }) } else { Some(Format::Opus) };
                storage.take_from(part(c"pieces")?, mp4::SOUND, format)?;
            }
        } else {
            part(c"target")?.set(c"location", &path.to_string_lossy());
            pipeline.play()?;
        }
        Ok(Self { pipeline, video, sound, storage, path })
    }

    pub fn has_sound(&self) -> bool {
        self.sound.is_some()
    }

    /// What went wrong, if anything did.
    pub fn error(&self) -> Option<String> {
        self.storage.as_ref().and_then(|s| s.failure.get().cloned()).or_else(|| self.pipeline.error())
    }

    /// `pixels` are one picture. The times are in 100 ns units.
    ///
    /// # Safety
    /// They must stay as they are until `owner` is dropped.
    pub unsafe fn write(&self, pixels: &[u32], owner: Box<dyn Send>, time: i64, duration: i64) -> Result<(), String> {
        // SAFETY: promised by the caller.
        let taken = unsafe { self.video.push(pixels.as_ptr().cast(), size_of_val(pixels), owner, time, duration) };
        match self.error() {
            Some(why) => Err(why),
            None if !taken => Err("the encoder takes nothing more".into()),
            None => Ok(()),
        }
    }

    /// Takes the sound, from any thread: interleaved samples, and when the first of them is heard.
    pub fn sound_sink(&self) -> impl FnMut(&[i16], i64) -> Result<(), String> + Send + 'static {
        let sound = self.sound.as_ref().and_then(|_| self.pipeline.element(c"sound"));
        move |samples, time| {
            let Some(sound) = &sound else { return Ok(()) };
            let samples = samples.to_vec();
            let (data, length) = (samples.as_ptr().cast(), size_of_val(&samples[..]));
            let duration = (samples.len() / CHANNELS) as i64 * SECOND / RATE;
            // SAFETY: the samples stay where they are when the owner is moved.
            let taken = unsafe { sound.push(data, length, Box::new(samples), time, duration) };
            if taken { Ok(()) } else { Err("the encoder takes no more sound".into()) }
        }
    }

    /// Writes what is left and closes the file.
    pub fn finish(self) -> Result<(), String> {
        self.video.end();
        if let Some(sound) = &self.sound {
            sound.end();
        }
        let encoded = self.pipeline.finish(Duration::from_secs(60));
        let Some(storage) = self.storage else { return encoded };
        if encoded.is_err() {
            // Or the threads would wait for more.
            drop(self.pipeline);
            return storage.finish().and(encoded);
        }
        storage.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_pictures_need_few_threads_and_large_ones_no_more_than_there_are() {
        let load = |width, height, fps| Load { width, height, fps };
        assert_eq!(load(640, 360, 30).threads(), 2.min(thread::available_parallelism().unwrap().get()));
        assert!(load(4096, 2304, 60).threads() <= 16);
        assert!(ENCODERS.iter().all(|e| !e.describe(load(1920, 1080, 60)).contains("  ")));
    }
}
