//! Videos that SnapLite made, read by FFmpeg: a program that has nothing to do with the system they were made on.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::plan::VideoPlan;

use crate::picture::is_near;
use crate::scene;

/// How far a channel may be off after a lossy video.
pub const LOSSY: u32 = 22;
/// A GIF has at most 256 colours.
pub const FEW_COLORS: u32 = 40;

pub fn problem() -> Option<String> {
    let runs = |program: &str| Command::new(program).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
    (!runs("ffmpeg") || !runs("ffprobe")).then(|| "ffmpeg and ffprobe have to be installed, to look into videos".into())
}

pub struct Video {
    /// The part of the scene that it shows, which is also the size of the frames here.
    pub part: Rect,
    pub frames: Vec<Bitmap>,
    /// The number of the scene's frame in each of them. Only if the part shows the counter.
    pub numbers: Vec<u32>,
    /// What ffprobe says, as `name=value`.
    about: String,
}

fn ask(file: &Path, streams: &str, wanted: &str) -> Result<String, String> {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", streams, "-show_entries", wanted, "-of", "default=nw=1"])
        .arg(file)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("ffprobe cannot read the video: {}", String::from_utf8_lossy(&output.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `part` is what was selected.
pub fn read(file: &Path, part: Rect) -> Result<Video, String> {
    let part = VideoPlan::new(part, Rect::new(0, 0, i32::MAX, i32::MAX)).source;
    read_part(file, part, part)
}

/// Only a part of what a video shows. Both are places in the scene.
pub fn read_part(file: &Path, shown: Rect, part: Rect) -> Result<Video, String> {
    let about = ask(file, "v:0", "stream=codec_name,width,height,avg_frame_rate")?;
    // Back to the size it had on the screen.
    let (left, top) = (part.l - shown.l, part.t - shown.t);
    let crop = format!("crop={}:{}:{left}:{top}", part.width(), part.height());
    let filter = format!("scale={}:{}:flags=area,format=bgra,{crop}", shown.width(), shown.height());
    let mut decoder = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-vf", &filter, "-fps_mode", "passthrough", "-f", "rawvideo", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut output = decoder.stdout.take().ok_or("ffmpeg says nothing")?;
    let mut bytes = vec![0u8; (part.width() * part.height() * 4) as usize];
    let mut frames = Vec::new();
    while output.read_exact(&mut bytes).is_ok() {
        let mut frame = Bitmap::new(part.width(), part.height());
        for (pixel, from) in frame.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *pixel = u32::from_le_bytes(*from) | 0xFF00_0000;
        }
        frames.push(frame);
    }
    let _ = decoder.wait();
    let number = |frame: &Bitmap| scene::read_counter(|p| frame.at(Point::new(p.x - part.l, p.y - part.t)) >> 8 & 0xFF > 128);
    let numbers = if part.contains_rect(scene::COUNTER) { frames.iter().map(number).collect() } else { Vec::new() };
    Ok(Video { part, frames, numbers, about })
}

impl Video {
    pub fn says(&self, name: &str, value: &str) -> bool {
        self.about.lines().any(|l| l.trim().split_once('=') == Some((name, value)))
    }

    /// Whether every frame shows its part of the scene, apart from what lies in `except`.
    pub fn expect_scene(&self, except: &[Rect], near: u32) -> Result<(), String> {
        // The middles of the squares: a video keeps only every other pixel of a colour.
        let middles = (0..60).flat_map(|x| (0..42).map(move |y| Point::new(x * 20 + 10, y * 20 + 10)));
        let is_free = |p: &Point| {
            self.part.inflate(-6).contains(*p) && !scene::COUNTER.inflate(12).contains(*p) && !except.iter().any(|r| r.contains(*p))
        };
        let places: Vec<Point> = middles.filter(is_free).collect();
        for (i, frame) in self.frames.iter().enumerate() {
            for &p in &places {
                let (is, should) = (frame.at(Point::new(p.x - self.part.l, p.y - self.part.t)), scene::color_at(p));
                if !is_near(is, should, near) {
                    return Err(format!("frame {} shows {is:06X} at {},{} of the scene, not {should:06X}", i + 1, p.x, p.y));
                }
            }
        }
        Ok(())
    }

    pub fn expect_size(&self) -> Result<(), String> {
        let plan = VideoPlan::new(self.part, Rect::new(0, 0, i32::MAX, i32::MAX));
        let has = |w: i32, h: i32| self.says("width", &w.to_string()) && self.says("height", &h.to_string());
        // Enlarged or not: that depends on the encoder.
        if has(plan.width, plan.height) || has(self.part.width(), self.part.height()) {
            Ok(())
        } else {
            Err(format!("not {} x {} pixels: {}", plan.width, plan.height, self.about.replace('\n', " ")))
        }
    }

    /// Whether there are about as many frames as belong to a time, and whether they move on.
    pub fn expect_motion(&self, fps: i32, seconds: f32) -> Result<(), String> {
        let (count, expected) = (self.frames.len(), fps as f32 * seconds);
        if (count as f32) < expected * 0.8 || (count as f32) > expected * 1.2 + fps as f32 {
            return Err(format!("{count} frames, not about {expected}"));
        }
        if let Some(back) = self.numbers.windows(2).position(|n| n[1] < n[0]) {
            return Err(format!("frame {} is older than the one before it", back + 2));
        }
        // Where the scene is not in step with the display, a video with 60 frames a second cannot have only different ones.
        let different = 1 + self.numbers.windows(2).filter(|n| n[1] != n[0]).count();
        if different * 10 < count * 8 {
            return Err(format!("only {different} of {count} frames differ from the one before"));
        }
        Ok(())
    }
}

/// How loud the sound is in dB, or `None` if the video has none.
pub fn loudness(file: &Path) -> Result<Option<f32>, String> {
    if !ask(file, "a", "stream=codec_name")?.contains("codec_name") {
        return Ok(None);
    }
    let output = Command::new("ffmpeg").args(["-i"]).arg(file).args(["-af", "volumedetect", "-f", "null", "-"]).output();
    let text = String::from_utf8_lossy(&output.map_err(|e| e.to_string())?.stderr).into_owned();
    let loudest = text.lines().find_map(|l| l.split_once("max_volume:")?.1.trim().strip_suffix(" dB")?.parse().ok());
    loudest.map(Some).ok_or_else(|| "ffmpeg does not say how loud the sound is".into())
}

/// Any picture that FFmpeg knows, as a PNG file.
pub fn to_png(file: &Path, png: &Path) -> Result<(), String> {
    let status = Command::new("ffmpeg").args(["-v", "error", "-y", "-i"]).arg(file).args(["-frames:v", "1"]).arg(png).status();
    if status.is_ok_and(|s| s.success()) { Ok(()) } else { Err(format!("ffmpeg cannot read {}", file.display())) }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// Makes a video of the scene as SnapLite would, and looks into it.
    #[test]
    #[ignore = "needs ffmpeg, which CI does not have"]
    fn a_video_of_the_scene_is_recognized_and_a_wrong_one_is_not() {
        const PART: Rect = Rect::from_size(41, 41, 802, 562);
        let folder = std::env::temp_dir().join(format!("snaplite-e2e-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("scene.mp4");
        let size = format!("{}x{}", PART.width(), PART.height());
        let mut encoder = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-r", "30", "-s", &size, "-i", "-"])
            .args(["-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p", "-colorspace", "bt709", "-crf", "12"])
            .arg(&file)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = encoder.stdin.take().unwrap();
        let mut whole = Bitmap::new(1200, 840);
        for frame in 0..30 {
            scene::paint(&mut whole, frame * 2);
            for y in PART.t..PART.b {
                let line: Vec<u8> = (PART.l..PART.r).flat_map(|x| whole.at(Point::new(x, y)).to_le_bytes()).collect();
                input.write_all(&line).unwrap();
            }
        }
        drop(input);
        assert!(encoder.wait().unwrap().success());
        let video = read(&file, PART).unwrap();
        let moved = read(&file, PART.offset(20, 0)).unwrap();
        let sound = loudness(&file).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(video.numbers, (0..30).map(|n| n * 2).collect::<Vec<_>>());
        video.expect_size().unwrap();
        video.expect_motion(30, 1.0).unwrap();
        video.expect_scene(&[], LOSSY).unwrap();
        assert!(moved.expect_scene(&[], LOSSY).is_err());
        assert!(video.expect_motion(60, 1.0).is_err());
        assert_eq!(sound, None);
    }
}
