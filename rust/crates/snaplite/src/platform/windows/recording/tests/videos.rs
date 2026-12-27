//! What the encoders make of pictures and sound.

use std::f64::consts::TAU;
use std::thread;
use std::time::Duration;

use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;
use snaplite_core::recording::plan::VideoPlan;
use snaplite_core::text::{self, Font};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Gdi::HMONITOR;

use super::super::super::text::install_for_tests;
use super::super::gpu::{Gpu, texture_of};
use super::super::mp4::{Frame, Frames, Mp4Writer, POOL_SIZE};
use super::*;

fn frame(writer: &Mp4Writer) -> Frame {
    loop {
        match writer.new_frame().unwrap() {
            Some(frame) => return frame,
            None => thread::sleep(Duration::from_millis(1)),
        }
    }
}

fn fill(writer: &Mp4Writer, frame: &Frame, width: i32, height: i32, pixel: impl Fn(i32, i32) -> u32) {
    let fill = |row: &mut dyn FnMut(usize, &[u32])| {
        for y in 0..height {
            row(y as usize, &(0..width).map(|x| pixel(x, y)).collect::<Vec<_>>());
        }
        Ok(())
    };
    writer.fill(frame, fill).unwrap();
}

fn pattern(x: i32, y: i32, frame: i32) -> u32 {
    u32::from_le_bytes([(x + frame * 4) as u8, y as u8, (frame * 8) as u8, 0])
}

fn tone(frames: usize) -> Vec<i16> {
    (0..frames).flat_map(|i| [(8000.0 * (i as f64 * TAU * 440.0 / 48000.0).sin()) as i16; 2]).collect()
}

#[test]
fn sound_plays_at_the_time_it_was_written() {
    start_media_foundation();
    for hardware in [true, false] {
        let folder = Folder::new();
        let path = folder.file("sync.mp4");
        let mut writer = Mp4Writer::new(&path, (320, 240), 30, true, Frames::InMemory, hardware).unwrap();
        // Silence, then a tone from exactly 1 s, written as the sound thread does: 100 ms at a time.
        let mut samples = vec![0; 48000 * 2];
        samples.extend(tone(48000));
        for (i, chunk) in samples.chunks(4800 * 2).enumerate() {
            writer.sink().write_sound(chunk, i as i64 * 1_000_000).unwrap();
        }
        for slot in 0..60 {
            let frame = frame(&writer);
            fill(&writer, &frame, 320, 240, |x, y| pattern(x, y, 0));
            writer.write(frame, slot, 1).unwrap();
        }
        writer.finish().unwrap();
        drop(writer);
        // Within 20 ms: AAC starts a little early, which the decoder takes away again.
        let onset = sound_onset(&path).unwrap();
        assert!((onset - 10_000_000).abs() <= 200_000, "tone heard at {onset}");
    }
}

fn text_page(width: i32, height: i32, paper: u32, ink: u32, word: &str) -> Bitmap {
    let mut page = Bitmap::new(width, height);
    let all = page.bounds();
    let s = &mut page.surface();
    s.fill(all, paper);
    for (i, y) in (8..height - 30).step_by(26).enumerate() {
        let line: Vec<String> = (i..i + 14).map(|n| format!("{word} {}", n * 37)).collect();
        text::draw(s, &line.join(" "), 12 + i as i32 % 5, y, Font::typed(15), ink);
    }
    page
}

/// How close the brightness of a decoded picture is to the original: the signal-to-noise ratio in dB.
fn sharpness(original: &Bitmap, decoded: &[u8]) -> f64 {
    let brightness = |[b, g, r, _]: [u8; 4]| 0.0722 * b as f64 + 0.7152 * g as f64 + 0.2126 * r as f64;
    let error = original.iter().zip(decoded.as_chunks::<4>().0).map(|(&o, d)| {
        let o = o.to_le_bytes();
        (brightness(*d) - brightness(o)).powi(2)
    });
    10.0 * (255.0 * 255.0 / (error.sum::<f64>() / original.len() as f64).max(1e-6)).log10()
}

/// With a bit rate to keep, the first pictures after a change of the screen were blurry (36 dB with one hardware encoder, 28 dB with
/// another) and stayed so for a second or more.
#[test]
fn text_is_sharp_in_the_first_picture_after_the_screen_changed() {
    start_media_foundation();
    install_for_tests();
    const CHANGE: i64 = 15;
    let (width, height) = (1280, 720);
    let before = text_page(width, height, 0xFFFF_FFFF, 0xFF20_2020, "before");
    let after = text_page(width, height, 0xFF1E_1E1E, 0xFFE0_E0E0, "after");
    for hardware in [true, false] {
        let folder = Folder::new();
        let path = folder.file("sharp.mp4");
        let mut writer = Mp4Writer::new(&path, (width, height), 30, false, Frames::InMemory, hardware).unwrap();
        for slot in 0..CHANGE * 2 {
            let (frame, page) = (frame(&writer), if slot < CHANGE { &before } else { &after });
            fill(&writer, &frame, width, height, |x, y| page.row(x, y, 1)[0]);
            writer.write(frame, slot, 1).unwrap();
        }
        writer.finish().unwrap();
        drop(writer);
        let (first, changed) = (sharpness(&before, &frame_of(&path, 0)), sharpness(&after, &frame_of(&path, CHANGE as usize)));
        assert!(first > 38.0 && changed > 38.0, "first picture {first:.1} dB, first one after the change {changed:.1} dB");
    }
}

