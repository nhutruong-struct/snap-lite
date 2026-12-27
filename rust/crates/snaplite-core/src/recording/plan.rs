//! What is recorded, at which size, and when which frame is due; and how a recording ends.

use std::ops::{BitOr, BitOrAssign};

use crate::geometry::{Point, Rect};
use crate::strings;

pub const MAX_WIDTH: i32 = 4096;
pub const MAX_HEIGHT: i32 = 2304;
pub const FULL_WIDTH: i32 = 1920;
pub const FULL_HEIGHT: i32 = 1080;
pub const MIN_SIZE: i32 = 32;

/// The part of the screen that is recorded and the size of the video. H.264 with 4:2:0 colour needs even sizes, and
/// encoders accept at most 4096×2304 (level 5.1): larger areas are reduced to fit. Areas smaller than Full HD are
/// enlarged to it by whole numbers, each pixel becoming 2×2, 3×3 and so on: a player that fills the screen then has
/// little left to blur, and colours, of which H.264 keeps one for every 2×2 pixels, stay as sharp as the screen's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoPlan {
    pub source: Rect,
    pub width: i32,
    pub height: i32,
}

impl VideoPlan {
    /// `area` is what the user chose, in screen pixels; `bounds` the monitor it is on. A tiny area grows inside it to the
    /// smallest size encoders accept.
    pub fn new(area: Rect, bounds: Rect) -> Self {
        let mut area = area.intersect(bounds);
        if area.width() < MIN_SIZE || area.height() < MIN_SIZE {
            let w = area.width().max(MIN_SIZE).min(bounds.width());
            let h = area.height().max(MIN_SIZE).min(bounds.height());
            area = Rect::in_middle(area, bounds, w, h);
        }
        let source = Rect::from_size(area.l, area.t, area.width() & !1, area.height() & !1);
        let (width, height) = (source.width(), source.height());
        if width > MAX_WIDTH || height > MAX_HEIGHT {
            return Self::reduced(source, MAX_WIDTH, MAX_HEIGHT);
        }
        // One side at least is Full HD.
        let full = ((FULL_WIDTH + width - 1) / width.max(1)).min((FULL_HEIGHT + height - 1) / height.max(1));
        let times = full.min((MAX_WIDTH / width.max(1)).min(MAX_HEIGHT / height.max(1))).max(1);
        Self { source, width: width * times, height: height * times }
    }

    fn reduced(source: Rect, max_width: i32, max_height: i32) -> Self {
        let (width, height) = (source.width() as i64, source.height() as i64);
        let wide = width * max_height as i64 > height * max_width as i64;
        Self {
            source,
            width: if wide { max_width } else { ((width * max_height as i64 / height) as i32 & !1).max(MIN_SIZE) },
            height: if wide { ((height * max_width as i64 / width) as i32 & !1).max(MIN_SIZE) } else { max_height },
        }
    }

    pub fn is_enlarged(&self) -> bool {
        self.width > self.source.width()
    }

    pub fn is_reduced(&self) -> bool {
        self.width < self.source.width() || self.height < self.source.height()
    }

    /// How often the area can be halved without getting smaller than the video.
    pub fn halvings(&self) -> i32 {
        let mut n = 0;
        while n < 30 && self.source.width() >> (n + 1) >= self.width && self.source.height() >> (n + 1) >= self.height {
            n += 1;
        }
        n
    }

    /// The same without enlarging, for encoders to which every pixel is work for the processor.
    pub fn not_enlarged(self) -> Self {
        if self.is_enlarged() { Self { width: self.source.width(), height: self.source.height(), ..self } } else { self }
    }

    /// For a GIF: as on the screen, or reduced to Full HD, beyond which such files become too large to send.
    pub fn for_gif(self) -> Self {
        if self.source.width() > FULL_WIDTH || self.source.height() > FULL_HEIGHT {
            Self::reduced(self.source, FULL_WIDTH, FULL_HEIGHT)
        } else {
            self.not_enlarged()
        }
    }
}

