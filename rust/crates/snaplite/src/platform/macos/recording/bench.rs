//! Measurements of what the recorder makes of pictures, with made-up ones fed into the same painter and encoder as in a recording:
//! the size of the file, how sharp it is against the pictures, and the time and work for each frame. Nothing of the screen is read,
//! so no permission is needed. Run by hand, with FFmpeg installed:
//!
//! `cargo test --release -p snaplite bench -- --ignored --nocapture --test-threads 1`
//!
//! The files go into `SNAPLITE_BENCH` if that names a folder, else into the folder for temporary files.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::ptr::{NonNull, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};

use objc2_core_foundation::CFRetained;
use objc2_core_video::{CVPixelBuffer, CVPixelBufferPool};
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::plan::{FrameClock, VideoPlan};
use snaplite_core::recording::pointer_path::{PointerPath, Timing};
use snaplite_core::recording::session::EncoderState;
use snaplite_core::stamp::StampPlace;
use snaplite_core::text::{self, Font};
use snaplite_core::watermark::Watermark;

use super::super::now;
use super::pointer::{Looks, Pointer, Shape};
use super::source::{self, Extras, Painted, Painter, Picture};
use super::writer::{Tuning, VideoWriter};

const WIDTH: i32 = 1920;
const HEIGHT: i32 = 1080;

fn folder() -> PathBuf {
    std::env::var_os("SNAPLITE_BENCH").map_or_else(std::env::temp_dir, PathBuf::from)
}

/// The same numbers over and over.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

/// A page of text in several colours and sizes, `height` high, on white or on dark grey.
fn page(height: i32, dark: bool) -> Bitmap {
    text::install(Box::new(super::super::text::CoreText));
    let mut page = Bitmap::new(WIDTH, height);
    let back = if dark { 0xFF1E_1E1E } else { 0xFFFF_FFFF };
    let all = page.bounds();
    page.surface().fill(all, back);
    let colours: [u32; 5] = if dark {
        [0xFFE0_E0E0, 0xFF6C_B4FF, 0xFFFF_9E64, 0xFF9E_E493, 0xFFFF_7A90]
    } else {
        [0xFF20_2020, 0xFF00_57C2, 0xFFB0_3A00, 0xFF1B_7A1B, 0xFFB0_0050]
    };
    let words = "Màn hình được quay lại với chữ sắc nét, the quick brown fox jumps over the lazy dog 0123456789 (){}[] => fn main()";
    let (mut y, mut line) = (20, 0usize);
    while y < height - 30 {
        let px = 15 + (line % 7) as i32;
        let font = Font::label(px);
        let start = line * 7 % words.len();
        let start = (start..words.len()).find(|&i| words.is_char_boundary(i)).unwrap_or(0);
        let text = format!("{} {}", &words[start..], words);
        text::draw(&mut page.surface(), &text, 24 + (line % 3) as i32 * 40, y, font, colours[line % colours.len()]);
        y += px + 9;
        line += 1;
    }
    page
}

/// Something like a photo: hills under a sky, with detail at every size, twice as wide as the video.
fn photo() -> Bitmap {
    let (w, h) = (WIDTH * 2, HEIGHT);
    let grid = |cells: i32, seed: u32| {
        let mut noise = Noise(seed);
        (0..(cells + 2) * (cells + 2)).map(|_| (noise.next() % 1000) as f32 / 1000.0).collect::<Vec<_>>()
    };
    let octaves: Vec<(i32, Vec<f32>)> = [8, 16, 32, 64, 128, 256].iter().enumerate().map(|(i, &c)| (c, grid(c, 7 + i as u32))).collect();
    let mut picture = Bitmap::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let mut value = 0.0;
            let mut weight = 0.5;
            for (cells, grid) in &octaves {
                let (fx, fy) = (x as f32 * *cells as f32 / w as f32, y as f32 * *cells as f32 / h as f32);
                let (ix, iy, tx, ty) = (fx as i32, fy as i32, fx.fract(), fy.fract());
                let at = |a: i32, b: i32| grid[(b * (cells + 2) + a) as usize];
                let top = at(ix, iy) + (at(ix + 1, iy) - at(ix, iy)) * tx;
                let bottom = at(ix, iy + 1) + (at(ix + 1, iy + 1) - at(ix, iy + 1)) * tx;
                value += weight * (top + (bottom - top) * ty);
                weight *= 0.55;
            }
            let ground = y as f32 / h as f32 > 0.35 + 0.25 * value;
            let (r, g, b) = if ground {
                (60.0 + 120.0 * value, 90.0 + 110.0 * value, 40.0 + 60.0 * value)
            } else {
                (120.0 + 80.0 * value, 160.0 + 60.0 * value, 230.0 - 30.0 * value)
            };
            let pixel = 0xFF00_0000 | (r as u32).min(255) << 16 | (g as u32).min(255) << 8 | (b as u32).min(255);
            picture.surface().row(x, y, 1)[0] = pixel;
        }
    }
    picture
}

