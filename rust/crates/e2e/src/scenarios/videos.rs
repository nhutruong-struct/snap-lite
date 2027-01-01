//! From the bar before a recording to a file that others can play.

use std::fs;
use std::path::Path;
use std::process::Child;
use std::time::Instant;

use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::input::Key;
use snaplite_core::overlay::buttons::ButtonId;
use snaplite_core::overlay::record_bar;
use snaplite_core::recording::recorder_bar::RecorderButton;
use snaplite_core::stamp::StampPlace;

use super::pictures::{corners_of, expect_clear_corners};
use super::windows::{close_folder, entry};
use snaplite_core::pixels::Bitmap;

use crate::feature::Feature;
use crate::stage::{COMMAND, Done, NONE, Stage, expect, middle, pause, seconds, wait_for};
use crate::video::{self, FEW_COLORS, LOSSY, Video};
use crate::{picture, platform, scene};

/// With the counter.
const AREA: Rect = Rect::from_size(41, 41, 802, 562);

fn begin(s: &mut Stage) -> Done {
    s.show_scene()?;
    s.start()
}

/// Frames in which something else than the scene is in a place.
fn frames_with_other(video: &Video, place: Rect) -> usize {
    // Not at the edges of the squares, where a video mixes the colours.
    let is_inside = |v: i32| (5..15).contains(&(v % 20));
    let all = (place.t..place.b).flat_map(|y| (place.l..place.r).map(move |x| Point::new(x, y)));
    let places: Vec<Point> = all.filter(|p| is_inside(p.x) && is_inside(p.y) && !scene::COUNTER.contains(*p)).collect();
    let is_other = |frame: &Bitmap, p: Point| {
        let is = frame.at(Point::new(p.x - video.part.l, p.y - video.part.t));
        !picture::is_near(is, scene::color_at(p), 2 * LOSSY)
    };
    video.frames.iter().filter(|f| places.iter().filter(|&&p| is_other(f, p)).count() * 50 > places.len()).count()
}

pub fn record(s: &mut Stage) -> Done {
    begin(s)?;
    let file = s.film(AREA, 3.0)?;
    let video = video::read(&file, AREA)?;
    video.expect_size()?;
    // Not their mean: a frame that shows the same as the one before may be left out, and that one stays longer.
    expect(video.says("codec_name", "h264") && video.says("r_frame_rate", "30/1"), "it is no H.264 with 30 frames a second")?;
    video.expect_motion(30, 3.2)?;
    // Without the pointer, though it is there.
    video.expect_scene(&[], LOSSY)?;
    expect(video::loudness(&file)?.is_none(), "there is sound that nobody asked for")?;
    expect(s.is_running() && s.videos().len() == 1, "there is more than one video")
}

pub fn record_60(s: &mut Stage) -> Done {
    s.settings.recording.fps = 60;
    begin(s)?;
    s.open_overlay_to_record()?;
    s.select(AREA)?;
    let bar = s.record_bar(AREA);
    s.click_button(&bar.buttons, ButtonId::Record)?;
    s.wait_until_overlay_closed()?;
    s.wait_for_first_frame(8.0)?;
    pause(seconds(2.0));
    s.click_recorder(RecorderButton::Stop)?;
    let video = video::read(&s.finished_video()?, AREA)?;
    expect(video.says("r_frame_rate", "60/1"), "it has not 60 frames a second")?;
    video.expect_motion(60, 2.4)?;
    video.expect_scene(&[], LOSSY)
}

pub fn record_gif(s: &mut Stage) -> Done {
    s.settings.recording.gif = true;
    begin(s)?;
    let small = Rect::from_size(41, 41, 702, 302);
    let file = s.film(small, 2.0)?;
    expect(file.extension().is_some_and(|e| e == "gif"), "it is no .gif")?;
    let video = video::read(&file, small)?;
    expect(video.says("width", "702") && video.says("height", "302"), "it has another size than on the screen")?;
    video.expect_motion(15, 2.2)?;
    video.expect_scene(&[], FEW_COLORS)
}

