//! What is heard when a picture is taken, for systems that have no such sound of their own.

use std::f32::consts::TAU;

const RATE: u32 = 44_100;

/// The shutter of a small camera: a sharp click and two softer ones right after it, as a WAV file with one channel. Made here, so
/// that there is no sound file to ship.
pub fn wav() -> Vec<u8> {
    let samples = samples();
    let size = samples.len() as u32 * 2;
    let mut file = Vec::with_capacity(44 + size as usize);
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([1u16, 1].map(u16::to_le_bytes).concat()); // plain samples, one channel
    file.extend([RATE, RATE * 2].map(u32::to_le_bytes).concat());
    file.extend([2u16, 16].map(u16::to_le_bytes).concat());
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    file
}

/// A burst of noise. Times are in milliseconds.
struct Click {
    at: f32,
    /// How much there is of the noise around 7 kHz, which is metal, and around 3 kHz, which is the case.
    bright: f32,
    dull: f32,
    rise: f32,
    fall: f32,
}

const CLICKS: [Click; 4] = [
    Click { at: 0.3, bright: 4.2, dull: 1.9, rise: 0.15, fall: 0.9 },
    Click { at: 1.0, bright: 0.12, dull: 0.17, rise: 1.0, fall: 16.0 }, // what the first one leaves behind
    Click { at: 28.0, bright: 1.4, dull: 2.2, rise: 3.5, fall: 3.8 },
    Click { at: 57.5, bright: 0.2, dull: 0.6, rise: 1.5, fall: 4.2 },
];

/// Lets only the noise around a frequency through.
struct Band {
    gain: f32,
    back: [f32; 2],
    before: [f32; 2],
    made: [f32; 2],
}

impl Band {
    /// `q` is how narrow it is.
    fn new(hz: f32, q: f32) -> Self {
        let (sin, cos) = (TAU * hz / RATE as f32).sin_cos();
        let alpha = sin / (2.0 * q);
        let all = 1.0 + alpha;
        Self { gain: alpha / all, back: [2.0 * cos / all, (alpha - 1.0) / all], before: [0.0; 2], made: [0.0; 2] }
    }

    fn pass(&mut self, sample: f32) -> f32 {
        let made = self.gain * (sample - self.before[1]) + self.back[0] * self.made[0] + self.back[1] * self.made[1];
        self.before = [sample, self.before[0]];
        self.made = [made, self.made[0]];
        made
    }
}

fn samples() -> Vec<i16> {
    let mut seed = 0x2F6E_2B1Du32;
    let length = (RATE as f32 * 0.11) as usize;
    // Each twice, as one alone lets too much of the other noise through.
    let [mut bright, mut dull] = [(6900.0, 3.0), (2900.0, 1.6)].map(|(hz, q)| [Band::new(hz, q), Band::new(hz, q)]);
    let sample = |i: usize| {
        // xorshift: the same noise every time
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let [bright, dull] = [&mut bright, &mut dull].map(|bands| bands.iter_mut().fold(noise, |sample, band| band.pass(sample)));
        let ms = i as f32 * 1000.0 / RATE as f32;
        let heard = CLICKS.iter().filter(|c| ms >= c.at).map(|c| {
            let t = ms - c.at;
            (c.bright * bright + c.dull * dull) * (1.0 - (-t / c.rise).exp()) * (-t / c.fall).exp()
        });
        let end = (1.0 - i as f32 / length as f32).min(0.1) * 10.0;
        (heard.sum::<f32>() * end * 32767.0) as i16
    };
    (0..length).map(sample).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_short_audible_and_ends_in_silence() {
        let all = samples();
        assert!((RATE / 10..RATE / 4).contains(&(all.len() as u32)));
        let peak = all.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!((6000..20_000).contains(&peak), "{peak}");
        assert!(all[0] == 0 && all[all.len() - 50..].iter().all(|s| s.unsigned_abs() < 60));
    }

    #[test]
    fn three_clicks_are_heard() {
        let all = samples();
        let loudest = |from: f32, to: f32| {
            let at = |ms: f32| (ms * RATE as f32 / 1000.0) as usize;
            all[at(from)..at(to)].iter().map(|s| s.unsigned_abs()).max().unwrap()
        };
        let (clicks, between) = ([loudest(0.0, 4.0), loudest(28.0, 40.0), loudest(57.0, 66.0)], [loudest(16.0, 27.0), loudest(50.0, 57.0)]);
        assert!(clicks.is_sorted_by(|a, b| a > b), "{clicks:?}");
        assert!(between[0] * 2 < clicks[1] && between[1] * 2 < clicks[2], "{clicks:?} {between:?}");
    }

    #[test]
    fn the_file_says_how_long_it_is() {
        let file = wav();
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((&file[..4], &file[8..16], &file[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
        assert_eq!((number(4), number(40)), (file.len() - 8, file.len() - 44));
        assert_eq!((number(24), number(28)), (RATE as usize, RATE as usize * 2));
    }
}
