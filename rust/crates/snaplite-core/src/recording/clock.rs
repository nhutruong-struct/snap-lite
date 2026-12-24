//! The time of the video: starts with the first frame and stands still during pauses. Picture and sound both ask it where
//! something belongs, so a pause takes the same piece out of both. It remembers every pause, because sound arrives a little
//! after it was recorded. All times are in 100 ns units; moments are those of the monotonic clock that stamps the sound.

use std::sync::{Mutex, MutexGuard, PoisonError};

pub const SECOND: i64 = 10_000_000;

/// Shared by the threads for picture and sound.
pub struct RecordingClock {
    start: i64,
    /// In order; the last one ends at `i64::MAX` while the recording is paused.
    pauses: Mutex<Vec<(i64, i64)>>,
}

fn is_open(pauses: &[(i64, i64)]) -> bool {
    pauses.last().is_some_and(|&(_, to)| to == i64::MAX)
}

impl RecordingClock {
    pub fn new(start: i64) -> Self {
        Self { start, pauses: Mutex::default() }
    }

    fn pauses(&self) -> MutexGuard<'_, Vec<(i64, i64)>> {
        self.pauses.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_paused(&self) -> bool {
        is_open(&self.pauses())
    }

    pub fn pause(&self, moment: i64) {
        let mut pauses = self.pauses();
        if !is_open(&pauses) {
            pauses.push((moment, i64::MAX));
        }
    }

    pub fn resume(&self, moment: i64) {
        let mut pauses = self.pauses();
        if is_open(&pauses)
            && let Some(last) = pauses.last_mut()
        {
            last.1 = moment;
        }
    }

    /// The time of the video at a moment; negative before the first frame.
    pub fn time_at(&self, moment: i64) -> i64 {
        let mut time = moment - self.start;
        for &(from, to) in self.pauses().iter() {
            if moment <= from {
                break;
            }
            time -= moment.min(to) - from;
        }
        time
    }

    /// Whether a moment lies in a pause, so that what happened then is not part of the video.
    pub fn was_paused_at(&self, moment: i64) -> bool {
        self.pauses().iter().any(|&(from, to)| moment >= from && moment < to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::mixer::{self, AudioMixer};
    use crate::recording::plan::FrameClock;

    #[test]
    fn time_stands_still_during_pauses_and_goes_on_where_it_stopped() {
        let clock = RecordingClock::new(100 * SECOND);
        assert_eq!(clock.time_at(99 * SECOND), -SECOND);
        assert_eq!(clock.time_at(105 * SECOND), 5 * SECOND);
        clock.pause(110 * SECOND);
        assert!(clock.is_paused());
        assert_eq!(clock.time_at(130 * SECOND), 10 * SECOND);
        clock.resume(140 * SECOND);
        assert!(!clock.is_paused());
        assert_eq!(clock.time_at(142 * SECOND), 12 * SECOND);
        clock.pause(150 * SECOND);
        clock.resume(151 * SECOND);
        assert_eq!(clock.time_at(152 * SECOND), 21 * SECOND);
        // Sound that arrives late is still placed by the pauses there were when it was recorded.
        assert_eq!(clock.time_at(109 * SECOND), 9 * SECOND);
        assert_eq!(clock.time_at(141 * SECOND), 11 * SECOND);
        let paused = [109, 110, 139, 140, 150, 151].map(|t| clock.was_paused_at(t * SECOND));
        assert_eq!(paused, [false, true, true, false, true, false]);
    }

    #[test]
    fn pausing_twice_or_going_on_without_a_pause_changes_nothing() {
        let clock = RecordingClock::new(0);
        clock.resume(SECOND);
        clock.pause(2 * SECOND);
        clock.pause(3 * SECOND);
        clock.resume(5 * SECOND);
        assert_eq!(clock.time_at(6 * SECOND), 3 * SECOND);
    }

    #[test]
    fn no_frame_is_skipped_or_repeated_across_a_pause() {
        let clock = RecordingClock::new(0);
        let mut slots = FrameClock::new(30);
        let mut filled = Vec::new();
        // Asked every millisecond: 1 s of video, a pause of 7 s, 1 s of video.
        for ms in 0..9000 {
            if ms == 1000 {
                clock.pause(ms * 10_000);
            }
            if ms == 8000 {
                clock.resume(ms * 10_000);
            }
            let time = clock.time_at(ms * 10_000);
            if slots.wait(time) == 0 {
                filled.push(slots.take(time).0);
            }
        }
        assert_eq!(filled, (0..60).collect::<Vec<i64>>());
        assert_eq!(slots.skipped(), 0);
    }

    #[test]
    fn sound_goes_on_right_where_it_was_cut() {
        let clock = RecordingClock::new(0);
        let mut mixer = AudioMixer::new(1);
        clock.pause(SECOND);
        clock.resume(11 * SECOND);
        // Packets of 10 ms with a constant level, louder after the pause.
        for at in (0..12 * SECOND).step_by((SECOND / 100) as usize) {
            if !clock.was_paused_at(at) {
                let level = if at < 5 * SECOND { 0.25 } else { 0.5 };
                mixer.add(0, mixer::frame_at(clock.time_at(at)), &[level; 960]);
            }
        }
        let rate = mixer::RATE as usize;
        let mut output = vec![0; 2 * rate * mixer::CHANNELS];
        assert_eq!(mixer.take(mixer::frame_at(clock.time_at(12 * SECOND)), &mut output), 2 * rate);
        assert_eq!(output[(rate - 1) * 2], 8192);
        assert_eq!(output[rate * 2], 16384);
        assert!(!output.contains(&0));
        assert_eq!(mixer.dropped(), 0);
    }
}
