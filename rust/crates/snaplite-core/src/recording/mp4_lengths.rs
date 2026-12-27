//! Puts right how long the frames of a finished fragmented MP4 stay. Such a file has only the lengths of its frames, not
//! their times. After slots that got no frame, those lengths are right in some places and wrong in others, depending on
//! where a fragment ended; the picture then runs ahead of the sound for the rest of the video.
//!
//! Some versions of Windows also write when each fragment starts, which comes before the lengths and has the same mistakes.

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;

const LENGTH_GIVEN: u32 = 0x100;

/// `track` is the number of the video in the file, `fps` the slots per second, `frames` how many frames were written, and `stays`
/// those that stay for more than one slot, counted from zero and in order.
///
/// Windows may fill such slots itself and repeat the frame, which depends on the encoder. The file then has a frame for every slot,
/// so each has to be one slot long; some are longer in the file. With any other number of frames it is not known which is which,
/// and the file is left as it is.
pub fn apply(file: &mut (impl Read + Write + Seek), track: u32, fps: i32, frames: i64, stays: &[(i64, i32)]) -> io::Result<()> {
    let mut in_file = 0;
    each_box(file, |kind, whole, _| {
        if kind == b"moof" {
            for part in parts(whole, track)? {
                for run in boxes(whole, part, b"trun") {
                    in_file += number(&whole[run], 4)? as i64;
                }
            }
        }
        Ok(Then::GoOn)
    })?;
    let filled: i64 = stays.iter().map(|&(_, slots)| slots as i64 - 1).sum();
    let stays = match in_file - frames {
        0 => stays,
        more if more == filled => &[],
        _ => return Ok(()),
    };
    let mut times = Times { track, fps: fps.max(1) as i64, stays, scale: 0, frame: 0, slot: 0, next: 0, first_frames: HashMap::new() };
    each_box(file, |kind, whole, at| {
        let inside = 8..whole.len();
        match kind {
            b"moov" => {
                times.scale = times.time_scale(whole, inside)?;
                return Ok(if times.scale == 0 { Then::Stop } else { Then::GoOn });
            }
            b"moof" => times.fragment(whole, at)?,
            _ => {
                for index in boxes(whole, inside, b"tfra") {
                    times.set_times(&mut whole[index])?;
                }
            }
        }
        Ok(Then::Write)
    })?;
    file.flush()
}

/// What to do after a box was looked at.
enum Then {
    GoOn,
    /// Put it back into the file as it is now.
    Write,
    Stop,
}

/// Hands over the outermost boxes that tell about frames, each with its place in the file. Ends at the first that is damaged.
fn each_box<F: Read + Write + Seek>(file: &mut F, mut look: impl FnMut(&[u8; 4], &mut [u8], u64) -> io::Result<Then>) -> io::Result<()> {
    let length = file.seek(SeekFrom::End(0))?;
    let mut at = 0;
    while at + 8 <= length {
        file.seek(SeekFrom::Start(at))?;
        let mut head = [0; 16];
        let read = (length - at).min(16) as usize;
        file.read_exact(&mut head[..read])?;
        let mut size = number(&head, 0)? as u64;
        if size == 1 && read == 16 {
            size = long(&head, 8)?;
        }
        if size < 8 || size > length - at {
            return Ok(());
        }
        let kind = [head[4], head[5], head[6], head[7]];
        // None of them holds pictures, so they are small.
        if matches!(&kind, b"moov" | b"moof" | b"mfra") {
            let mut whole = vec![0; usize::try_from(size).map_err(|_| broken())?];
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut whole)?;
            match look(&kind, &mut whole, at)? {
                Then::GoOn => {}
                Then::Write => {
                    file.seek(SeekFrom::Start(at))?;
                    file.write_all(&whole)?;
                }
                Then::Stop => return Ok(()),
            }
        }
        at += size;
    }
    Ok(())
}

fn broken() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "the MP4 file is not as expected")
}

fn bytes<const N: usize>(data: &[u8], at: usize) -> io::Result<[u8; N]> {
    data.get(at..).and_then(|d| d.first_chunk()).copied().ok_or_else(broken)
}

fn number(data: &[u8], at: usize) -> io::Result<u32> {
    bytes(data, at).map(u32::from_be_bytes)
}

fn long(data: &[u8], at: usize) -> io::Result<u64> {
    bytes(data, at).map(u64::from_be_bytes)
}

fn put<const N: usize>(data: &mut [u8], at: usize, value: [u8; N]) -> io::Result<()> {
    *data.get_mut(at..).and_then(|d| d.first_chunk_mut()).ok_or_else(broken)? = value;
    Ok(())
}

/// What is inside the boxes of a kind.
fn boxes(data: &[u8], inside: Range<usize>, kind: &[u8; 4]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut i = inside.start;
    while i + 8 <= inside.end {
        let Ok(length) = number(data, i) else { break };
        let length = length as usize;
        if length < 8 || length > inside.end - i {
            break;
        }
        if &data[i + 4..i + 8] == kind {
            found.push(i + 8..i + length);
        }
        i += length;
    }
    found
}

