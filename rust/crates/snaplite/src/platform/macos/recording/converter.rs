//! Turns sound of one format into another, piece by piece, as macOS does it: into AAC, or to another number of samples a second.

use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};

use objc2_audio_toolbox::{
    AudioConverterDispose, AudioConverterFillComplexBuffer, AudioConverterNew, AudioConverterRef, AudioConverterSetProperty,
    kAudioConverterEncodeBitRate,
};
use objc2_core_audio_types::{
    AudioBuffer, AudioBufferList, AudioStreamBasicDescription, AudioStreamPacketDescription, kAudioFormatFlagIsFloat,
    kAudioFormatFlagIsPacked, kAudioFormatFlagIsSignedInteger, kAudioFormatLinearPCM, kAudioFormatMPEG4AAC,
};
use snaplite_core::recording::mixer::{CHANNELS, RATE};

/// What a piece of AAC holds, in frames.
pub const AAC_FRAMES: usize = 1024;
const AAC_BITS_A_SECOND: u32 = 192_000;
/// What the source of the samples answers when it has no more for now. Any number that macOS does not use.
const NOTHING_NOW: i32 = 1;

pub struct Converter {
    object: AudioConverterRef,
    /// Of a frame that goes in, and of a packet that comes out at most.
    frame_size: u32,
    packet_size: usize,
    /// How many packets come out at once.
    packets: u32,
    is_aac: bool,
}

// SAFETY: a converter belongs to no thread, and only one has it at a time.
unsafe impl Send for Converter {}

/// What is left to go in.
struct Input {
    samples: *const u8,
    frames: u32,
    frame_size: u32,
    is_last: bool,
}

/// Interleaved stereo samples.
fn stereo(rate: f64, flags: u32, bytes: u32) -> AudioStreamBasicDescription {
    let channels = CHANNELS as u32;
    AudioStreamBasicDescription {
        mSampleRate: rate,
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: flags | kAudioFormatFlagIsPacked,
        mBytesPerPacket: bytes * channels,
        mFramesPerPacket: 1,
        mBytesPerFrame: bytes * channels,
        mChannelsPerFrame: channels,
        mBitsPerChannel: bytes * 8,
        mReserved: 0,
    }
}

impl Converter {
    /// Takes the 16-bit samples of the mixer.
    pub fn to_aac() -> Result<Self, String> {
        let from = stereo(RATE as f64, kAudioFormatFlagIsSignedInteger, 2);
        let to = AudioStreamBasicDescription {
            mFormatID: kAudioFormatMPEG4AAC,
            mFormatFlags: 0,
            mBytesPerPacket: 0,
            mFramesPerPacket: AAC_FRAMES as u32,
            mBytesPerFrame: 0,
            mBitsPerChannel: 0,
            ..from
        };
        // The most that the format allows.
        let new = Self::new(from, to, 768 * CHANNELS, 1, true)?;
        let mut rate = AAC_BITS_A_SECOND;
        // SAFETY: the value is a number of this size. If it is not taken, macOS chooses one.
        unsafe { AudioConverterSetProperty(new.object, kAudioConverterEncodeBitRate, 4, NonNull::from(&mut rate).cast()) };
        Ok(new)
    }

    /// Takes samples as numbers up to 1 and gives as many a second as the mixer wants.
    pub fn from_rate(rate: f64) -> Result<Self, String> {
        let float = |rate| stereo(rate, kAudioFormatFlagIsFloat, 4);
        Self::new(float(rate), float(RATE as f64), 4 * CHANNELS, 1024, false)
    }

    fn new(
        mut from: AudioStreamBasicDescription,
        mut to: AudioStreamBasicDescription,
        packet_size: usize,
        packets: u32,
        is_aac: bool,
    ) -> Result<Self, String> {
        let mut object: AudioConverterRef = null_mut();
        // SAFETY: both formats are complete, and there is room for the answer.
        let status = unsafe { AudioConverterNew(NonNull::from(&mut from), NonNull::from(&mut to), NonNull::from(&mut object)) };
        if status != 0 || object.is_null() {
            return Err(format!("sound cannot be converted ({status})"));
        }
        Ok(Self { object, frame_size: from.mBytesPerFrame, packet_size, packets, is_aac })
    }

