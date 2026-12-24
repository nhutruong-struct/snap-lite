//! Mixes sound sources onto one timeline of 48 kHz stereo frames whose frame 0 is the first video frame. Each source says
//! where its samples belong; small jitter is absorbed so that the sound has no clicks, gaps become silence (Windows sends
//! nothing at all while nothing plays), and what comes too late is dropped instead of pushing the rest out of step with
//! the picture.

pub const RATE: i64 = 48000;
pub const CHANNELS: usize = 2;
/// Samples this close to where the previous ones ended are taken as following on: 20 ms.
pub const TOLERANCE: i64 = RATE / 50;
/// How far ahead of what was taken a source may be: 4 s.
const CAPACITY: i64 = RATE * 4;

struct Source {
    ring: Box<[f32]>,
    cursor: i64,
}

/// The samples from a frame on that lie in one piece in a ring: where they start and how many there are.
fn piece(frame: i64, count: i64) -> (usize, usize) {
    let at = frame % CAPACITY;
    (at as usize * CHANNELS, count.min(CAPACITY - at) as usize * CHANNELS)
}

pub struct AudioMixer {
    sources: Vec<Source>,
    taken: i64,
    dropped: i64,
}

impl AudioMixer {
    pub fn new(sources: usize) -> Self {
        let source = || Source { ring: vec![0.0; CAPACITY as usize * CHANNELS].into_boxed_slice(), cursor: 0 };
        Self { sources: std::iter::repeat_with(source).take(sources).collect(), taken: 0, dropped: 0 }
    }

    /// Frames before this one have been taken.
    pub fn taken(&self) -> i64 {
        self.taken
    }

    /// Frames dropped because they came after their place had been taken, or overlapped earlier ones.
    pub fn dropped(&self) -> i64 {
        self.dropped
    }

    /// Adds interleaved stereo samples that belong at `frame` (negative: before the video began).
    pub fn add(&mut self, source: usize, mut frame: i64, mut samples: &[f32]) {
        let taken = self.taken;
        let source = &mut self.sources[source];
        let mut count = (samples.len() / CHANNELS) as i64;
        let cursor = source.cursor;
        // Close to where the last ones ended: they follow on, whatever the clock says.
        if (frame - cursor).abs() <= TOLERANCE && cursor > 0 {
            frame = cursor;
        }
        let skip = (cursor.max(taken) - frame).max(0);
        // Frames before 0 came before the video and are not missed.
        self.dropped += (frame + skip.min(count) - frame.max(0)).max(0);
        if skip >= count {
            return;
        }
        frame += skip;
        samples = &samples[skip as usize * CHANNELS..];
        count -= skip;
        // Too far ahead to hold: only the part that fits is kept.
        let room = taken + CAPACITY - frame;
        if room <= 0 {
            return;
        }
        count = count.min(room);
        let (start, length) = piece(frame, count);
        let (first, rest) = samples[..count as usize * CHANNELS].split_at(length);
        source.ring[start..start + length].copy_from_slice(first);
        source.ring[..rest.len()].copy_from_slice(rest);
        source.cursor = frame + count;
    }

    /// Mixes the frames from [`taken`](Self::taken) up to `up_to` into 16-bit samples; silence where no source has any.
    /// Returns how many frames were written into `output`.
    pub fn take(&mut self, up_to: i64, output: &mut [i16]) -> usize {
        let count = (up_to - self.taken).min((output.len() / CHANNELS) as i64);
        if count <= 0 {
            return 0;
        }
        let mut done = 0;
        while done < count {
            let (start, length) = piece(self.taken + done, count - done);
            let to = &mut output[done as usize * CHANNELS..][..length];
            for (at, out) in (start..).zip(to) {
                let mut sum = 0.0;
                for source in &mut self.sources {
                    sum += std::mem::take(&mut source.ring[at]);
                }
                *out = (sum * 32767.0).round_ties_even().clamp(-32768.0, 32767.0) as i16;
            }
            done += (length / CHANNELS) as i64;
        }
        self.taken += count;
        count as usize
    }
}

/// A mouse click as it is heard in the video, as interleaved stereo samples: two short tones that die away within 25 ms, close
/// to the switch of a mouse. Made here, so that there is no sound file to ship.
pub fn click() -> Vec<f32> {
    use std::f32::consts::TAU;
    let frames = RATE as usize / 40;
    let sample = |f: usize| {
        let (t, end) = (f as f32 / RATE as f32, 1.0 - f as f32 / frames as f32);
        let tone = 0.30 * (TAU * 3400.0 * t).sin() * (-t / 0.0022).exp() + 0.22 * (TAU * 1700.0 * t).sin() * (-t / 0.0050).exp();
        [tone * end; CHANNELS]
    };
    (0..frames).flat_map(sample).collect()
}

/// The frame of the timeline at a time in 100 ns units.
pub fn frame_at(time: i64) -> i64 {
    // 48000 / 10^7 = 3 / 625
    if time >= 0 { time * 3 / 625 } else { -((-time * 3 + 624) / 625) }
}