fn first(data: &[u8], inside: Range<usize>, kind: &[u8; 4]) -> Option<Range<usize>> {
    boxes(data, inside, kind).into_iter().next()
}

/// Where a fragment tells about the frames of a track.
fn parts(data: &[u8], track: u32) -> io::Result<Vec<Range<usize>>> {
    let mut found = Vec::new();
    for part in boxes(data, 8..data.len(), b"traf") {
        let Some(about) = first(data, part.clone(), b"tfhd") else { continue };
        if number(&data[about], 4)? == track {
            found.push(part);
        }
    }
    Ok(found)
}

struct Times<'a> {
    track: u32,
    fps: i64,
    stays: &'a [(i64, i32)],
    scale: u32,
    frame: i64,
    slot: i64,
    next: usize,
    /// Of the fragments, by their place in the file.
    first_frames: HashMap<u64, i64>,
}

impl Times<'_> {
    fn time_of(&self, slot: i64) -> i64 {
        slot * self.scale as i64 / self.fps
    }

    /// Where the number after the two dates is: these are longer in version 1.
    fn after_dates(data: &[u8]) -> io::Result<u32> {
        number(data, if data.first() == Some(&1) { 20 } else { 12 })
    }

    fn time_scale(&self, data: &[u8], movie: Range<usize>) -> io::Result<u32> {
        for part in boxes(data, movie, b"trak") {
            let Some(about) = first(data, part.clone(), b"tkhd") else { continue };
            let Some(media) = first(data, part, b"mdia") else { continue };
            let Some(header) = first(data, media, b"mdhd") else { continue };
            if Self::after_dates(&data[about])? == self.track {
                return Self::after_dates(&data[header]);
            }
        }
        Ok(0)
    }

    fn fragment(&mut self, data: &mut [u8], at: u64) -> io::Result<()> {
        self.first_frames.insert(at, self.frame);
        for part in parts(data, self.track)? {
            if let Some(start) = first(data, part.clone(), b"tfdt") {
                self.set_start(&mut data[start])?;
            }
            for run in boxes(data, part, b"trun") {
                self.set_lengths(&mut data[run])?;
            }
        }
        Ok(())
    }

    /// Where the fragment starts, for the versions of Windows that write it.
    fn set_start(&self, start: &mut [u8]) -> io::Result<()> {
        let time = self.time_of(self.slot);
        if start.first() == Some(&1) { put(start, 4, time.to_be_bytes()) } else { put(start, 4, (time as u32).to_be_bytes()) }
    }

    fn set_lengths(&mut self, run: &mut [u8]) -> io::Result<()> {
        let flags = number(run, 0)? & 0xFF_FFFF;
        let count = number(run, 4)? as i32;
        // The length comes first of what is said about each frame.
        let first = 8 + if flags & 1 != 0 { 4 } else { 0 } + if flags & 4 != 0 { 4 } else { 0 };
        let each = 4 * (flags & 0xF00).count_ones() as usize;
        for i in 0..count.max(0) as usize {
            let mut stays = 1;
            if let Some(&(frame, slots)) = self.stays.get(self.next)
                && frame == self.frame
            {
                stays = slots as i64;
                self.next += 1;
            }
            let end = self.slot + stays;
            if flags & LENGTH_GIVEN != 0 {
                put(run, first + i * each, ((self.time_of(end) - self.time_of(self.slot)) as u32).to_be_bytes())?;
            }
            self.slot = end;
            self.frame += 1;
        }
        Ok(())
    }

    /// Where players that seek find the time of some frames, in order.
    fn set_times(&self, index: &mut [u8]) -> io::Result<()> {
        if number(index, 4)? != self.track {
            return Ok(());
        }
        let wide = index.first() == Some(&1);
        let sizes = number(index, 8)?;
        let count = number(index, 12)? as i32;
        let numbers = 2 + (sizes >> 4 & 3) as usize + (sizes >> 2 & 3) as usize;
        let last = 1 + (sizes & 3) as usize;
        let pair = if wide { 16 } else { 8 };
        let each = pair + numbers + last;
        let (mut more, mut stay) = (0, 0);
        for i in 0..count.max(0) as usize {
            let entry = index.get_mut(16 + i * each..16 + (i + 1) * each).ok_or_else(broken)?;
            let at = if wide { long(entry, 8)? } else { number(entry, 4)? as u64 };
            let sample = entry[pair + numbers..].iter().fold(0i64, |n, &b| n << 8 | b as i64);
            let Some(&shown) = self.first_frames.get(&at) else { continue };
            let shown = shown + sample - 1; // counted from one
            while let Some(&(frame, slots)) = self.stays.get(stay)
                && frame < shown
            {
                more += slots as i64 - 1;
                stay += 1;
            }
            let time = self.time_of(shown + more);
            if wide {
                put(entry, 0, time.to_be_bytes())?;
            } else {
                put(entry, 0, (time as u32).to_be_bytes())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn mp4(kind: &str, inside: &[u8]) -> Vec<u8> {
        let mut all = (8 + inside.len() as u32).to_be_bytes().to_vec();
        all.extend_from_slice(kind.as_bytes());
        all.extend_from_slice(inside);
        all
    }

    fn numbers(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    /// A video of 6 frames in two fragments, at 60000 units a second, and the index at its end.
    fn file() -> Vec<u8> {
        let header = mp4("tkhd", &numbers(&[0, 0, 0, 1]));
        let media = mp4("mdia", &mp4("mdhd", &numbers(&[0, 0, 0, 60_000])));
        let mut all = mp4("moov", &mp4("trak", &[header, media].concat()));
        let fragment = |frames: u32, start: &[u32]| {
            let mut run = numbers(&[0x0000_0301, frames, 0]);
            for _ in 0..frames {
                run.extend(numbers(&[1000, 50])); // length and size
            }
            mp4("moof", &mp4("traf", &[mp4("tfhd", &numbers(&[0, 1])), mp4("tfdt", &numbers(start)), mp4("trun", &run)].concat()))
        };
        let first = all.len() as u32;
        all.extend(fragment(3, &[0, 0]));
        all.extend(mp4("mdat", &[7; 20]));
        let second = all.len() as u32;
        all.extend(fragment(3, &[1 << 24, 0, 3000])); // version 1, with a longer time
        // Time, place of the fragment, then the number of the traf, the run and the frame in it, a byte each.
        let mut index = numbers(&[0, 1, 0, 2]);
        for (time, at, frame) in [(0, first, 1), (4000, second, 2)] {
            index.extend(numbers(&[time, at]));
            index.extend([1, 1, frame]);
        }
        all.extend(mp4("mfra", &mp4("tfra", &index)));
        all
    }

    fn found(data: &[u8], what: &[u8]) -> Vec<usize> {
        (0..data.len() - 3).filter(|&i| &data[i..i + 4] == what).collect()
    }

    #[test]
    fn frames_that_stay_are_longer_and_move_what_the_index_says_after_them() {
        let mut data = Cursor::new(file());
        apply(&mut data, 1, 60, 6, &[(1, 3), (3, 2)]).unwrap();
        let data = data.into_inner();
        let lengths: Vec<u32> = found(&data, b"trun")
            .iter()
            .flat_map(|&at| (0..3).map(move |i| at + 16 + i * 8))
            .map(|at| number(&data, at).unwrap())
            .collect();
        assert_eq!(lengths, [1000, 3000, 1000, 2000, 1000, 1000]);
        let starts = found(&data, b"tfdt");
        assert_eq!((number(&data, starts[0] + 8).unwrap(), long(&data, starts[1] + 8).unwrap()), (0, 5000));
        // The fifth frame: four before it, of which one stays two slots longer and another one.
        let index = found(&data, b"tfra")[0] + 4;
        assert_eq!(number(&data, index + 16).unwrap(), 0);
        assert_eq!(number(&data, index + 16 + 11).unwrap(), 7000);
        assert_eq!(data.len(), file().len());
    }

    #[test]
    fn frames_that_the_encoder_repeated_are_all_one_slot_long() {
        // Four frames were written for six slots, and the file has six, of which one is too long, so that the next fragment is late.
        let mut wrong = file();
        let length = found(&wrong, b"trun")[0] + 16 + 2 * 8;
        put(&mut wrong, length, 3000u32.to_be_bytes()).unwrap();
        let start = found(&wrong, b"tfdt")[1] + 8;
        put(&mut wrong, start, 5000u64.to_be_bytes()).unwrap();
        let mut data = Cursor::new(wrong);
        apply(&mut data, 1, 60, 4, &[(1, 3)]).unwrap();
        assert_eq!(data.into_inner(), file());
    }

    #[test]
    fn a_file_with_another_number_of_frames_is_left_alone() {
        for frames in [3, 5, 7] {
            let mut data = Cursor::new(file());
            apply(&mut data, 1, 60, frames, &[(1, 3)]).unwrap();
            assert_eq!(data.into_inner(), file());
        }
    }

    #[test]
    fn a_damaged_or_foreign_file_does_no_harm() {
        let mut other = Cursor::new(file());
        apply(&mut other, 9, 60, 6, &[(1, 3)]).unwrap(); // no such track
        assert_eq!(other.into_inner(), file());
        // Cut off anywhere: whatever is wrong is an error or left as it is.
        for length in 0..file().len() {
            let _ = apply(&mut Cursor::new(file()[..length].to_vec()), 1, 60, 6, &[(1, 3)]);
        }
        for at in 0..file().len() {
            let mut damaged = file();
            damaged[at] ^= 0x7F;
            let _ = apply(&mut Cursor::new(damaged), 1, 60, 6, &[(1, 3)]);
        }
    }
}
