//! Puts right what Windows writes into a fragmented MP4, once the file is finished.
//!
//! The lengths of the frames: such a file has only these, not the times of the frames. After slots that got no frame, they are
//! right in some places and wrong in others, depending on where a fragment ended; the picture then runs ahead of the sound for the
//! rest of the video.
//!
//! The index at the end, which says when some frames are shown and in which fragment they are: `drop_index` says what is wrong.

use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;

const LENGTH_GIVEN: u32 = 0x100;

/// Makes players overlook the index at the end of the file.
///
/// Media Foundation, by which players on Windows read videos, takes the time of a frame in the index for the time of the whole
/// fragment in build 26100 of Windows (11 24H2, Server 2025). Where that frame is not the first one, the pictures came up to a
/// quarter of a second after their sound until the next entry. A jump to near the end sometimes gave no picture at all, in later
/// builds too. Without the index it goes through the fragments instead, and everything is in its place; the first jump to the end
/// of 20 minutes then takes a quarter of a second.
pub fn drop_index(file: &mut (impl Read + Write + Seek)) -> io::Result<()> {
    let length = file.seek(SeekFrom::End(0))?;
    let mut end = [0; 16];
    if length < end.len() as u64 {
        return Ok(());
    }
    file.seek(SeekFrom::End(-(end.len() as i64)))?;
    file.read_exact(&mut end)?;
    let size = number(&end, 12)? as u64;
    if &end[4..8] != b"mfro" || size < 8 || size > length {
        return Ok(());
    }
    file.seek(SeekFrom::Start(length - size))?;
    let mut head = [0; 8];
    file.read_exact(&mut head)?;
    if number(&head, 0)? as u64 == size && &head[4..] == b"mfra" {
        file.seek(SeekFrom::Start(length - size + 4))?;
        file.write_all(b"free")?; // a box that has nothing to say
    }
    file.flush()
}

/// `track` is the number of the video in the file, `fps` the slots per second, `frames` how many frames were written, and `stays`
/// those that stay for more than one slot, counted from zero and in order.
///
/// Windows may fill such slots itself and repeat the frame, which depends on the encoder. The file then has a frame for every slot,
/// so each has to be one slot long; some are longer in the file. With any other number of frames it is not known which is which,
/// and the file is left as it is.
pub fn apply(file: &mut (impl Read + Write + Seek), track: u32, fps: i32, frames: i64, stays: &[(i64, i32)]) -> io::Result<()> {
    let mut in_file = 0;
    each_box(file, |kind, whole| {
        if kind == b"moof" {
            for run in runs(whole, track)? {
                in_file += number(&whole[run], 4)? as i64;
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
    let mut times = Times { track, fps: fps.max(1) as i64, stays, scale: 0, frame: 0, slot: 0, next: 0 };
    each_box(file, |kind, whole| {
        if kind == b"moov" {
            times.scale = times.time_scale(whole, 8..whole.len())?;
            return Ok(if times.scale == 0 { Then::Stop } else { Then::GoOn });
        }
        for run in runs(whole, track)? {
            times.set_lengths(&mut whole[run])?;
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

/// Hands over the outermost boxes that tell about frames. Ends at the first that is damaged.
fn each_box<F: Read + Write + Seek>(file: &mut F, mut look: impl FnMut(&[u8; 4], &mut [u8]) -> io::Result<Then>) -> io::Result<()> {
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
        if matches!(&kind, b"moov" | b"moof") {
            let mut whole = vec![0; usize::try_from(size).map_err(|_| broken())?];
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut whole)?;
            match look(&kind, &mut whole)? {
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
fn runs(data: &[u8], track: u32) -> io::Result<Vec<Range<usize>>> {
    let mut found = Vec::new();
    for part in boxes(data, 8..data.len(), b"traf") {
        let Some(about) = first(data, part.clone(), b"tfhd") else { continue };
        if number(&data[about], 4)? == track {
            found.extend(boxes(data, part, b"trun"));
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
        let fragment = |frames: u32| {
            let mut run = numbers(&[0x0000_0301, frames, 0]);
            for _ in 0..frames {
                run.extend(numbers(&[1000, 50])); // length and size
            }
            mp4("moof", &mp4("traf", &[mp4("tfhd", &numbers(&[0, 1])), mp4("trun", &run)].concat()))
        };
        all.extend(fragment(3));
        all.extend(mp4("mdat", &[7; 20]));
        all.extend(fragment(3));
        let index = mp4("tfra", &numbers(&[0, 1, 0, 0]));
        let size = (8 + index.len() + 16) as u32;
        all.extend(mp4("mfra", &[index, mp4("mfro", &numbers(&[0, size]))].concat()));
        all
    }

    fn found(data: &[u8], what: &[u8]) -> Vec<usize> {
        (0..data.len() - 3).filter(|&i| &data[i..i + 4] == what).collect()
    }

    #[test]
    fn frames_that_stay_are_longer() {
        let mut data = Cursor::new(file());
        apply(&mut data, 1, 60, 6, &[(1, 3), (3, 2)]).unwrap();
        let data = data.into_inner();
        let lengths: Vec<u32> = found(&data, b"trun")
            .iter()
            .flat_map(|&at| (0..3).map(move |i| at + 16 + i * 8))
            .map(|at| number(&data, at).unwrap())
            .collect();
        assert_eq!(lengths, [1000, 3000, 1000, 2000, 1000, 1000]);
        assert_eq!(data.len(), file().len());
    }

    #[test]
    fn the_index_is_overlooked_and_nothing_else_changes() {
        let mut data = Cursor::new(file());
        drop_index(&mut data).unwrap();
        let mut wanted = file();
        let index = found(&wanted, b"mfra")[0];
        wanted[index..index + 4].copy_from_slice(b"free");
        assert_eq!(data.get_ref(), &wanted);
        drop_index(&mut data).unwrap(); // there is none any more
        assert_eq!(data.into_inner(), wanted);
    }

    #[test]
    fn frames_that_the_encoder_repeated_are_all_one_slot_long() {
        // Four frames were written for six slots, and the file has six, of which one is too long.
        let mut wrong = file();
        let length = found(&wrong, b"trun")[0] + 16 + 2 * 8;
        put(&mut wrong, length, 3000u32.to_be_bytes()).unwrap();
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
            let mut short = Cursor::new(file()[..length].to_vec());
            let _ = apply(&mut short, 1, 60, 6, &[(1, 3)]);
            drop_index(&mut short).unwrap();
        }
        for at in 0..file().len() {
            let mut damaged = file();
            damaged[at] ^= 0x7F;
            let mut damaged = Cursor::new(damaged);
            let _ = apply(&mut damaged, 1, 60, 6, &[(1, 3)]);
            drop_index(&mut damaged).unwrap();
        }
    }
}
