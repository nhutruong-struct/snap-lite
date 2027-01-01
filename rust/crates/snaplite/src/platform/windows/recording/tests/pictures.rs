//! What the GPU draws: areas at the size of the video, and the pointer, the clicks and the time over them.

use std::collections::HashSet;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use snaplite_core::corners::Corners;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::pixels::{Bitmap, Premultiplied};
use snaplite_core::recording::click_rings::{self, ClickRings};
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::plan::VideoPlan;
use snaplite_core::recording::pointer_path::{self, PointerPath};
use snaplite_core::stamp::{Stamp, StampPlace};
use snaplite_core::watermark::Watermark;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, HICON, IDC_ARROW, IDC_IBEAM, IDC_WAIT, LoadCursorW};
use windows::core::PCWSTR;

use super::super::super::dib::Dib;
use super::super::super::now;
use super::super::super::text::install_for_tests;
use super::super::frame_painter::{Extras, FramePainter, measure, time_at};
use super::super::gpu::{Gpu, texture_of};
use super::super::mp4::{Frames, Mp4Writer};
use super::super::screen_source::{InMemory, Scaler};
use super::videos::put;
use super::*;

const AREA: Rect = Rect::new(1000, 500, 1640, 860);

fn gpu() -> Gpu {
    Gpu::new(HMONITOR::default()).unwrap()
}

fn pixels_of(gpu: &Gpu, picture: &InMemory) -> Vec<u32> {
    let mut all = Vec::new();
    picture.read(gpu, |_, row| all.extend_from_slice(row)).unwrap();
    all
}

/// Puts a made-up area through the scaler and reads the video's picture back.
fn scale(plan: VideoPlan, area: impl Fn(i32, i32) -> u32) -> Vec<u32> {
    let gpu = gpu();
    let target = InMemory::new(&gpu, plan.width, plan.height).unwrap();
    let scaler = Scaler::new(&gpu, plan, &target.frame).unwrap();
    let (width, height) = (plan.source.width(), plan.source.height());
    let pixels: Vec<u32> = (0..width * height).map(|i| 0xFF00_0000 | area(i % width, i / width)).collect();
    put(&gpu, &scaler.picture, &pixels, width as u32);
    gpu.run(&scaler.commands);
    pixels_of(&gpu, &target)
}

#[test]
fn enlarging_repeats_every_pixel_exactly() {
    let area = |x: i32, y: i32| ((x * 7919 + y * 104_729) & 0xFF_FFFF) as u32;
    let video = scale(VideoPlan::new(Rect::new(0, 0, 640, 360), Rect::new(0, 0, 1920, 1080)), area);
    assert_eq!(video.len(), 1920 * 1080);
    for (i, &pixel) in video.iter().enumerate() {
        let (x, y) = (i as i32 % 1920, i as i32 / 1920);
        assert_eq!(pixel, 0xFF00_0000 | area(x / 3, y / 3), "at {x},{y}");
    }
}

#[test]
fn reducing_keeps_the_picture_in_place_and_blends_thin_lines() {
    // The second is halved before it is drawn.
    for (width, height) in [(5120, 2880), (11520, 2160)] {
        let bounds = Rect::new(0, 0, width, height);
        let plan = VideoPlan::new(bounds, bounds);
        // Left half: a ramp. Right half: lines one pixel wide, which must become grey rather than drop out.
        let video =
            scale(
                plan,
                |x, y| {
                    if x < width / 2 { (x as i64 * 255 / width as i64) as u32 * 0x01_0101 } else { [0xFF_FFFF, 0][y as usize % 2] }
                },
            );
        let at = |x: i32, y: i32| (video[(plan.width * y + x) as usize] & 255) as i32;
        for x in (100..plan.width / 2 - 100).step_by(97) {
            let (is, should) = (at(x, plan.height / 2), x * 255 / plan.width);
            assert!((is - should).abs() <= 2, "{is} instead of {should} at {x}");
        }
        let mean = (0..plan.height).map(|y| at(plan.width * 3 / 4, y)).sum::<i32>() / plan.height;
        assert!((120..=135).contains(&mean), "{mean}");
    }
}

fn under(x: i32, y: i32) -> u32 {
    let grey = ((x * 3 + y * 5) & 255) as u32 * 0x01_0101;
    0xFF00_0000 | (grey ^ if (x / 8 + y / 8) % 2 == 0 { 0 } else { 0xFF_8000 })
}

fn all_under(width: i32, height: i32) -> Vec<u32> {
    (0..width * height).map(|i| under(i % width, i / width)).collect()
}

fn cursor(name: PCWSTR) -> isize {
    unsafe { LoadCursorW(None, name) }.unwrap().0 as isize
}

