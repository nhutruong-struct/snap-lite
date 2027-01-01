//! What is heard when a picture is taken, for systems that have no such sound of their own.

use std::f32::consts::TAU;

const RATE: u32 = 44_100;

/// A shutter that opens and closes: two short clicks of noise, as a WAV file with one channel. Made here, so that there is no sound
/// file to ship.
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

fn samples() -> Vec<i16> {
    const CLICKS: [(f32, f32); 2] = [(0.0, 0.45), (0.075, 0.35)];
    let mut seed = 0x2F6E_2B1Du32;
    let length = (RATE as f32 * 0.16) as usize;
    let sample = |i: usize| {
        // xorshift: the same noise every time
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let t = i as f32 / RATE as f32;
        let heard = CLICKS.iter().filter(|(start, _)| t >= *start).map(|(start, loud)| {
            let t = t - start;
            loud * (noise * 0.7 + (TAU * 1900.0 * t).sin() * 0.3) * (1.0 - (-t / 0.0004).exp()) * (-t / 0.009).exp()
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
    fn the_file_says_how_long_it_is() {
        let file = wav();
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!((&file[..4], &file[8..16], &file[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
        assert_eq!((number(4), number(40)), (file.len() - 8, file.len() - 44));
        assert_eq!((number(24), number(28)), (RATE as usize, RATE as usize * 2));
    }
}