/// Records the window with the scene, chosen with a click.
fn film_round_window(s: &mut Stage) -> Result<(std::path::PathBuf, Rect), String> {
    s.show_round_scene()?;
    s.start()?;
    let scene = s.scene_area();
    let at = s.on_screen(Rect::from_size(300, 700, 1, 1));
    s.open_overlay_to_record()?;
    s.click(Point::new(at.l, at.t))?;
    s.key(Key::Enter, NONE)?;
    s.wait_until_overlay_closed()?;
    s.wait_for_first_frame(8.0)?;
    pause(seconds(2.0));
    Ok((s.stop_recording()?, Rect::from_size(0, 0, scene.width(), scene.height())))
}

pub fn corners_in_video(s: &mut Stage) -> Done {
    let (file, scene) = film_round_window(s)?;
    let video = video::read(&file, scene)?;
    video.expect_motion(30, 2.2)?;
    video.expect_scene(&corners_of(scene), LOSSY)?;
    let tips = [(0, 0), (scene.r - 1, 0), (0, scene.b - 1), (scene.r - 1, scene.b - 1)];
    for (i, frame) in video.frames.iter().enumerate() {
        for (x, y) in tips {
            let is = frame.at(Point::new(x, y));
            expect(picture::is_near(is, 0, LOSSY), format!("frame {} shows {is:06X} at {x},{y}, outside the corner", i + 1))?;
        }
    }
    Ok(())
}

pub fn corners_in_gif(s: &mut Stage) -> Done {
    s.settings.recording.gif = true;
    let (file, scene) = film_round_window(s)?;
    video::read(&file, scene)?.expect_scene(&corners_of(scene), FEW_COLORS)?;
    let png = s.folder.join("from-gif.png");
    video::to_png(&file, &png)?;
    expect_clear_corners(&fs::read(&png).map_err(|e| e.to_string())?, scene)
}

pub fn record_screen(s: &mut Stage) -> Done {
    begin(s)?;
    s.open_overlay_to_record()?;
    s.move_mouse(middle(s.on_screen(AREA)))?;
    s.letter('F')?;
    s.key(Key::Enter, NONE)?;
    s.wait_until_overlay_closed()?;
    s.wait_for_first_frame(8.0)?;
    pause(seconds(2.0));
    let file = s.stop_recording()?;
    let (display, scene) = (s.display.bounds, s.scene_area());
    let video = video::read_part(&file, display.offset(-scene.l, -scene.t), AREA)?;
    video.expect_motion(30, 2.2)?;
    // Large areas are made smaller, and then the squares have soft edges; their middles stay.
    video.expect_scene(&[], LOSSY)
}

pub fn choices(s: &mut Stage) -> Done {
    begin(s)?;
    let keys = ('A'..='Z').chain('0'..='9').map(Key::Char);
    let bar = s.record_bar(AREA);
    let keys: Vec<(Key, ButtonId)> = keys.filter_map(|k| Some((k, record_bar::choice_for(k)?))).filter(|k| bar.has(k.1)).collect();
    let mut buttons: Vec<ButtonId> = bar.buttons.iter().map(|b| b.id).collect();
    buttons.retain(|b| !matches!(b, ButtonId::Record | ButtonId::Close));
    expect(keys.len() == buttons.len(), format!("{} choices have a key, but there are {} buttons", keys.len(), buttons.len()))?;
    let mut wanted = s.settings.recording;
    s.open_overlay_to_record()?;
    s.select(AREA)?;
    // The format last: a GIF leaves out others.
    buttons.sort_by_key(|&b| b == ButtonId::Format);
    for id in buttons {
        s.click_button(&bar.buttons, id)?;
        wanted = record_bar::change(id, wanted);
    }
    s.click_button(&bar.buttons, ButtonId::Close)?;
    s.wait_until_overlay_closed()?;
    expect(s.recorder().is_none(), "closing the bar began a recording")?;
    s.quit()?;
    let kept = s.saved_settings().recording;
    expect(kept == wanted, format!("by buttons: {kept:?}, not {wanted:?}"))?;

    // Back by the keys, which begins with the format.
    s.settings.recording = kept;
    s.start()?;
    s.open_overlay_to_record()?;
    s.select(AREA)?;
    let mut keys = keys;
    keys.sort_by_key(|k| k.1 != ButtonId::Format);
    for (key, id) in keys {
        s.key(key, NONE)?;
        wanted = record_bar::change(id, wanted);
    }
    s.leave_overlay()?;
    s.quit()?;
    let kept = s.saved_settings().recording;
    expect(kept == wanted, format!("by keys: {kept:?}, not {wanted:?}"))
}