/// Puts what the screen shows in a frame into its pixels.
type Show = Box<dyn Fn(usize, &mut [u32])>;

/// What the screen shows in each frame of a scene.
struct Scene {
    name: &'static str,
    frames: usize,
    show: Show,
    /// Frames from which on something else is seen.
    changes: Vec<usize>,
}

fn crop(from: &Bitmap, x: i32, y: i32, to: &mut [u32]) {
    for (row, line) in to.as_chunks_mut::<{ WIDTH as usize }>().0.iter_mut().enumerate() {
        line.copy_from_slice(from.row(x, y + row as i32, WIDTH));
    }
}

fn scenes(fps: usize) -> Vec<Scene> {
    let tall = page(HEIGHT + 16 * 2 * fps as i32 + 16, false);
    let dark = page(HEIGHT, true);
    let wide = photo();
    let text = Scene {
        name: "text: still, scrolling 16 px a frame, a dark page",
        frames: 4 * fps,
        show: Box::new(move |i, to| match i / fps {
            0 => crop(&tall, 0, 0, to),
            1 | 2 => crop(&tall, 0, 16 * (i - fps) as i32, to),
            _ => crop(&dark, 0, 0, to),
        }),
        changes: vec![fps, 3 * fps],
    };
    let film = Scene {
        name: "photo panning 4 px a frame, with grain",
        frames: 3 * fps,
        show: Box::new(move |i, to| {
            crop(&wide, 4 * i as i32, 0, to);
            let mut noise = Noise(i as u32 * 7919 + 1);
            for pixel in to.iter_mut() {
                let grain = (noise.next() % 13) as i32 - 6;
                let channel = |shift: u32| (((*pixel >> shift & 0xFF) as i32 + grain).clamp(0, 255) as u32) << shift;
                *pixel = 0xFF00_0000 | channel(16) | channel(8) | channel(0);
            }
        }),
        changes: Vec::new(),
    };
    let still_page = page(HEIGHT, false);
    let still =
        Scene { name: "a still screen", frames: 4 * fps, show: Box::new(move |_, to| crop(&still_page, 0, 0, to)), changes: Vec::new() };
    vec![text, film, still]
}

fn new_picture(pool: &CVPixelBufferPool) -> Picture {
    let mut made = null_mut();
    // SAFETY: there is room for the answer, which is made for whoever asked.
    unsafe {
        CVPixelBufferPool::create_pixel_buffer(None, pool, NonNull::from(&mut made));
        Picture(CFRetained::from_raw(NonNull::new(made).unwrap()))
    }
}

fn fill(picture: &CVPixelBuffer, pixels: &[u32]) {
    source::with_rows(picture, false, |rows| {
        for (y, from) in pixels.chunks_exact(rows.width).enumerate().take(rows.height) {
            // SAFETY: only this thread has the picture.
            unsafe { rows.row(y) }.copy_from_slice(from);
        }
    })
    .unwrap();
}

