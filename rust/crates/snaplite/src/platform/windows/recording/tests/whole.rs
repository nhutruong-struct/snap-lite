//! Whole recordings of a corner of the real screen, without the window of the recorder, and the thread for the sound.

use std::fs;
use std::hint;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use snaplite_core::corners::Corners;
use snaplite_core::geometry::Rect;
use snaplite_core::recording::clock::{RecordingClock, SECOND};
use snaplite_core::recording::flow::RecordingRequest;
use snaplite_core::recording::mixer::{self, CHANNELS, RATE};
use snaplite_core::recording::plan::{RecordingEnd, RecordingIssues};
use snaplite_core::recording::setup::RecordingSetup;
use snaplite_core::stamp::StampPlace;
use windows::Win32::Foundation::ERROR_DISK_FULL;

use super::super::super::now;
use super::super::super::text::install_for_tests;
use super::super::audio::AudioCapture;
use super::super::clicks::MouseClicks;
use super::super::session::{Event, RecordingSession};
use super::*;

const PATIENCE: Duration = Duration::from_secs(60);

fn setup(gif: bool) -> RecordingSetup {
    RecordingSetup {
        countdown: 0,
        system_sound: false,
        click_mark: true,
        click_sound: true,
        gif,
        stamp: StampPlace::TopRight,
        ..Default::default()
    }
}

fn record(
    path: PathBuf,
    gif: bool,
    min_free: u64,
    finish: impl FnOnce(&RecordingSession),
) -> (RecordingSession, Result<Event, RecvTimeoutError>) {
    install_for_tests();
    let (tell, heard) = mpsc::channel();
    let session = RecordingSession::new(setup(gif), min_free, move |event| _ = tell.send(event)).unwrap();
    let area = Rect::new(0, 0, 320, 240);
    let corners = Corners::round(area, 8.0);
    session.begin(RecordingRequest { area, setup: setup(gif), corners, watermark: String::new(), path }, 0);
    let first = heard.recv_timeout(PATIENCE);
    if first == Ok(Event::Started) {
        thread::sleep(Duration::from_millis(500));
        finish(&session);
    }
    session.stop();
    assert!(session.wait(30_000));
    (session, first)
}

#[test]
fn a_video_is_recorded_from_the_screen() {
    let folder = Folder::new();
    let path = folder.file("new folder\\video.mp4");
    let (session, first) = record(path.clone(), false, 0, |s| {
        // A pause is not in the video.
        assert!(s.toggle_pause() && s.is_paused());
        let elapsed = s.elapsed().unwrap();
        thread::sleep(Duration::from_millis(800));
        assert_eq!(s.elapsed(), Some(elapsed));
        assert!(s.toggle_pause() && !s.is_paused());
        thread::sleep(Duration::from_millis(300));
    });
    assert_eq!((first, session.end()), (Ok(Event::Started), RecordingEnd::Saved));
    assert_eq!(session.issues(), RecordingIssues::NONE);
    start_media_foundation();
    let info = Info::read(&path);
    assert!((5_000_000..15_000_000).contains(&info.video.end), "{}", info.video.end);
    // The sound of the clicks is a track of its own, as long as the picture.
    let sound = info.sound.unwrap();
    assert!((sound.end - info.video.end).abs() < 1_000_000, "{} of {}", sound.end, info.video.end);
}

#[test]
fn a_gif_is_recorded_from_the_screen() {
    let folder = Folder::new();
    let path = folder.file("picture.gif");
    let (session, _) = record(path.clone(), true, 0, RecordingSession::stop);
    assert_eq!(session.end(), RecordingEnd::Saved);
    let gif = fs::read(path).unwrap();
    assert_eq!((&gif[..6], &gif[6..10], gif.last()), (&b"GIF89a"[..], &[64, 1, 240, 0][..], Some(&0x3B)));
}

#[test]
fn a_discarded_recording_leaves_no_file() {
    for gif in [false, true] {
        let folder = Folder::new();
        let (session, first) = record(folder.file("discarded"), gif, 0, RecordingSession::discard);
        assert_eq!((first, session.end()), (Ok(Event::Started), RecordingEnd::NothingRecorded));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    }
}

#[test]
fn a_full_disk_is_said_before_anything_is_written() {
    let folder = Folder::new();
    let (session, first) = record(folder.file("full.mp4"), false, u64::MAX - 1, |_| {});
    assert_eq!((first, session.end()), (Ok(Event::Ended), RecordingEnd::DiskFull));
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
}

#[test]
fn a_recording_stopped_before_it_begins_leaves_nothing() {
    let session = RecordingSession::new(setup(false), 0, |_| {}).unwrap();
    session.stop();
    assert!(session.wait(30_000));
    assert_eq!((session.end(), session.elapsed(), session.toggle_pause()), (RecordingEnd::NothingRecorded, None, false));
}

/// The user stops, or the display changes, just as the countdown ends. The file without a frame is deleted, so nobody must be told
/// that it was saved.
#[test]
fn a_recording_that_ends_around_its_first_frame_is_not_called_saved() {
    install_for_tests();
    for round in 0..12 {
        let folder = Folder::new();
        let path = folder.file("around.gif");
        let session = RecordingSession::new(setup(true), 0, |_| {}).unwrap();
        session.begin(
            RecordingRequest {
                area: Rect::new(0, 0, 64, 64),
                setup: setup(true),
                corners: Corners::default(),
                watermark: String::new(),
                path: path.clone(),
            },
            0,
        );
        let until = Instant::now() + PATIENCE;
        while !path.exists() && Instant::now() < until {
            hint::spin_loop();
        }
        // The first frame comes about then.
        thread::sleep(Duration::from_millis(round * 8));
        if round % 2 == 0 {
            session.stop()
        } else {
            session.stop_because(RecordingEnd::DisplayChanged)
        }
        assert!(session.wait(30_000));
        assert_eq!(path.exists(), matches!(session.end(), RecordingEnd::Saved | RecordingEnd::DisplayChanged), "{:?}", session.end());
    }
}

/// With nothing but the clicks of the mouse to record: that needs no sound device.
fn clicks() -> AudioCapture {
    let mut sound = AudioCapture::new(false, false);
    sound.clicks = Some(MouseClicks::new(Rect::new(0, 0, 1, 1)));
    sound
}

#[test]
fn sound_is_written_without_gaps_up_to_the_end_of_the_video() {
    let (mut sound, written) = (clicks(), Arc::new(Mutex::new(Vec::new())));
    let its = written.clone();
    let write = move |samples: &[i16], time| {
        its.lock().unwrap().push((time, samples.len() / CHANNELS));
        Ok(())
    };
    sound.start(Arc::new(RecordingClock::new(now())), Box::new(write));
    thread::sleep(Duration::from_millis(400));
    sound.finish(SECOND);
    let mut frames = 0;
    for &(time, count) in written.lock().unwrap().iter() {
        assert_eq!(time, mixer::time_of(frames));
        frames += count as i64;
    }
    assert_eq!((frames, sound.issues()), (RATE, RecordingIssues::NONE));
}

/// What comes after the sound is the end of the video file, which must be written in any case.
#[test]
fn sound_that_cannot_be_written_is_reported_and_does_not_stop_the_end_of_the_video() {
    let mut sound = clicks();
    sound.start(Arc::new(RecordingClock::new(now())), Box::new(|_, _| Err(ERROR_DISK_FULL.to_hresult().into())));
    sound.finish(SECOND);
    assert_eq!(sound.issues(), RecordingIssues::AUDIO_FAILED);
}