/// The scene goes on during a pause, so its counter jumps there.
fn expect_pauses(video: &Video, pauses: usize, recorded: f32) -> Done {
    let jumps = video.numbers.windows(2).filter(|n| n[1].abs_diff(n[0]) > 40).count();
    expect(jumps == pauses, format!("{jumps} pauses are in the video, not {pauses}"))?;
    video.expect_motion(30, recorded)?;
    video.expect_scene(&[], LOSSY)
}

pub fn pausing(s: &mut Stage) -> Done {
    begin(s)?;
    s.begin_recording(AREA)?;
    pause(seconds(1.0));
    for _ in 0..2 {
        s.shortcut(s.settings.pause_hotkey);
        pause(seconds(1.5));
    }
    for _ in 0..2 {
        s.click_recorder(RecorderButton::Pause)?;
        pause(seconds(1.5));
    }
    let file = s.stop_recording()?;
    expect_pauses(&video::read(&file, AREA)?, 2, 4.2)
}

/// The question whether to throw a video away: the button to keep it, or the other one.
fn answer(s: &mut Stage, keep: bool) -> Done {
    let bar = s.recorder_bar()?;
    let question = wait_for("there is no question", seconds(5.0), || {
        let windows = s.recorder().map(platform::windows).unwrap_or_default();
        windows.into_iter().find(|w| {
            *w != bar && w.width() < 4 * w.height() && w.width() > scaled(300.0, s.display.scale) && !w.contains_rect(s.display.bounds)
        })
    })?;
    pause(seconds(0.4));
    let size = |v: f32| scaled(v, s.display.scale);
    let x = question.r - size(if keep { 22.0 + 50.0 } else { 22.0 + 108.0 + 12.0 + 60.0 });
    s.click(Point::new(x, question.b - size(18.0 + 18.0)))
}

pub fn discard(s: &mut Stage) -> Done {
    begin(s)?;
    s.begin_recording(AREA)?;
    pause(seconds(1.0));
    s.click_recorder(RecorderButton::Discard)?;
    answer(s, true)?;
    pause(seconds(1.5));
    let file = s.stop_recording()?;
    let video = video::read(&file, AREA)?;
    expect(video.frames.len() > 60, format!("it did not go on after the question: {} frames", video.frames.len()))?;
    video.expect_scene(&[], LOSSY)?;

    s.record(AREA)?;
    wait_for("the second recording does not begin", seconds(8.0), || s.recorder_bar().ok())?;
    pause(seconds(1.5));
    s.click_recorder(RecorderButton::Discard)?;
    answer(s, false)?;
    s.wait_for_recorder_to_end()?;
    pause(seconds(0.5));
    let left = fs::read_dir(&s.settings.video_folder).map(|d| d.count()).unwrap_or(0);
    expect(left == 1, format!("{left} files are left, not only the first video"))
}

pub fn countdown(s: &mut Stage) -> Done {
    s.settings.recording.countdown = 3;
    begin(s)?;
    s.record(AREA)?;
    let start = Instant::now();
    s.wait_for_first_frame(14.0)?;
    // Where the system asks before each recording, the countdown begins once the user has answered, not while the question is open.
    let start = platform::desktop_answered().filter(|&answered| answered > start).unwrap_or(start);
    let waited = start.elapsed().as_secs_f32();
    expect((2.5..6.0).contains(&waited), format!("the first frame came after {waited:.1} s"))?;
    pause(seconds(1.0));
    let file = s.stop_recording()?;
    // The number was in the middle of it.
    video::read(&file, AREA)?.expect_scene(&[], LOSSY)?;
    // Stopped before it is over: then there is nothing to keep.
    s.record(AREA)?;
    pause(seconds(1.2));
    s.shortcut(s.settings.record_hotkey);
    s.wait_for_recorder_to_end()?;
    expect(s.videos().len() == 1, "stopping during the countdown left a video")
}