/// The part of the area a monitor shows, as a box in that monitor's picture and the place it goes in the area; `None` if
/// the monitor shows none of it.
pub fn monitor_part(area: Rect, monitor: Rect) -> Option<(Rect, Point)> {
    let part = area.intersect(monitor);
    (!part.is_empty()).then(|| (part.offset(-monitor.l, -monitor.t), Point::new(part.l - area.l, part.t - area.t)))
}

/// Bits per second for encoders that cannot keep a constant quality: 0.2 bit per pixel and frame, so that text is sharp
/// again soon after the screen changed.
pub fn bitrate(width: i32, height: i32, fps: i32) -> u32 {
    (width as i64 * height as i64 * fps as i64 / 5).clamp(2_000_000, 80_000_000) as u32
}

/// Gives each frame its slot on a constant frame rate. Times are in 100 ns units since the recording started.
/// Slots that are late are made up for. When there are many, the frames before those left out stay for longer, so that
/// what follows is in its place: a file with a hole in it would play everything after the hole too early.
#[derive(Clone, Debug)]
pub struct FrameClock {
    fps: i32,
    late: i32,
    next: i64,
    skipped: i64,
}

impl FrameClock {
    pub fn new(fps: i32) -> Self {
        Self { fps, late: 0, next: 0, skipped: 0 }
    }

    pub fn fps(&self) -> i32 {
        self.fps
    }

    /// The next slot to fill.
    pub fn next_slot(&self) -> i64 {
        self.next
    }

    /// How many slots got no frame of their own.
    pub fn skipped(&self) -> i64 {
        self.skipped
    }

    pub fn time_of(&self, slot: i64) -> i64 {
        slot * 10_000_000 / self.fps as i64
    }

    /// `slots` is how many slots a frame stays.
    pub fn duration_of(&self, slot: i64, slots: i32) -> i64 {
        self.time_of(slot + slots as i64) - self.time_of(slot)
    }

    fn due(&self, elapsed: i64) -> i64 {
        elapsed * self.fps as i64 / 10_000_000
    }

    /// How long it is until the next slot is due; zero when it is.
    pub fn wait(&self, elapsed: i64) -> i64 {
        if self.due(elapsed) >= self.next { 0 } else { self.time_of(self.next) - elapsed }
    }

    /// The slot to fill now that one is due, and how many slots its frame stays. A few late ones are all filled. Of
    /// more, every other one is, and fewer still when that does not help for a while, because the encoder is too slow
    /// for all of them. After seconds without a single frame, one stays for all that time.
    pub fn take(&mut self, elapsed: i64) -> (i64, i32) {
        let slot = self.next;
        let behind = self.due(elapsed) - slot;
        // How many slots late the clock may be and still fill them all, and still fill some of them.
        let (few, many) = ((self.fps / 10).max(1) as i64, self.fps as i64 * 2);
        let mut slots = 1;
        if behind <= few {
            self.late = 0;
        } else {
            let most = if behind > many {
                behind
            } else {
                let step = 2 + self.late / (1 + self.fps / 2);
                self.late += 1;
                step as i64
            };
            slots = behind.min(most) as i32;
        }
        self.next += slots as i64;
        self.skipped += slots as i64 - 1;
        (slot, slots)
    }
}

/// How a recording ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordingEnd {
    Saved,
    DisplayChanged,
    DiskFull,
    Failed,
    NothingRecorded,
    /// An error stopped it after frames were written, which are in the file.
    CutShort,
    /// Windows has no Media Foundation (N editions without the Media Feature Pack), so nothing can be recorded.
    NoMediaFoundation,
    /// Another program that records has the encoder of the computer for itself. What was encoded before is in the file.
    EncoderBusy,
}

