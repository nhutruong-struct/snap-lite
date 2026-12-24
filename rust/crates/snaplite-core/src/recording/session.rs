//! The rules of one recording that no system has a part in: when the first frame may be taken, and how it has ended when
//! something went wrong.

use super::clock::SECOND;
use super::plan::RecordingEnd;

/// Below this much free space the recording stops, so that the end of the file can still be written.
pub const MIN_FREE_BYTES: u64 = 200 << 20;

/// The wait for the end of the countdown, during which pictures are taken already. Without one, the compositor gets a
/// moment from when the area was sent, so that the overlay, which closed then, is not in the first frame. The first
/// picture may take longer; time starts with it.
#[derive(Clone, Copy, Debug)]
pub struct FirstFrame {
    settled: i64,
    until: i64,
}

impl FirstFrame {
    /// All three are moments; `starts_at` is when the countdown ends.
    pub fn new(now: i64, chosen_at: i64, starts_at: i64) -> Self {
        let settled = (chosen_at + SECOND * 15 / 100).max(starts_at);
        Self { settled, until: now.max(settled) + SECOND * 2 }
    }

    /// Whether to stop waiting. Without a picture by now, the screen cannot be read.
    pub fn is_over(&self, now: i64, has_picture: bool, lost: bool) -> bool {
        lost || now >= self.until || (has_picture && now >= self.settled)
    }
}

impl RecordingEnd {
    /// How a recording ends that was stopped or broke off before its first frame: its file is of no use.
    pub fn without_a_frame(self) -> Self {
        if matches!(self, Self::Saved | Self::DisplayChanged) { Self::NothingRecorded } else { self }
    }

    /// How a recording ends that an error stopped.
    pub fn after_error(disk_full: bool, had_first_frame: bool) -> Self {
        if disk_full {
            Self::DiskFull
        } else if had_first_frame {
            Self::CutShort
        } else {
            Self::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_frame_waits_for_the_countdown_and_the_compositor() {
        let soon = FirstFrame::new(10 * SECOND, 10 * SECOND, 0);
        assert!(!soon.is_over(10 * SECOND, true, false));
        assert!(soon.is_over(10 * SECOND + SECOND * 15 / 100, true, false));
        assert!(!soon.is_over(11 * SECOND, false, false));
        assert!(soon.is_over(13 * SECOND, false, false));
        let counted = FirstFrame::new(10 * SECOND, 10 * SECOND, 13 * SECOND);
        assert!(!counted.is_over(12 * SECOND, true, false));
        assert!(counted.is_over(12 * SECOND, false, true));
        assert!(counted.is_over(13 * SECOND, true, false));
    }

    #[test]
    fn a_recording_that_ends_before_its_first_frame_is_not_called_saved() {
        assert_eq!(RecordingEnd::Saved.without_a_frame(), RecordingEnd::NothingRecorded);
        assert_eq!(RecordingEnd::DisplayChanged.without_a_frame(), RecordingEnd::NothingRecorded);
        assert_eq!(RecordingEnd::DiskFull.without_a_frame(), RecordingEnd::DiskFull);
    }
}