/// A frame of the video with the pointer in it.
fn paint(gpu: &Gpu, plan: VideoPlan, at: Point, cursor: isize, moment: i64, rings: Option<Arc<ClickRings>>) -> Vec<u32> {
    let picture = gpu.texture(&texture_of(plan.width, plan.height)).unwrap();
    put(gpu, &picture, &all_under(plan.width, plan.height), plan.width as u32);
    let frame = InMemory::new(gpu, plan.width, plan.height).unwrap();
    let path = Arc::new(PointerPath::default());
    path.add(0, at, Some(cursor));
    let extras = Extras { path: Some(path), rings, ..Default::default() };
    FramePainter::new(gpu, plan, &picture, extras, 1.0).unwrap().paint(&frame.frame, 0, moment + pointer_path::DELAY).unwrap();
    pixels_of(gpu, &frame)
}

/// The way the recorder does it, with the encoder reading its frames meanwhile. When frames were copies of the picture, those of the
/// first 200 ms showed what had been drawn into it after the copy.
#[test]
fn every_frame_of_the_video_has_its_own_picture_and_pointer() {
    start_media_foundation();
    const FRAMES: i64 = 40;
    let (gpu, cursor, plan) = (gpu(), cursor(IDC_ARROW), VideoPlan { source: AREA, width: 1920, height: 1080 });
    for pause in [0, 10] {
        let folder = Folder::new();
        let file = folder.file("pointer.mp4");
        let picture = gpu.texture(&texture_of(1920, 1080)).unwrap();
        let path = Arc::new(PointerPath::default());
        for i in 0..FRAMES as i32 * 2 {
            // Twice as many places as frames, 3 pixels of the screen apart.
            path.add(i as i64 * SECOND / 120, Point::new(AREA.l + 20 + i * 3, AREA.t + 100), Some(cursor));
        }
        let mut writer = Mp4Writer::new(&file, (1920, 1080), 60, false, Frames::OnGpu(&gpu), true).unwrap();
        let scaler = Scaler::new(&gpu, plan, &picture).unwrap();
        let extras = Extras { path: Some(path), ..Default::default() };
        let mut painter = FramePainter::new(&gpu, plan, &picture, extras, 1.0).unwrap();
        for slot in 0..FRAMES {
            let frame = loop {
                match writer.new_frame().unwrap() {
                    Some(frame) => break frame,
                    None => thread::sleep(Duration::from_millis(1)),
                }
            };
            // Blue, with a green bar that moves on in every other frame.
            if slot % 2 == 0 {
                let is_bar = |i: i64| (200..240).contains(&(i / 640)) && i % 640 / 10 == slot;
                let area: Vec<u32> = (0..640 * 360).map(|i| if is_bar(i) { 0xFF30_E030 } else { 0xFF30_70B0 }).collect();
                put(&gpu, &scaler.picture, &area, 640);
                gpu.run(&scaler.commands);
            }
            let (texture, slice) = writer.texture_of(&frame).unwrap();
            painter.paint(&texture, slice, slot * SECOND / 60 + pointer_path::DELAY).unwrap();
            writer.write(frame, slot, 1).unwrap();
            thread::sleep(Duration::from_millis(pause));
        }
        writer.finish().unwrap();
        drop(writer);
        let mut wrong = Vec::new();
        let count = decode(&file, |n, bytes| {
            let first = |y: usize, part: usize, above: u8| {
                bytes[y * 1920 * 4..][..1920 * 4].as_chunks::<4>().0.iter().position(|p| p[part] > above).map_or(-1, |x| x as i64)
            };
            let (n, pointer, bar) = (n as i64, first(320, 2, 150), first(660, 1, 170));
            if (pointer - (20 + n * 6) * 3).abs() > 24 || (bar - n / 2 * 2 * 30).abs() > 8 {
                wrong.push(format!("{n}: pointer {pointer}, bar {bar}"));
            }
            true
        });
        assert_eq!(count, FRAMES as usize);
        assert!(wrong.is_empty(), "with {pause} ms between them: {wrong:?}");
    }
}

fn channels(a: u32, b: u32) -> impl Iterator<Item = u8> {
    a.to_le_bytes().into_iter().zip(b.to_le_bytes()).take(3).map(|(a, b)| a.abs_diff(b))
}