impl RecordingEnd {
    /// In the order of their numbers.
    pub const ALL: [Self; 8] = [
        Self::Saved,
        Self::DisplayChanged,
        Self::DiskFull,
        Self::Failed,
        Self::NothingRecorded,
        Self::CutShort,
        Self::NoMediaFoundation,
        Self::EncoderBusy,
    ];
}

/// What the user is told about a recording that goes ahead anyway: sound that could not be recorded, a smaller video.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecordingIssues(u8);

impl RecordingIssues {
    pub const NONE: Self = Self(0);
    pub const NO_SPEAKERS: Self = Self(1);
    pub const NO_MICROPHONE: Self = Self(2);
    pub const MICROPHONE_BLOCKED: Self = Self(4);
    pub const AUDIO_FAILED: Self = Self(8);
    pub const REDUCED: Self = Self(16);

    /// To send them to another process, which makes them out of the number again.
    pub fn bits(self) -> u8 {
        self.0
    }

    pub fn from_bits(bits: u8) -> Self {
        Self(bits)
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Each problem with its name on the bar and its sentence in the notification.
    fn texts(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        [
            (Self::NO_SPEAKERS, strings::no_speakers(), strings::no_speakers_text()),
            (Self::NO_MICROPHONE, strings::no_microphone(), strings::no_microphone_text()),
            (Self::MICROPHONE_BLOCKED, strings::microphone_blocked(), strings::microphone_blocked_text()),
            (Self::AUDIO_FAILED, strings::audio_failed(), strings::audio_failed_text()),
            (Self::REDUCED, strings::reduced(), strings::reduced_text()),
        ]
        .into_iter()
        .filter(move |&(issue, ..)| self.contains(issue))
        .map(|(_, short, long)| (short, long))
    }

    /// For the recording bar, or `None` when all is well.
    pub fn short_text(self) -> Option<String> {
        (!self.is_empty()).then(|| self.texts().map(|t| t.0).collect::<Vec<_>>().join(", "))
    }

    /// For the notification at the end, one line per problem.
    pub fn long_text(self) -> String {
        self.texts().map(|t| t.1).collect::<Vec<_>>().join("\n")
    }
}

impl BitOr for RecordingIssues {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for RecordingIssues {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: Rect = Rect::new(0, 0, 5120, 2880);

    fn size(p: VideoPlan) -> (i32, i32) {
        (p.width, p.height)
    }

    #[test]
    fn an_area_across_two_monitors_is_put_together_from_both() {
        // A 1920×1080 monitor left of the primary 2560×1440 one, and an area across the edge between them.
        let (left, primary) = (Rect::new(-1920, 0, 0, 1080), Rect::new(0, 0, 2560, 1440));
        let plan = VideoPlan::new(Rect::new(-1000, 200, 1000, 1400), left.union(primary));
        assert_eq!(size(plan), (2000, 1200));
        assert!(!(plan.is_enlarged() || plan.is_reduced()));

        assert_eq!(monitor_part(plan.source, left), Some((Rect::new(920, 200, 1920, 1080), Point::new(0, 0))));
        assert_eq!(monitor_part(plan.source, primary), Some((Rect::new(0, 200, 1000, 1400), Point::new(1000, 0))));
        assert_eq!(monitor_part(plan.source, Rect::new(2560, 0, 4480, 1080)), None);
    }

    #[test]
    fn all_monitors_together_are_reduced_when_too_large_and_the_user_is_told() {
        let all = Rect::new(-1920, 0, 5120, 2880);
        let plan = VideoPlan::new(all, all);
        assert_eq!((plan.width, plan.height, plan.halvings()), (4096, 1674, 0));
        assert!(plan.is_reduced());
        assert!(RecordingIssues::REDUCED.short_text().is_some_and(|t| t.contains(strings::reduced())));
    }

    #[test]
    fn odd_sizes_lose_their_last_column_and_row() {
        let plan = VideoPlan::new(Rect::new(101, 50, 101 + 641, 50 + 361), MONITOR);
        assert_eq!(plan.source, Rect::from_size(101, 50, 640, 360));
    }

