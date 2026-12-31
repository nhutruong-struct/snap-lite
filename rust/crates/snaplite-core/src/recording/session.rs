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

/// What the encoder is up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncoderState {
    /// It takes the next picture.
    Ready,
    /// It has to finish something first.
    Busy,
    /// It has taken pictures and given next to nothing back since it was opened.
    Silent,
    /// It has given back next to nothing for a while.
    Stuck,
}

/// Notices when the encoder of the computer stops working for SnapLite, because another program that records has it for itself. An
/// encoder that is only slow gives back many more pictures than that.
#[derive(Clone, Copy, Debug, Default)]
pub struct EncoderWatch {
    /// Since when it has been full most of the time, and how many pictures it had given back by then.
    trouble: Option<(i64, usize)>,
    last_full: i64,
}

impl EncoderWatch {
    /// The first pictures take a tenth of a second. The video stands still for as long as this.
    const SILENT: i64 = SECOND / 2;
    const STUCK: i64 = SECOND * 5;
    /// With this many pictures in that time, it is not stuck.
    const FEW: usize = 10;
    /// With this many since it was opened, it works. Some give a first one at once and then one a second.
    pub const PROVEN: usize = 8;
    /// After so long with room for another picture, all is well again.
    const RECOVERED: i64 = SECOND / 2;

    /// `came_out` is how many pictures it has given back so far.
    pub fn look(&mut self, now: i64, is_full: bool, came_out: usize) -> EncoderState {
        if !is_full {
            if now - self.last_full > Self::RECOVERED {
                self.trouble = None;
            }
            return EncoderState::Ready;
        }
        self.last_full = now;
        let trouble = self.trouble.get_or_insert((now, came_out));
        if came_out - trouble.1 >= Self::FEW {
            *trouble = (now, came_out);
        }
        let waited = now - trouble.0;
        if waited >= Self::STUCK {
            EncoderState::Stuck
        } else if waited >= Self::SILENT && came_out < Self::PROVEN {
            EncoderState::Silent
        } else {
            EncoderState::Busy
        }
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
    fn an_encoder_that_gives_nothing_back_is_noticed() {
        use EncoderState::*;
        let at = |tenths: i64| 7 * SECOND + tenths * SECOND / 10;
        // From the start: soon, because everything can still be encoded in another way.
        let mut watch = EncoderWatch::default();
        assert_eq!(watch.look(at(0), false, 0), Ready);
        assert_eq!(watch.look(at(1), true, 0), Busy);
        assert_eq!(watch.look(at(5), true, 0), Busy);
        assert_eq!(watch.look(at(6), true, 0), Silent);
        assert_eq!(watch.look(at(51), true, 0), Stuck);
        // One picture at once and room for the next, then nothing for a second: no better.
        let mut watch = EncoderWatch::default();
        assert_eq!(watch.look(at(0), true, 0), Busy);
        assert_eq!(watch.look(at(2), false, 1), Ready);
        assert_eq!(watch.look(at(3), true, 1), Busy);
        assert_eq!(watch.look(at(6), true, 1), Silent);
        // Later: only after a while.
        let mut watch = EncoderWatch::default();
        assert_eq!(watch.look(at(0), true, 80), Busy);
        assert_eq!(watch.look(at(49), true, 80), Busy);
        assert_eq!(watch.look(at(50), true, 80), Stuck);
    }

    /// Looks every tenth of a second. The encoder is full but for the moment after each picture that it gives back.
    fn is_stuck_with_a_picture_every(tenths: i64) -> bool {
        let mut watch = EncoderWatch::default();
        (0..300).any(|i| watch.look(i * SECOND / 10, i % tenths != 0, 80 + (i / tenths) as usize) == EncoderState::Stuck)
    }

    #[test]
    fn an_encoder_with_a_picture_a_second_is_as_good_as_stuck_and_a_slow_one_is_not() {
        assert!(is_stuck_with_a_picture_every(10));
        assert!(!is_stuck_with_a_picture_every(4));
        assert!(!is_stuck_with_a_picture_every(2));
    }

    #[test]
    fn an_encoder_that_works_again_or_waited_in_a_pause_is_not_stuck() {
        let mut watch = EncoderWatch::default();
        assert_eq!(watch.look(0, true, 80), EncoderState::Busy);
        // A pause of a minute, in which the encoder has finished what it had.
        assert_eq!(watch.look(60 * SECOND, false, 84), EncoderState::Ready);
        assert_eq!(watch.look(60 * SECOND + 1, true, 84), EncoderState::Busy);
    }

    #[test]
    fn a_recording_that_ends_before_its_first_frame_is_not_called_saved() {
        assert_eq!(RecordingEnd::Saved.without_a_frame(), RecordingEnd::NothingRecorded);
        assert_eq!(RecordingEnd::DisplayChanged.without_a_frame(), RecordingEnd::NothingRecorded);
        assert_eq!(RecordingEnd::DiskFull.without_a_frame(), RecordingEnd::DiskFull);
    }
}