/// The brightness of a picture as the video has it: BT.709, 16 to 235.
fn brightness(pixels: &[u32]) -> Vec<f32> {
    let y = |p: u32| 0.2126 * (p >> 16 & 0xFF) as f32 + 0.7152 * (p >> 8 & 0xFF) as f32 + 0.0722 * (p & 0xFF) as f32;
    pixels.iter().map(|&p| 16.0 + y(p) * 219.0 / 255.0).collect()
}

fn psnr(original: &[f32], decoded: &[u8]) -> f64 {
    let error: f64 = original.iter().zip(decoded).map(|(&a, &b)| (a as f64 - b as f64).powi(2)).sum::<f64>() / original.len() as f64;
    if error == 0.0 { 99.0 } else { 10.0 * (255.0 * 255.0 / error).log10() }
}

/// Of the brightness, in squares of 8 × 8 pixels.
fn ssim(original: &[f32], decoded: &[u8]) -> f64 {
    const C1: f64 = 6.5025;
    const C2: f64 = 58.5225;
    let (w, h) = (WIDTH as usize, HEIGHT as usize);
    let (mut sum, mut count) = (0.0, 0);
    for by in (0..h - 7).step_by(8) {
        for bx in (0..w - 7).step_by(8) {
            let (mut ma, mut mb, mut va, mut vb, mut cov) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for y in by..by + 8 {
                for x in bx..bx + 8 {
                    let (a, b) = (original[y * w + x] as f64, decoded[y * w + x] as f64);
                    (ma, mb, va, vb, cov) = (ma + a, mb + b, va + a * a, vb + b * b, cov + a * b);
                }
            }
            let n = 64.0;
            let (ma, mb) = (ma / n, mb / n);
            let (va, vb, cov) = (va / n - ma * ma, vb / n - mb * mb, cov / n - ma * mb);
            sum += ((2.0 * ma * mb + C1) * (2.0 * cov + C2)) / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            count += 1;
        }
    }
    sum / count as f64
}

/// The brightness of every frame of a video, as FFmpeg decodes it.
fn decode(path: &PathBuf) -> Vec<Vec<u8>> {
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-fps_mode", "passthrough", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("FFmpeg is installed");
    let (size, luma) = ((WIDTH * HEIGHT * 3 / 2) as usize, (WIDTH * HEIGHT) as usize);
    let mut frames = Vec::new();
    let mut frame = vec![0; size];
    let out = ffmpeg.stdout.as_mut().unwrap();
    while out.read_exact(&mut frame).is_ok() {
        frames.push(frame[..luma].to_vec());
    }
    ffmpeg.wait().unwrap();
    frames
}

/// Seconds of processor time of this process.
fn processor_time() -> f64 {
    // SAFETY: the answer is written before it is read.
    let usage = unsafe {
        let mut usage = std::mem::zeroed::<libc::rusage>();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    seconds(usage.ru_utime) + seconds(usage.ru_stime)
}

/// Of this thread.
fn thread_time() -> f64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: this clock is always there.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
}

/// Seconds of processor time of the services that encode for the apps.
fn encoder_service_time() -> f64 {
    let out = Command::new("ps").args(["-A", "-o", "time=,comm="]).output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains("VTEncoderXPCService"))
        .filter_map(|l| l.split_whitespace().next())
        .map(|t| t.split(':').fold(0.0, |all, part| all * 60.0 + part.parse::<f64>().unwrap_or(0.0)))
        .sum()
}

struct Result {
    bytes: u64,
    frames: usize,
    psnr: Vec<f64>,
    ssim: Vec<f64>,
}