#[test]
fn the_pointer_looks_as_windows_draws_it() {
    let gpu = gpu();
    let plan = VideoPlan { source: AREA, width: AREA.width(), height: AREA.height() };
    let original = all_under(plan.width, plan.height);
    for (name, x, y) in [
        (IDC_ARROW, 1300, 700),
        (IDC_IBEAM, 1300, 700), // inverts what is under it, with the classic pointers
        (IDC_ARROW, 1000, 500),
        (IDC_IBEAM, 1000, 500), // partly outside, at the top left
        (IDC_ARROW, 1630, 850), // and at the bottom right
        (IDC_ARROW, 900, 700),  // not in the area at all
    ] {
        let cursor = cursor(name);
        let icon = HICON(cursor as *mut _);
        let (_, _, hotspot) = measure(icon).unwrap();
        let mut expected = Dib::new(plan.width, plan.height).unwrap();
        expected.bitmap.copy_from_slice(&original);
        unsafe { DrawIconEx(expected.dc(), x - AREA.l - hotspot.x, y - AREA.t - hotspot.y, icon, 0, 0, 0, None, DI_NORMAL) }.unwrap();
        expected.finish();

        let shown = paint(&gpu, plan, Point::new(x, y), cursor, 0, None);
        let mut drawn = 0;
        for (i, (&shown, &expected)) in shown.iter().zip(expected.bitmap.iter()).enumerate() {
            assert!(channels(shown, expected).all(|d| d <= 2), "{shown:08X} instead of {expected:08X}");
            drawn += (shown << 8 != original[i] << 8) as i32;
        }
        assert_eq!(x >= AREA.l, drawn > 0);
    }
}

#[test]
fn it_is_enlarged_with_the_picture() {
    let (gpu, arrow, at) = (gpu(), cursor(IDC_ARROW), Point::new(1300, 700));
    let small = paint(&gpu, VideoPlan { source: AREA, width: 640, height: 360 }, at, arrow, 0, None);
    let large = paint(&gpu, VideoPlan { source: AREA, width: 1920, height: 1080 }, at, arrow, 0, None);
    let changed = |picture: &[u32], width: i32| picture.iter().zip(all_under(width, width * 9 / 16)).filter(|&(&p, u)| p != u).count();
    let times = changed(&large, 1920) as f32 / changed(&small, 640) as f32;
    assert!((8.0..=10.0).contains(&times), "{times}");
    // Its tip is at the same place of the picture.
    assert_ne!(large[203 * 3 * 1920 + 302 * 3], under(302 * 3, 203 * 3));
}

#[test]
fn a_click_is_marked_around_the_pointer_and_lets_the_picture_through() {
    let (gpu, arrow, at) = (gpu(), cursor(IDC_ARROW), Point::new(1300, 700));
    for times in [1, 3] {
        let width = 640 * times;
        let plan = VideoPlan { source: AREA, width, height: 360 * times };
        let plain = paint(&gpu, plan, at, arrow, 0, None);
        let rings = Arc::new(ClickRings::default());
        rings.add(0, at);
        rings.add(0, Point::new(1001, 501)); // partly outside
        let marked = paint(&gpu, plan, at, arrow, 0, Some(rings.clone()));
        let changed: Vec<usize> = (0..plain.len()).filter(|&i| plain[i] != marked[i]).collect();
        assert!((300..=1000).contains(&(changed.len() as i32 / (times * times))), "{}", changed.len());
        let place = |i: usize| (i as i32 % width / times + AREA.l, i as i32 / width / times + AREA.t);
        for (x, y) in changed.iter().map(|&i| place(i)) {
            assert!((x - 1300).abs() <= 16 && (y - 700).abs() <= 16 || x <= 1016 && y <= 516, "{x},{y}");
        }
        // In the middle of both sides alike.
        let around: Vec<usize> = changed.into_iter().filter(|&i| place(i).0 > 1200).collect();
        let mean = |f: &dyn Fn(usize) -> f64| around.iter().map(|&i| f(i)).sum::<f64>() / around.len() as f64;
        let x = mean(&|i| (i % width as usize) as f64 + 0.5) / times as f64 + AREA.l as f64;
        let y = mean(&|i| (i / width as usize) as f64 + 0.5) / times as f64 + AREA.t as f64;
        assert!((x - 1300.5).abs() <= 0.6 && (y - 700.5).abs() <= 0.6, "around {x},{y}");
        // Yellow over the picture: less blue, and what was darker is still darker.
        assert!(mean(&|i| (marked[i] & 255) as f64) < mean(&|i| (plain[i] & 255) as f64));
        assert_eq!(plain, paint(&gpu, plan, at, arrow, click_rings::DURATION, Some(rings)));
    }
}