    /// Hands over all that can be made of the samples by now: a packet of AAC at a time, or samples. After the last ones everything
    /// comes that was held back.
    pub fn convert<T: Copy>(&mut self, samples: &[T], is_last: bool, mut take: impl FnMut(&[u8])) -> Result<(), String> {
        let frames = size_of_val(samples) as u32 / self.frame_size;
        let mut input = Input { samples: samples.as_ptr().cast(), frames, frame_size: self.frame_size, is_last };
        let mut output = vec![0u8; self.packet_size * self.packets as usize];
        loop {
            let buffer =
                AudioBuffer { mNumberChannels: CHANNELS as u32, mDataByteSize: output.len() as u32, mData: output.as_mut_ptr().cast() };
            let mut list = AudioBufferList { mNumberBuffers: 1, mBuffers: [buffer] };
            let mut packets = self.packets;
            let mut about = AudioStreamPacketDescription { mStartOffset: 0, mVariableFramesInPacket: 0, mDataByteSize: 0 };
            // SAFETY: input and output are there until the call returns, and their sizes are told.
            let status = unsafe {
                AudioConverterFillComplexBuffer(
                    self.object,
                    Some(give),
                    (&raw mut input).cast(),
                    NonNull::from(&mut packets),
                    NonNull::from(&mut list),
                    if self.is_aac { &mut about } else { null_mut() },
                )
            };
            if status != 0 && status != NOTHING_NOW {
                return Err(format!("sound was not converted ({status})"));
            }
            let size = if self.is_aac { about.mDataByteSize as usize } else { packets as usize * self.packet_size };
            if packets > 0 && size > 0 {
                take(&output[..size]);
            }
            if status == NOTHING_NOW || packets == 0 {
                return Ok(());
            }
        }
    }
}

/// Gives macOS all samples at once, and says so when there are no more.
unsafe extern "C-unwind" fn give(
    _: AudioConverterRef,
    frames: NonNull<u32>,
    list: NonNull<AudioBufferList>,
    _: *mut *mut AudioStreamPacketDescription,
    input: *mut c_void,
) -> i32 {
    // SAFETY: this is what `convert` handed over, and the rest is macOS's own.
    unsafe {
        let input = &mut *input.cast::<Input>();
        let buffer = &mut (*list.as_ptr()).mBuffers[0];
        let count = std::mem::take(&mut input.frames);
        frames.write(count);
        buffer.mDataByteSize = count * input.frame_size;
        buffer.mData = input.samples.cast_mut().cast();
        if count == 0 && !input.is_last { NOTHING_NOW } else { 0 }
    }
}

impl Drop for Converter {
    fn drop(&mut self) {
        // SAFETY: this was the last use.
        unsafe { AudioConverterDispose(self.object) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: f64, frames: usize) -> Vec<f32> {
        (0..frames).flat_map(|f| [(f as f64 * 440.0 * std::f64::consts::TAU / rate).sin() as f32 * 0.5; CHANNELS]).collect()
    }

    #[test]
    fn sound_of_another_rate_keeps_its_length_and_loudness() {
        for rate in [16_000.0, 44_100.0, 96_000.0] {
            let sound = tone(rate, rate as usize);
            let mut converter = Converter::from_rate(rate).unwrap();
            let mut all: Vec<f32> = Vec::new();
            let pieces = sound.chunks(480 * CHANNELS);
            let last = pieces.len() - 1;
            for (i, piece) in pieces.enumerate() {
                let take = |bytes: &[u8]| all.extend(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
                converter.convert(piece, i == last, take).unwrap();
            }
            let frames = (all.len() / CHANNELS) as i64;
            assert!((frames - RATE).abs() < RATE / 50, "{rate}: {frames}");
            let middle = &all[all.len() / 4..all.len() / 4 * 3];
            let loudest = middle.iter().fold(0f32, |m, s| m.max(s.abs()));
            assert!((loudest - 0.5).abs() < 0.02, "{rate}: {loudest}");
        }
    }

    #[test]
    fn a_second_of_sound_becomes_as_many_pieces_of_aac_as_it_holds() {
        let mut converter = Converter::to_aac().unwrap();
        let sound: Vec<i16> = tone(RATE as f64, RATE as usize).iter().map(|s| (s * 32767.0) as i16).collect();
        let (mut pieces, mut bytes) = (0, 0);
        for (i, part) in sound.chunks(700 * CHANNELS).enumerate() {
            let is_last = (i + 1) * 700 >= RATE as usize;
            converter
                .convert(part, is_last, |b| {
                    pieces += 1;
                    bytes += b.len();
                })
                .unwrap();
        }
        // Two or three more than the sound itself: silence goes first.
        let whole = (RATE as usize).div_ceil(AAC_FRAMES);
        assert!((whole + 1..=whole + 3).contains(&pieces), "{pieces} of {whole}");
        assert!((1_000..32_000).contains(&bytes), "{bytes}");
    }
}