/// Records a scene in real time and compares every frame.
fn record(scene: &Scene, fps: usize, tuning: Tuning) -> Result {
    let plan = VideoPlan { source: Rect::from_size(0, 0, WIDTH, HEIGHT), width: WIDTH, height: HEIGHT };
    let path = folder().join(format!("snaplite-bench-{}.mp4", std::process::id()));
    let mut writer = VideoWriter::tuned(&path, plan, fps as i32, false, tuning).unwrap();
    let pool = source::pool_for(plan).unwrap();
    let mut pixels = vec![0u32; (WIDTH * HEIGHT) as usize];
    let start = Instant::now();
    for i in 0..scene.frames {
        let due = start + Duration::from_secs_f64(i as f64 / fps as f64);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        while writer.look(now()).unwrap() != EncoderState::Ready {
            std::thread::sleep(Duration::from_millis(2));
        }
        (scene.show)(i, &mut pixels);
        let picture = new_picture(&pool);
        fill(&picture.0, &pixels);
        let (time, duration) = (i as i64 * SECOND / fps as i64, SECOND / fps as i64);
        writer.write(&picture.0, time, duration).unwrap();
    }
    writer.finish().unwrap();
    let bytes = std::fs::metadata(&path).unwrap().len();
    let mut result = Result { bytes, frames: 0, psnr: Vec::new(), ssim: Vec::new() };
    let decoded = decode(&path);
    result.frames = decoded.len();
    for (i, frame) in decoded.iter().enumerate() {
        (scene.show)(i, &mut pixels);
        let original = brightness(&pixels);
        result.psnr.push(psnr(&original, frame));
        result.ssim.push(ssim(&original, frame));
    }
    let _ = std::fs::remove_file(&path);
    result
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

fn least(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::MAX, f64::min)
}

#[test]
#[ignore = "measures for minutes, and needs FFmpeg"]
fn bench_size_and_sharpness() {
    let fps = 30;
    let chosen = Tuning::CHOSEN;
    // Each as `name=quality,seconds between key frames` with `;` between them, if not the usual ones.
    let tunings: Vec<(String, Tuning)> = std::env::var("SNAPLITE_BENCH_TUNINGS").map_or_else(
        |_| {
            let mut all = vec![("chosen".to_string(), chosen)];
            for quality in [0.6, 0.65, 0.68, 0.75, 0.8] {
                all.push((format!("quality {quality}"), Tuning { quality, ..chosen }));
            }
            for key_seconds in [2, 10] {
                all.push((format!("key every {key_seconds} s"), Tuning { key_seconds, ..chosen }));
            }
            all
        },
        |list| {
            let tuning = |spec: &str| {
                let v: Vec<f32> = spec.split(',').map(|v| v.trim().parse().unwrap()).collect();
                Tuning { quality: v[0], key_seconds: v[1] as i32 }
            };
            list.split(';').filter_map(|t| t.split_once('=')).map(|(name, spec)| (name.to_string(), tuning(spec))).collect()
        },
    );
    for scene in scenes(fps) {
        println!("\n{} ({} frames at {fps} fps)", scene.name, scene.frames);
        for (name, tuning) in &tunings {
            let r = record(&scene, fps, *tuning);
            let rate = r.bytes as f64 * 8.0 / (scene.frames as f64 / fps as f64) / 1e6;
            let mut line = format!("  {name:<18} {:>8} KB {rate:>6.2} Mbit/s", r.bytes / 1024);
            if !r.psnr.is_empty() {
                line += &format!(
                    " | {} frames, PSNR mean {:.2} worst {:.2}, SSIM {:.4}",
                    r.frames,
                    mean(&r.psnr),
                    least(&r.psnr),
                    mean(&r.ssim)
                );
                for (c, &change) in scene.changes.iter().enumerate() {
                    let after = &r.psnr[change.min(r.psnr.len())..(change + 3).min(r.psnr.len())];
                    let before = &r.psnr[if c == 0 { 0 } else { scene.changes[c - 1] }..change.min(r.psnr.len())];
                    line += &format!(" | before {:.2}, 3 after {:.2}", mean(before), mean(after));
                }
            }
            println!("{line}");
        }
    }
}

/// A pointer of 24 × 36 points, as macOS has it, on a display with 2 pixels a point.
fn arrow() -> Shape {
    let (width, height) = (48, 72);
    let pixels = (0..width * height).map(|i| if (i % width) < (i / width) * 2 / 3 { 0xFF00_0000 } else { 0 }).collect();
    Shape { width, height, hotspot: Point::new(4, 4), pixels }
}