    #[test]
    fn areas_too_large_for_h264_are_reduced_no_more_than_needed() {
        let plan = VideoPlan::new(Rect::new(0, 0, 5120, 2626), MONITOR);
        assert_eq!((plan.width, plan.height, plan.halvings()), (4096, 2100, 0));
        assert_eq!(plan.source, Rect::new(0, 0, 5120, 2626));
        let tall = VideoPlan::new(Rect::new(0, 0, 1440, 2560), Rect::new(0, 0, 1440, 2560));
        assert_eq!(size(tall), (1296, 2304));
        // Three 4K monitors side by side: blending 2×2 pixels is not enough, so the area is halved first.
        let row = Rect::new(0, 0, 11520, 2160);
        let plan = VideoPlan::new(row, row);
        assert_eq!((plan.width, plan.height, plan.halvings()), (4096, 768, 1));
        let largest = VideoPlan::new(Rect::new(0, 0, 4096, 2304), MONITOR);
        assert_eq!((largest.width, largest.height, largest.is_reduced()), (4096, 2304, false));
    }

    #[test]
    fn small_areas_are_enlarged_to_full_hd_by_whole_numbers() {
        for (width, height, video_width, video_height) in [
            (640, 360, 1920, 1080),
            (1280, 720, 2560, 1440),
            (800, 600, 1600, 1200),
            (1920, 1080, 1920, 1080),
            (2444, 1398, 2444, 1398),
            (300, 1100, 300, 1100), // tall enough already
            (1900, 100, 3800, 200),
            (100, 1000, 200, 2000),
        ] {
            let plan = VideoPlan::new(Rect::new(0, 0, width, height), MONITOR);
            assert_eq!(size(plan), (video_width, video_height), "{width}×{height}");
            assert_eq!(size(plan.not_enlarged()), (width, height));
        }
    }

    #[test]
    fn tiny_areas_grow_inside_the_monitor() {
        let plan = VideoPlan::new(Rect::new(5110, 10, 5115, 13), MONITOR);
        assert_eq!((plan.source.width(), plan.source.height()), (32, 32));
        assert!(MONITOR.contains_rect(plan.source));
        assert_eq!(VideoPlan::new(Rect::new(-100, 10, 50, 50), MONITOR).source, Rect::new(0, 10, 50, 50));
    }

    #[test]
    fn bitrate_grows_with_size_and_frame_rate() {
        let hd = VideoPlan::new(Rect::new(0, 0, 1920, 1080), MONITOR);
        assert_eq!(bitrate(hd.width, hd.height, 30), 12_441_600);
        assert_eq!(bitrate(hd.width, hd.height, 60), 24_883_200);
        assert_eq!(bitrate(64, 64, 30), 2_000_000);
        assert_eq!(bitrate(4096, 2304, 60), 80_000_000);
    }

    #[test]
    fn large_areas_are_reduced_to_full_hd_for_a_gif_and_small_ones_stay_as_they_are() {
        let bounds = Rect::new(0, 0, 3840, 2160);
        let gif = |area| size(VideoPlan::new(area, bounds).for_gif());
        assert_eq!(gif(bounds), (1920, 1080));
        assert_eq!(gif(Rect::new(0, 0, 640, 360)), (640, 360));
        assert_eq!(gif(Rect::new(0, 0, 2000, 2000)), (1080, 1080));
        let strip = VideoPlan::new(Rect::new(0, 0, 20, 1300), bounds).for_gif();
        assert_eq!((strip.width, strip.height, strip.is_reduced()), (32, 1080, true));
    }