/// The GPU draws the same as the processor does into a picture, anew every second, and nothing around it changes.
#[test]
fn the_time_runs_along_in_the_video() {
    install_for_tests();
    let gpu = gpu();
    for (place, width, height) in [(StampPlace::TopRight, 640, 360), (StampPlace::Bottom, 1280, 720)] {
        let plan = VideoPlan { source: AREA, width, height };
        let original = all_under(width, height);
        let picture = gpu.texture(&texture_of(width, height)).unwrap();
        put(&gpu, &picture, &original, width as u32);
        let frame = InMemory::new(&gpu, width, height).unwrap();
        let extras = Extras { stamp: place, ..Default::default() };
        let mut painter = FramePainter::new(&gpu, plan, &picture, extras, 1.0).unwrap();
        let (now, mut texts) = (now(), HashSet::new());
        for second in 0..3 {
            painter.paint(&frame.frame, 0, now + second * SECOND).unwrap();
            let shown = pixels_of(&gpu, &frame);
            // The clock of the test may be a second further than that of the painter.
            let is_shown = (-1..=1).any(|late| {
                let mut stamp = Stamp::new(place, time_at(now + (second + late) * SECOND));
                let mut expected = Bitmap::new(width, height);
                expected.copy_from_slice(&original);
                assert!(stamp.fit(expected.bounds(), width as f32 / 640.0));
                stamp.draw(&mut expected.surface());
                let is_same = shown.iter().zip(expected.iter()).all(|(&a, &b)| channels(a, b).all(|d| d <= 1));
                if is_same {
                    texts.insert(stamp.time.text());
                }
                is_same
            });
            assert!(is_shown, "second {second} looks different");
        }
        assert_eq!(texts.len(), 3);
    }
}

/// The GPU lays it over the picture as the processor does.
#[test]
fn the_watermark_is_all_over_the_video() {
    install_for_tests();
    let (gpu, plan) = (gpu(), VideoPlan { source: AREA, width: 1280, height: 720 });
    let original = all_under(1280, 720);
    let picture = gpu.texture(&texture_of(1280, 720)).unwrap();
    put(&gpu, &picture, &original, 1280);
    let frame = InMemory::new(&gpu, 1280, 720).unwrap();
    let extras = Extras { watermark: Watermark::new("© ABC"), ..Default::default() };
    FramePainter::new(&gpu, plan, &picture, extras, 1.0).unwrap().paint(&frame.frame, 0, now()).unwrap();
    let mut expected = Bitmap::new(1280, 720);
    expected.copy_from_slice(&original);
    let mut watermark = Watermark::new("© ABC");
    watermark.fit(expected.bounds(), 2.0);
    watermark.draw(&mut expected.surface());
    assert!(pixels_of(&gpu, &frame).iter().zip(expected.iter()).all(|(&a, &b)| channels(a, b).all(|d| d <= 1)));
}

#[test]
fn the_corners_of_a_window_are_black_in_the_video() {
    let (gpu, plan) = (gpu(), VideoPlan { source: AREA, width: 1280, height: 720 });
    let original = all_under(1280, 720);
    let picture = gpu.texture(&texture_of(1280, 720)).unwrap();
    put(&gpu, &picture, &original, 1280);
    let frame = InMemory::new(&gpu, 1280, 720).unwrap();
    let covers = Corners::round(AREA, 8.0).covers(plan);
    let mut expected = original.clone();
    for (place, cover) in &covers {
        for (i, &over) in cover.iter().enumerate() {
            let (x, y) = (place.l + i as i32 % place.width(), place.t + i as i32 / place.width());
            let pixel = &mut expected[(y * 1280 + x) as usize];
            *pixel = Premultiplied(over).over(*pixel);
        }
    }
    let extras = Extras { covers, ..Default::default() };
    FramePainter::new(&gpu, plan, &picture, extras, 1.0).unwrap().paint(&frame.frame, 0, now()).unwrap();
    let painted = pixels_of(&gpu, &frame);
    assert_eq!(painted[0] & 0xFF_FFFF, 0);
    assert!(painted.iter().zip(&expected).all(|(&a, &b)| channels(a, b).all(|d| d <= 1)));
}

#[test]
fn an_animated_pointer_moves_and_a_plain_one_does_not() {
    let gpu = gpu();
    let plan = VideoPlan { source: AREA, width: AREA.width(), height: AREA.height() };
    let at = |name, step| paint(&gpu, plan, Point::new(1300, 700), cursor(name), step * SECOND / 20, None);
    assert!(at(IDC_WAIT, 0) != at(IDC_WAIT, 5));
    assert!(at(IDC_WAIT, 0) == at(IDC_WAIT, 18));
    assert!(at(IDC_ARROW, 0) == at(IDC_ARROW, 5));
}

#[test]
fn a_pointer_that_no_longer_exists_is_left_out() {
    let plan = VideoPlan { source: AREA, width: AREA.width(), height: AREA.height() };
    assert!(paint(&gpu(), plan, Point::new(1300, 700), 0x7FFF_0001, 0, None) == all_under(plan.width, plan.height));
}