/// The work of the recorder for each frame of a Retina display, 3024 × 1964 at 60 frames a second: a copy of the picture of
/// macOS, the pointer painted over it, and the encoder.
#[test]
#[ignore = "measures for seconds"]
fn bench_work_for_each_frame() {
    let (width, height, fps, seconds) = (3024, 1964, 60, 10);
    let plan = VideoPlan { source: Rect::from_size(0, 0, width, height), width, height };
    let path = folder().join(format!("snaplite-bench-retina-{}.mp4", std::process::id()));
    let pointer = Arc::new(Pointer { path: PointerPath::new(Timing::LOCAL), looks: Looks::default() });
    let look = pointer.looks.add(arrow());
    // Without it, the pictures go to the encoder as they are, as when ScreenCaptureKit put the pointer in.
    let painted = (std::env::var("SNAPLITE_BENCH_POINTER").as_deref() != Ok("0")).then(|| pointer.clone());
    let extras = Extras { pointer: true, painted, rings: None, covers: Vec::new(), watermark: Watermark::new(""), stamp: StampPlace::None };
    let mut painter = Painter::new(plan, 1.0, extras).unwrap();
    let mut writer = VideoWriter::new(&path, plan, fps, false).unwrap();
    // As ScreenCaptureKit gives them: a few that go around, of a page of text that scrolls.
    let pool = source::pool_for(plan).unwrap();
    let text = page(height + 6 * 16, false);
    let screens: Vec<Picture> = (0..6)
        .map(|i| {
            let picture = new_picture(&pool);
            let pixels: Vec<u32> = (0..width * height).map(|p| text.at(Point::new(p % width % WIDTH, p / width + i * 16))).collect();
            fill(&picture.0, &pixels);
            picture
        })
        .collect();
    let mut slots = FrameClock::new(fps);
    let (mut painting, mut encoding, mut most) = (0.0, 0.0, 0.0f64);
    let (process, service, own) = (processor_time(), encoder_service_time(), thread_time());
    let start = now();
    let (mut written, mut unchanged) = (0, 0);
    let still = std::env::var("SNAPLITE_BENCH_STILL").is_ok();
    loop {
        let moment = now();
        let x = ((moment - start) / (SECOND / 1000) % 3000) as i32;
        pointer.path.add(moment, Point::new(x, 900), Some(look));
        let time = moment - start;
        if time >= seconds * SECOND {
            break;
        }
        let wait = slots.wait(time);
        if wait > 0 {
            std::thread::sleep(Duration::from_millis((wait / (SECOND / 1000)).clamp(1, 4) as u64));
            continue;
        }
        if writer.look(moment).unwrap() != EncoderState::Ready {
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }
        let (slot, stays) = slots.take(time);
        let began = Instant::now();
        // A new picture every third frame, as of a page that scrolls by itself; or none after the first, as of a still screen.
        let shown = if still { 0 } else { slot / 3 };
        let screen = screens[shown as usize % screens.len()].clone();
        let Painted::New(picture) = painter.paint((shown, screen), moment - source::LATENCY, false, false).unwrap() else {
            unchanged += 1;
            continue;
        };
        let painted = began.elapsed().as_secs_f64();
        writer.write(&picture.0, slots.time_of(slot), slots.duration_of(slot, stays)).unwrap();
        let whole = began.elapsed().as_secs_f64();
        (painting, encoding, most) = (painting + painted, encoding + whole - painted, most.max(whole));
        written += 1;
    }
    writer.finish().unwrap();
    let elapsed = (now() - start) as f64 / SECOND as f64;
    let (process, service, own) = (processor_time() - process, encoder_service_time() - service, thread_time() - own);
    println!(
        "{width} x {height} at {fps} fps for {elapsed:.1} s, {}: {written} frames, {unchanged} unchanged, {} slots skipped of {}",
        if still { "still screen" } else { "a new picture every third frame" },
        slots.skipped(),
        slots.next_slot()
    );
    println!(
        "  per frame: painting {:.2} ms, handing to the encoder {:.2} ms, at most {:.2} ms",
        painting / written as f64 * 1e3,
        encoding / written as f64 * 1e3,
        most * 1e3
    );
    println!(
        "  processor: this process {:.1}% of a core (the recording thread {:.1}%), the encoder service {:.1}%",
        process / elapsed * 100.0,
        own / elapsed * 100.0,
        service / elapsed * 100.0
    );
    println!("  file {} KB", std::fs::metadata(&path).unwrap().len() / 1024);
    let _ = std::fs::remove_file(&path);
}