/// The time in 100 ns units at which a frame starts.
pub fn time_of(frame: i64) -> i64 {
    frame * 625 / 3
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constant(frames: usize, value: f32) -> Vec<f32> {
        vec![value; frames * CHANNELS]
    }

    fn take_all(mixer: &mut AudioMixer, up_to: i64) -> Vec<i16> {
        let count = (up_to - mixer.taken()) as usize;
        let mut output = vec![0; count * CHANNELS];
        assert_eq!(mixer.take(up_to, &mut output), count);
        output
    }

    #[test]
    fn the_click_is_short_audible_and_fades_to_nothing() {
        let sound = click();
        let frames = (sound.len() / CHANNELS) as i64;
        assert!((RATE / 100..RATE / 20).contains(&frames)); // 10 to 50 ms
        let peak = sound.iter().fold(0.0, |peak: f32, s| peak.max(s.abs()));
        assert!((0.2..0.6).contains(&peak)); // leaves room for the other sound in the mix
        assert_eq!(sound[0], 0.0);
        assert!(sound[sound.len() - 200..].iter().all(|s| s.abs() < 0.005)); // no second click where it ends
    }

    #[test]
    fn two_sources_add_up_and_gaps_are_silence() {
        let mut mixer = AudioMixer::new(2);
        mixer.add(0, 0, &constant(4800, 0.25)); // computer sound, the first 100 ms
        mixer.add(1, 2400, &constant(4800, 0.5)); // microphone, from 50 ms to 150 ms
        let mixed = take_all(&mut mixer, 9600);
        let frame = |f: usize| mixed[f * 2];
        assert_eq!(frame(100), 8192); // 0.25
        assert_eq!(frame(3000), 24575); // 0.25 + 0.5
        assert_eq!(frame(6000), 16384); // 0.5
        assert_eq!(frame(8000), 0); // nothing: silence
        assert_eq!(mixer.dropped(), 0);
    }

    #[test]
    fn loud_sound_is_clipped_not_wrapped() {
        let mut mixer = AudioMixer::new(2);
        mixer.add(0, 0, &constant(10, 0.9));
        mixer.add(1, 0, &constant(10, 0.9));
        assert!(take_all(&mut mixer, 10).iter().all(|&s| s == i16::MAX));
    }

    #[test]
    fn jitter_is_absorbed_so_packets_follow_on() {
        let mut mixer = AudioMixer::new(1);
        mixer.add(0, 0, &constant(480, 0.5));
        // The next packet says it starts 5 ms late, then one 5 ms early: both are taken as following on.
        mixer.add(0, 480 + 240, &constant(480, 0.5));
        mixer.add(0, 960 - 240, &constant(480, 0.5));
        assert!(take_all(&mut mixer, 1440).iter().all(|&s| s == 16384));
        assert_eq!(mixer.dropped(), 0);
    }

    #[test]
    fn a_long_gap_stays_a_gap_and_late_sound_is_dropped() {
        let mut mixer = AudioMixer::new(1);
        mixer.add(0, 0, &constant(480, 0.5));
        mixer.add(0, 48000, &constant(480, 0.5)); // a second later: nothing played in between
        let first = take_all(&mut mixer, 48000 + 480);
        assert_eq!(first[24000 * 2], 0);
        assert_eq!(first[(48000 + 10) * 2], 16384);
        // Sound for a time already written is dropped rather than shifting what follows.
        mixer.add(0, 40000, &constant(480, 0.5));
        assert_eq!(mixer.dropped(), 480);
    }

    #[test]
    fn sound_from_before_the_first_frame_is_cut_off() {
        let mut mixer = AudioMixer::new(1);
        mixer.add(0, -1000, &constant(2000, 0.5));
        let mixed = take_all(&mut mixer, 1500);
        assert_eq!(mixed[0], 16384);
        assert_eq!(mixed[999 * 2], 16384);
        assert_eq!(mixed[1000 * 2], 0);
        assert_eq!(mixer.dropped(), 0);
    }

    #[test]
    fn sound_is_the_same_across_the_end_of_a_ring() {
        let mut mixer = AudioMixer::new(1);
        take_all(&mut mixer, CAPACITY - 100);
        let ramp: Vec<f32> = (0..400).map(|i| i as f32 / 32767.0).collect();
        mixer.add(0, CAPACITY - 100, &ramp);
        assert_eq!(take_all(&mut mixer, CAPACITY + 100), (0..400).collect::<Vec<i16>>());
    }

    #[test]
    fn frames_and_times_convert_both_ways_without_drift() {
        assert_eq!(frame_at(10_000_000), 48000);
        assert_eq!(time_of(48000), 10_000_000);
        assert_eq!(frame_at(10_000_000 * 3600), 48000 * 3600);
        assert_eq!(frame_at(-1), -1);
        assert_eq!(frame_at(208), 0);
    }
}