#[test]
fn colours_come_back_as_they_were() {
    start_media_foundation();
    const COLOURS: [u32; 8] = [0xD02020, 0x20A040, 0x2050D0, 0xE0B020, 0x808080, 0xF5F5F5, 0x101010, 0x9040C0];
    for hardware in [true, false] {
        let folder = Folder::new();
        let path = folder.file("colours.mp4");
        let mut writer = Mp4Writer::new(&path, (1280, 720), 30, false, Frames::InMemory, hardware).unwrap();
        for slot in 0..5 {
            let frame = frame(&writer);
            fill(&writer, &frame, 1280, 720, |x, _| COLOURS[x as usize / 160]);
            writer.write(frame, slot, 1).unwrap();
        }
        writer.finish().unwrap();
        drop(writer);
        let decoded = frame_of(&path, 4);
        for (i, colour) in COLOURS.iter().enumerate() {
            let now = &decoded[(360 * 1280 + i * 160 + 80) * 4..][..3];
            for (was, now) in colour.to_le_bytes().into_iter().zip(now) {
                assert!(was.abs_diff(*now) <= 6, "colour {colour:06X}: {was} became {now}");
            }
        }
    }
}

#[test]
fn frames_on_the_gpu_become_an_h264_file() {
    start_media_foundation();
    let folder = Folder::new();
    let path = folder.file("gpu.mp4");
    let gpu = Gpu::new(HMONITOR::default()).unwrap();
    let mut writer = Mp4Writer::new(&path, (640, 360), 30, false, Frames::OnGpu(&gpu), true).unwrap();
    assert!(writer.is_on_gpu());
    let picture = gpu.texture(&texture_of(640, 360)).unwrap();
    for slot in 0..30 {
        // Dark, with a white band that moves down 8 rows a frame, drawn where the capture puts its pictures.
        let pixels: Vec<u32> = (0..640 * 360).map(|i| if i / 640 / 8 == slot { 0xFFF0_F0F0 } else { 0xFF10_1010 }).collect();
        put(&gpu, &picture, &pixels, 640);
        let frame = frame(&writer);
        let (texture, slice) = writer.texture_of(&frame).unwrap();
        unsafe { gpu.context.CopySubresourceRegion(&texture, slice, 0, 0, 0, &picture, 0, None) };
        writer.write(frame, slot, 1).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    let info = Info::read(&path);
    assert_eq!((info.video.format, info.size, info.video.starts.len()), (MFVideoFormat_H264, (640, 360), 30));
    assert!((9_900_000..=10_100_000).contains(&info.video.end), "{}", info.video.end);
    // The picture is what was copied into the texture, not an empty one.
    let pixels = frame_of(&path, 10);
    let green = |y: usize| pixels[(y * 640 + 320) * 4 + 1];
    assert!(green(10 * 8 + 4) > 180 && green(200) < 60, "band {}, elsewhere {}", green(84), green(200));
}

/// Pixels of the processor into a texture.
pub fn put(gpu: &Gpu, texture: &ID3D11Texture2D, pixels: &[u32], width: u32) {
    unsafe { gpu.context.UpdateSubresource(texture, 0, None, pixels.as_ptr().cast(), width * 4, 0) };
}

#[test]
fn frames_in_memory_become_an_h264_file_with_the_right_frames_and_duration() {
    start_media_foundation();
    let plan = VideoPlan::new(Rect::new(0, 0, 321, 241), Rect::new(0, 0, 1000, 1000)).not_enlarged();
    for hardware in [true, false] {
        let folder = Folder::new();
        let path = folder.file("memory.mp4");
        let mut writer = Mp4Writer::new(&path, (plan.width, plan.height), 30, true, Frames::InMemory, hardware).unwrap();
        let sound = tone(48000 * 2);
        // 20 ms at a time, as they come from the sound thread.
        let mut chunks = sound.chunks(960 * 2).enumerate().map(|(i, c)| (i as i64 * 200_000, c)).peekable();
        for slot in 0..60 {
            let frame = frame(&writer);
            fill(&writer, &frame, plan.width, plan.height, |x, y| pattern(x, y, slot));
            writer.write(frame, slot as i64, 1).unwrap();
            while let Some((time, chunk)) = chunks.next_if(|(time, _)| slot == 59 || *time <= slot as i64 * 10_000_000 / 30) {
                writer.sink().write_sound(chunk, time).unwrap();
            }
        }
        writer.finish().unwrap();
        drop(writer);
        let info = Info::read(&path);
        assert_eq!((info.video.format, info.size, info.video.starts.len()), (MFVideoFormat_H264, (320, 240), 60));
        // Picture and sound both start at zero: nothing shifts one against the other.
        assert_eq!(info.video.starts[0], 0);
        assert!((19_900_000..=20_100_000).contains(&info.video.end), "{}", info.video.end);
        let sound = info.sound.unwrap();
        assert_eq!(sound.format, MFAudioFormat_AAC);
        assert!((0..=300_000).contains(&sound.starts[0]) && (19_000_000..=20_500_000).contains(&sound.end), "until {}", sound.end);
    }
}

/// The file keeps only how long each frame is, so one before a hole has to say that it stays.
#[test]
fn a_frame_that_stays_keeps_what_follows_in_its_place() {
    start_media_foundation();
    // A long hole; then short ones, as an encoder that is too slow for a while leaves them.
    let stays = |slot: i64| if slot == 40 { 43 } else { 1 + ((90..240).contains(&slot) && slot % 2 == 1) as i32 };
    let gpu = Gpu::new(HMONITOR::default()).unwrap();
    for (on_gpu, hardware) in [(true, true), (true, false), (false, true), (false, false)] {
        let frames = if on_gpu { Frames::OnGpu(&gpu) } else { Frames::InMemory };
        let folder = Folder::new();
        let path = folder.file("stays.mp4");
        let mut writer = Mp4Writer::new(&path, (640, 360), 60, true, frames, hardware).unwrap();
        writer.sink().write_sound(&tone(48000 * 5), 0).unwrap();
        assert_eq!(writer.is_on_gpu(), on_gpu);
        let (mut starts, mut slot) = (Vec::new(), 0);
        while slot < 300 {
            starts.push(slot);
            let frame = frame(&writer);
            if on_gpu {
                writer.texture_of(&frame).unwrap();
            } else {
                fill(&writer, &frame, 640, 360, |x, y| pattern(x, y, slot as i32));
            }
            writer.write(frame, slot, stays(slot)).unwrap();
            slot += stays(slot) as i64;
        }
        writer.finish().unwrap();
        drop(writer);
        let info = Info::read(&path);
        // Frames in memory are repeated. With textures that depends on the encoder: the one of Windows itself, for computers
        // without one in the hardware, gets them repeated too.
        let repeats = !on_gpu || info.video.starts.len() == 300;
        assert_eq!((info.video.starts.len(), info.video.starts[0]), (if repeats { 300 } else { starts.len() }, 0));
        assert!(
            (49_990_000..=50_010_000).contains(&info.video.end),
            "on the GPU: {on_gpu}, hardware allowed: {hardware}, until {}, starts {:?}",
            info.video.end,
            info.video.starts
        );
        let sound = info.sound.unwrap();
        assert!((49_800_000..=50_500_000).contains(&sound.end), "sound until {}", sound.end);
        let slots: Vec<i64> = info.video.starts.iter().map(|&t| (t as f64 * 60.0 / 1e7).round() as i64).collect();
        assert_eq!(slots, if repeats { (0..300).collect() } else { starts });
        if on_gpu {
            // Seeking lands on the last frame that stands for itself, not on one from somewhere else.
            let found = read_track(&open(&path, None), FIRST_VIDEO, 40_000_000).starts[0];
            assert!(info.video.starts.contains(&found) && found <= 40_000_000, "found {found}");
        }
    }
}

/// With the index that Windows writes, its own reader said other times than those of the frames.
#[test]
fn every_frame_is_shown_at_its_time_also_after_a_jump() {
    start_media_foundation();
    for hardware in [true, false] {
        let folder = Folder::new();
        let path = folder.file("jump.mp4");
        let mut writer = Mp4Writer::new(&path, (320, 240), 60, true, Frames::InMemory, hardware).unwrap();
        writer.sink().write_sound(&tone(48000 * 10), 0).unwrap();
        for slot in 0..600 {
            let frame = frame(&writer);
            fill(&writer, &frame, 320, 240, |x, y| pattern(x, y, slot));
            writer.write(frame, slot as i64, 1).unwrap();
        }
        writer.finish().unwrap();
        drop(writer);
        for from in [0, 150, 290, 430, 590] {
            let read = read_track(&open(&path, None), FIRST_VIDEO, from * 10_000_000 / 60 + 10);
            let slots: Vec<i64> = read.starts.iter().map(|&t| (t as f64 * 60.0 / 1e7).round() as i64).collect();
            // Up to the last one, and one after the other: a wrong time would leave some out or have too many.
            let first = 600 - slots.len() as i64;
            assert!(first <= from, "from {from}: only {} frames", slots.len());
            assert_eq!(slots, (first..600).collect::<Vec<_>>(), "from {from}, hardware allowed: {hardware}");
        }
    }
}

#[test]
fn the_pool_runs_dry_instead_of_growing() {
    start_media_foundation();
    let folder = Folder::new();
    let writer = Mp4Writer::new(&folder.file("pool.mp4"), (64, 64), 30, false, Frames::InMemory, false).unwrap();
    let frames: Vec<Frame> = (0..POOL_SIZE + 2).filter_map(|_| writer.new_frame().unwrap()).collect();
    assert_eq!(frames.len(), POOL_SIZE as usize);
    drop(frames);
    assert!(writer.new_frame().unwrap().is_some());
}