/// How evenly the pointer moves in a real recording, `SNAPLITE_BENCH_VIDEO`, made at `SNAPLITE_BENCH_FPS` (60 unless named) of
/// the pointer moving over a plain area, without clicks. The pointer is what differs from the most common brightness of a frame.
/// Each step is compared with the mean of the steps before and after it, as a hand changes its speed slowly.
#[test]
#[ignore = "measures a recording, run by hand"]
fn bench_pointer_of_a_recording() {
    let Ok(video) = std::env::var("SNAPLITE_BENCH_VIDEO") else {
        eprintln!("SNAPLITE_BENCH_VIDEO names no recording");
        return;
    };
    let fps: u32 = std::env::var("SNAPLITE_BENCH_FPS").ok().and_then(|f| f.parse().ok()).unwrap_or(60);
    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height", "-of", "csv=p=0", &video])
        .output()
        .expect("FFmpeg is installed");
    let size = String::from_utf8_lossy(&probe.stdout);
    let (width, height) = size.trim().split_once(',').map(|(w, h)| (w.parse::<usize>().unwrap(), h.parse::<usize>().unwrap())).unwrap();
    // Frames that were left out because nothing changed are shown again, as a player does.
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-v", "error", "-i", &video, "-fps_mode", "cfr", "-r", &fps.to_string(), "-f", "rawvideo", "-pix_fmt", "gray", "-"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let out = ffmpeg.stdout.as_mut().unwrap();
    let mut frame = vec![0u8; width * height];
    let mut places: Vec<Option<(f64, f64)>> = Vec::new();
    while out.read_exact(&mut frame).is_ok() {
        let mut counts = [0usize; 256];
        frame.iter().for_each(|&v| counts[v as usize] += 1);
        let ground = (0..256).max_by_key(|&v| counts[v]).unwrap() as i32;
        let (mut n, mut sx, mut sy) = (0usize, 0f64, 0f64);
        for (i, &v) in frame.iter().enumerate() {
            if (v as i32 - ground).abs() > 40 {
                (n, sx, sy) = (n + 1, sx + (i % width) as f64, sy + (i / width) as f64);
            }
        }
        places.push((n >= 20).then_some((sx / n as f64, sy / n as f64)));
    }
    ffmpeg.wait().unwrap();
    let steps: Vec<Option<f64>> = places
        .windows(2)
        .map(|p| match (p[0], p[1]) {
            (Some(a), Some(b)) => Some((b.0 - a.0).hypot(b.1 - a.1)),
            _ => None,
        })
        .collect();
    // Only where the hand moves on: the steps around a step are at least 2 px.
    let (mut offs, mut stops, mut most, mut least) = (Vec::new(), 0, 0f64, f64::MAX);
    for s in steps.windows(3) {
        let (Some(before), Some(step), Some(after)) = (s[0], s[1], s[2]) else { continue };
        if before < 2.0 || after < 2.0 {
            continue;
        }
        let ratio = step / ((before + after) / 2.0);
        offs.push((ratio - 1.0).abs());
        (most, least) = (most.max(ratio), least.min(ratio));
        if step < 0.5 {
            stops += 1;
        }
    }
    let seen = places.iter().filter(|p| p.is_some()).count();
    eprintln!("{} frames at {fps} fps, the pointer found in {seen}; {} steps while moving", places.len(), offs.len());
    if !offs.is_empty() {
        eprintln!(
            "steps off those around them by {:.1}% on average, largest {:.2}, smallest {:.2} of their mean; {stops} standing still",
            mean(&offs) * 100.0,
            most,
            least
        );
    }
}