/// Records while the mouse stays in the area and does something.
fn film_with(s: &mut Stage, at: Point, act: impl FnOnce(&mut Stage) -> Done) -> Result<Video, String> {
    begin(s)?;
    s.begin_recording(AREA)?;
    let to = s.on_screen(Rect::at(at));
    s.move_mouse(Point::new(to.l, to.t))?;
    pause(seconds(0.5));
    act(s)?;
    pause(seconds(0.8));
    let file = s.stop_recording()?;
    video::read(&file, AREA)
}

const SPOT: Point = Point::new(400, 330);

pub fn pointer(s: &mut Stage) -> Done {
    s.settings.recording.pointer = true;
    let video = film_with(s, SPOT, |_| Ok(()))?;
    let place = Rect::from_size(SPOT.x - 4, SPOT.y - 4, 24, 32);
    let count = frames_with_other(&video, place);
    expect(count > 15, format!("the pointer is in {count} of {} frames", video.frames.len()))
}

pub fn clicks(s: &mut Stage) -> Done {
    (s.settings.recording.click_mark, s.settings.recording.click_sound) = (true, true);
    let video = film_with(s, SPOT, |s| {
        for _ in 0..2 {
            let at = platform::mouse();
            s.click(at)?;
            pause(seconds(0.7));
        }
        Ok(())
    })?;
    let place = Rect::from_size(SPOT.x - 50, SPOT.y - 50, 100, 100);
    let count = frames_with_other(&video, place);
    expect(count >= 6 && count < video.frames.len() * 9 / 10, format!("a ring is in {count} of {} frames", video.frames.len()))?;
    video.expect_scene(&[Rect::from_size(SPOT.x - 90, SPOT.y - 90, 180, 180)], LOSSY)?;
    let file = s.videos().pop().ok_or("there is no video")?;
    let loud = video::loudness(&file)?.ok_or("there is no sound")?;
    expect(loud > -45.0, format!("the clicks cannot be heard: {loud} dB"))
}

pub fn stamp(s: &mut Stage) -> Done {
    s.settings.recording.stamp = StampPlace::BottomRight;
    begin(s)?;
    let file = s.film(AREA, 1.5)?;
    let video = video::read(&file, AREA)?;
    let corner = Rect::new(middle(AREA).x, AREA.b - 80, AREA.r, AREA.b);
    video.expect_scene(&[corner], LOSSY)?;
    let count = frames_with_other(&video, corner);
    expect(count == video.frames.len(), format!("date and time are in {count} of {} frames", video.frames.len()))
}

pub fn watermark(s: &mut Stage) -> Done {
    (s.settings.watermark, s.settings.watermark_text) = (true, "© SnapLite 2026".into());
    begin(s)?;
    let file = s.film(AREA, 1.5)?;
    let video = video::read(&file, AREA)?;
    video.frames.iter().try_for_each(|frame| super::pictures::expect_watermark(frame, AREA, LOSSY))
}