    #[test]
    fn slots_follow_the_clock_without_drifting() {
        let mut clock = FrameClock::new(30);
        assert_eq!(clock.wait(0), 0);
        assert_eq!(clock.take(0), (0, 1));
        assert_eq!(clock.wait(100_000), 333_333 - 100_000);
        assert_eq!(clock.wait(333_334), 0);
        assert_eq!(clock.take(333_334), (1, 1));
        // After an hour the slots still line up with real time: no rounding error adds up.
        assert_eq!(clock.time_of(30 * 3600), 10_000_000 * 3600);
        let total: i64 = (0..30 * 3600).map(|slot| clock.duration_of(slot, 1)).sum();
        assert_eq!(total, 10_000_000 * 3600);
    }

    #[test]
    fn a_short_hiccup_is_made_up_for_with_every_frame() {
        let mut clock = FrameClock::new(60);
        clock.take(0);
        let late = 5 * 10_000_000 / 60 + 10;
        for slot in 1..=5 {
            assert_eq!(clock.take(late), (slot, 1));
        }
        assert!(clock.wait(late) > 0);
        assert_eq!(clock.skipped(), 0);
    }

    /// What the encoder did in a recording of a whole 4K screen: 43 frames were missing, and the rest came too early.
    #[test]
    fn a_pause_of_the_encoder_leaves_no_hole() {
        let mut clock = FrameClock::new(60);
        clock.take(0);
        let mut now = 48 * 10_000_000 / 60 + 10;
        let mut end = clock.next_slot();
        let mut frames = 0;
        while clock.wait(now) == 0 {
            let (slot, slots) = clock.take(now);
            assert_eq!(slot, end); // each starts where the one before it ends
            assert!((1..=2).contains(&slots));
            end = slot + slots as i64;
            now += 5_0000; // it takes a frame every 5 ms again
            frames += 1;
        }
        assert!((24..=45).contains(&frames));
        assert_eq!(frames + 1 + clock.skipped(), end);
        assert!((0..=11_000_000).contains(&now)); // caught up within 0.3 s
        // Seconds without a frame: one stays for all of them, and the next is on time.
        now += 5 * 10_000_000;
        assert!((290..=310).contains(&clock.take(now).1));
        assert_eq!(clock.take(now).1, 1);
        assert!(clock.wait(now) > 0);
    }

    #[test]
    fn an_encoder_that_is_too_slow_gets_fewer_frames_and_stays_close() {
        for speed in [45, 22, 9] {
            let mut clock = FrameClock::new(60);
            let mut worst = 0;
            // A frame whenever it can take one.
            for now in (0..20 * 10_000_000).step_by(10_000_000 / speed) {
                if clock.wait(now) > 0 {
                    continue;
                }
                worst = worst.max(now - clock.time_of(clock.next_slot()));
                clock.take(now);
            }
            assert!((0..=25_000_000).contains(&worst), "{speed}: {worst}");
            assert!((20 * 60 - 150..=20 * 60 + 1).contains(&clock.next_slot()), "{speed}: {}", clock.next_slot());
        }
    }

    #[test]
    fn audio_problems_are_named_once_each() {
        assert_eq!(RecordingIssues::NONE.short_text(), None);
        let both = (RecordingIssues::NO_SPEAKERS | RecordingIssues::MICROPHONE_BLOCKED).short_text().unwrap();
        assert!(both.contains(strings::no_speakers()));
        assert!(both.contains(strings::microphone_blocked()));
        assert_eq!((RecordingIssues::NO_SPEAKERS | RecordingIssues::NO_MICROPHONE).long_text().split('\n').count(), 2);
    }

    #[test]
    fn a_failing_sound_device_is_not_called_missing_computer_sound() {
        // The microphone may be the one that failed.
        let text = RecordingIssues::AUDIO_FAILED.short_text().unwrap();
        assert_eq!(text, strings::audio_failed());
        assert!(!text.contains(strings::no_speakers()));
        let two = (RecordingIssues::AUDIO_FAILED | RecordingIssues::NO_SPEAKERS).short_text().unwrap();
        assert_eq!(two.split(", ").count(), 2);
    }
}