/// Two seconds of 1000 Hz, not loud.
fn write_tone(file: &Path) -> Result<(), String> {
    const RATE: u32 = 48_000;
    let samples = (0..RATE * 2).map(|i| ((i as f32 / RATE as f32 * 1000.0 * std::f32::consts::TAU).sin() * 3000.0) as i16);
    let data: Vec<u8> = samples.flat_map(i16::to_le_bytes).collect();
    let mut wav = Vec::from(*b"RIFF");
    wav.extend((36 + data.len() as u32).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend((data.len() as u32).to_le_bytes());
    wav.extend(data);
    fs::write(file, wav).map_err(|e| e.to_string())
}

pub fn system_sound(s: &mut Stage) -> Done {
    s.settings.recording.system_sound = true;
    begin(s)?;
    let tone = s.folder.join("tone.wav");
    write_tone(&tone)?;
    s.begin_recording(AREA)?;
    let mut player = platform::play(&tone)?;
    let _ = player.wait();
    let file = s.stop_recording()?;
    let loud = video::loudness(&file)?.ok_or("there is no sound")?;
    // The tone itself has about -21 dB.
    expect((-35.0..-10.0).contains(&loud), format!("the tone has {loud} dB in the video"))?;
    video::read(&file, AREA)?.expect_scene(&[], LOSSY)
}

pub fn microphone(s: &mut Stage) -> Done {
    s.settings.recording.microphone = true;
    begin(s)?;
    let file = s.film(AREA, 2.0)?;
    let loud = video::loudness(&file)?.ok_or("there is no sound")?;
    expect(loud > -85.0, format!("the microphone recorded nothing: {loud} dB"))
}

pub fn pin_in_video(s: &mut Stage) -> Done {
    const PINNED: Rect = Rect::from_size(200, 300, 160, 120);
    const TO: Rect = Rect::from_size(500, 300, 160, 120);
    begin(s)?;
    s.capture(PINNED)?;
    s.key(Key::Char('P'), COMMAND)?;
    s.wait_until_overlay_closed()?;
    let pin = s.wait_for_window("the pin does not show")?;
    pause(seconds(0.7));
    s.drag(middle(pin), middle(s.on_screen(TO)))?;
    s.begin_recording(AREA)?;
    pause(seconds(1.5));
    let file = s.stop_recording()?;
    let video = video::read(&file, AREA)?;
    // Around it is its shadow.
    video.expect_scene(&[TO.inflate(70)], LOSSY)?;
    let count = frames_with_other(&video, TO.inflate(-10));
    expect(count == video.frames.len(), format!("the pin is in {count} of {} frames", video.frames.len()))
}

pub fn bar_over_video(s: &mut Stage) -> Done {
    begin(s)?;
    s.begin_recording(AREA)?;
    // The bar is dragged into the picture by its handle.
    let bar = s.recorder_bar()?;
    let handle = Point::new(bar.l + scaled(18.0, s.display.scale), middle(bar).y);
    let under = s.on_screen(Rect::from_size(60, 460, 10, 10));
    s.drag(handle, Point::new(under.l + 30, under.t + 40))?;
    let moved = s.recorder_bar()?;
    let area = s.on_screen(AREA);
    expect(moved.intersects(area) && moved != bar, "the bar cannot be dragged")?;
    pause(seconds(1.5));
    let file = s.stop_recording()?;
    // Whatever is under the bar is seen.
    video::read(&file, AREA)?.expect_scene(&[], LOSSY)
}

pub fn tray(s: &mut Stage) -> Done {
    begin(s)?;
    s.begin_recording(AREA)?;
    pause(seconds(1.0));
    // Asked anew each time: where Windows hides the icon behind an arrow, that is opened again for it.
    for _ in 0..2 {
        let icon = s.tray_icon()?;
        s.right_click(icon)?;
        s.choose_entry(entry::PAUSE)?;
        pause(seconds(1.2));
    }
    // While something is recorded, a click stops it.
    let icon = s.tray_icon()?;
    s.click_tray_icon(icon)?;
    let file = s.finished_video()?;
    let video = video::read(&file, AREA)?;
    let jumps = video.numbers.windows(2).filter(|n| n[1].abs_diff(n[0]) > 40).count();
    expect(jumps == 1, format!("{jumps} pauses are in the video, not one"))
}

pub fn show_in_folder(s: &mut Stage) -> Done {
    s.settings.show_video_in_folder = true;
    begin(s)?;
    // Files comes over whatever has the keyboard, as it should, but not over a window that stays on top on every desktop.
    platform::let_others_come_forward();
    s.film(AREA, 1.0)?;
    close_folder(&s.settings.video_folder)
}

/// Reads and closes a message that has come by itself. It does not take the keys away from what the user is typing into, so Enter would
/// go there. A shortcut of SnapLite brings it to the front.
fn close_message(s: &mut Stage, what_if_none: &str) -> Done {
    let dialog = s.wait_for_window(what_if_none)?;
    for shortcut in [s.settings.region_hotkey, s.settings.record_hotkey] {
        s.shortcut(shortcut);
        pause(seconds(1.0));
        expect(!s.is_overlay_open(), "an overlay opens over the message")?;
    }
    expect(s.windows().contains(&dialog), "the message is gone")?;
    s.key(Key::Enter, NONE)?;
    s.wait_for_no_window("Enter does not close the message")
}

pub fn killed(s: &mut Stage) -> Done {
    if cfg!(windows) {
        // A window on the whole screen is to Windows what a game or a presentation is: it holds notifications back, and SnapLite has
        // to tell in a dialog instead. That way the dialog is tried without a change to the settings of Windows.
        s.show_scene_at(s.display.bounds)?;
        s.start()?;
    } else {
        begin(s)?;
    }
    s.begin_recording(AREA)?;
    pause(seconds(3.0));
    platform::kill(s.recorder().ok_or("there is no recorder")?);
    let file = s.finished_video()?;
    let video = video::read(&file, AREA)?;
    expect(video.frames.len() >= 45, format!("only {} frames are left of 3 s", video.frames.len()))?;
    video.expect_scene(&[], LOSSY)?;
    expect(s.is_running(), "SnapLite ended too")?;
    // It says so there, as it should.
    let _ = fs::remove_file(platform::settings_file(&s.folder).with_file_name("error.log"));
    if let Some(why) = platform::missing(Feature::WarningWindow) {
        println!("      the message is not tried: {why}");
        pause(seconds(1.0));
        s.film(AREA, 1.0)?;
        return expect(s.videos().len() == 2, "nothing can be recorded afterwards");
    }
    // And it tells the user. An overlay would not hear of the mouse meanwhile, so there is none.
    let what = "it does not tell that the recording has ended";
    close_message(s, what)?;
    // And the next one works.
    s.film(AREA, 1.0)?;
    expect(s.videos().len() == 2, "nothing can be recorded afterwards")
}

/// Records the whole screen for as long as this lives.
struct OtherRecorder(Child);

impl OtherRecorder {
    fn start(s: &Stage) -> Result<Self, String> {
        let other = Self(platform::record_beside(&s.folder.join("other.mov"))?);
        pause(seconds(2.5));
        Ok(other)
    }
}

impl Drop for OtherRecorder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// macOS may give the encoder to one of them alone.
pub fn other_recorder(s: &mut Stage) -> Done {
    begin(s)?;
    let other = OtherRecorder::start(s)?;
    let file = s.film(AREA, 3.0)?;
    let video = video::read(&file, AREA)?;
    let different = 1 + video.numbers.windows(2).filter(|n| n[1] > n[0]).count();
    expect(different >= 60, format!("only {different} different frames in 3 s beside another recorder"))?;
    video.expect_scene(&[], LOSSY)?;
    drop(other);

    // One that begins later may take the encoder away. SnapLite either goes on or says why it stops; it never hangs.
    s.begin_recording(AREA)?;
    pause(seconds(2.0));
    let other = OtherRecorder::start(s)?;
    let begin = Instant::now();
    while s.recorder().is_some() && begin.elapsed() < seconds(12.0) {
        pause(seconds(0.2));
    }
    let went_on = s.recorder().is_some();
    println!("      with another one that began later, {}", if went_on { "it went on" } else { "it stopped by itself" });
    let file = if went_on { s.stop_recording()? } else { s.finished_video()? };
    drop(other);
    let video = video::read(&file, AREA)?;
    let different = 1 + video.numbers.windows(2).filter(|n| n[1] > n[0]).count();
    // Of the 2 s before, or of all the time.
    let least = if went_on { 200 } else { 45 };
    expect(different >= least, format!("only {different} different frames"))?;
    video.expect_scene(&[], LOSSY)?;
    if !went_on {
        close_message(s, "it does not tell why it has stopped")?;
    }

    // Stopping works at once, also while the encoder has something left that it does not give back.
    s.begin_recording(AREA)?;
    pause(seconds(1.0));
    let other = OtherRecorder::start(s)?;
    let begin = Instant::now();
    s.stop_recording()?;
    let time = begin.elapsed().as_secs_f32();
    println!("      stopping took {time:.1} s");
    expect(time < 4.0, format!("stopping took {time:.1} s"))?;
    drop(other);
    pause(seconds(1.0));
    if !s.windows().is_empty() {
        close_message(s, "the message is gone")?;
    }
    s.film(AREA, 1.0)?;
    expect(s.videos().len() == 4, "nothing can be recorded afterwards")
}

pub fn exit(s: &mut Stage) -> Done {
    begin(s)?;
    s.begin_recording(AREA)?;
    pause(seconds(2.0));
    s.quit()?;
    pause(seconds(1.0));
    let file = s.videos().pop().ok_or("there is no video")?;
    let video = video::read(&file, AREA)?;
    video.expect_motion(30, 2.2)?;
    video.expect_scene(&[], LOSSY)
}
