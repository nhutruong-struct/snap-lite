//! Writes an MP4 file that plays whatever happens. While it grows it consists of pieces of about a second, each of which says what is in
//! it. When it is complete, one table of everything follows at the end, as every player and editor likes it, and the pieces become plain
//! data between the beginning and that table.

use std::io::{self, Seek, SeekFrom, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use super::clock::SECOND;
use super::mixer::{CHANNELS, RATE};

pub const VIDEO: usize = 0;
pub const SOUND: usize = 1;

/// Units a second for the times of the pictures, of which every usual frame rate takes a whole number.
const VIDEO_SCALE: u32 = 90_000;
/// The same for the whole movie.
const MOVIE_SCALE: u32 = 1000;
/// How many seconds of one track wait for another that has not begun.
const PATIENCE: u64 = 5;
/// Samples that a decoder of Opus leaves out at the beginning.
const OPUS_DELAY: u16 = 312;

const STANDS_ALONE: u32 = 0x0200_0000;
const NEEDS_OTHERS: u32 = 0x0101_0000;
const UPRIGHT: [u32; 9] = [0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000];

/// What a decoder has to know about a track.
pub enum Format {
    /// `setup` is what stands in an `avcC` box.
    H264 {
        width: u16,
        height: u16,
        setup: Vec<u8>,
    },
    /// `setup` is an `AudioSpecificConfig`.
    Aac {
        setup: Vec<u8>,
    },
    Opus,
}

/// A frame, or a piece of sound.
struct Sample {
    size: u32,
    duration: u32,
    stands_alone: bool,
}

/// All times are in units of the track.
struct Track {
    scale: u32,
    format: Option<Format>,
    /// Not written yet, with what is in them one after the other. How long the last one stays is known when the next one comes.
    waiting: Vec<Sample>,
    data: Vec<u8>,
    /// When the first and the last one of these begin.
    first: u64,
    last: u64,
    /// When the whole track begins.
    start: Option<u64>,
    // What was written.
    sizes: Vec<u32>,
    /// How many of the same duration follow each other.
    durations: Vec<(u32, u32)>,
    /// Those that stand alone, counted from one.
    keys: Vec<u32>,
    /// Where samples that lie together begin in the file, and how many they are.
    chunks: Vec<(u64, u32)>,
}

impl Track {
    fn new(scale: u32) -> Self {
        Self {
            scale,
            format: None,
            waiting: Vec::new(),
            data: Vec::new(),
            first: 0,
            last: 0,
            start: None,
            sizes: Vec::new(),
            durations: Vec::new(),
            keys: Vec::new(),
            chunks: Vec::new(),
        }
    }

    fn is_video(&self) -> bool {
        matches!(self.format, Some(Format::H264 { .. }))
    }

    /// 100 ns units in units of the track.
    fn units(&self, time: i64) -> u64 {
        let (time, second) = (time.max(0) as u64, SECOND as u64);
        (time * u64::from(self.scale) + second / 2) / second
    }

    fn duration(&self) -> u64 {
        self.durations.iter().map(|&(count, each)| u64::from(count) * u64::from(each)).sum()
    }

    fn in_movie(&self, units: u64) -> u64 {
        units * u64::from(MOVIE_SCALE) / u64::from(self.scale)
    }

    /// Notes that the first `count` waiting samples, `bytes` together, are in the file now.
    fn is_written(&mut self, count: usize, bytes: usize, at: u64) {
        self.start.get_or_insert(self.first);
        self.chunks.push((at, count as u32));
        for sample in self.waiting.drain(..count) {
            self.sizes.push(sample.size);
            self.first += u64::from(sample.duration);
            if sample.stands_alone {
                self.keys.push(self.sizes.len() as u32);
            }
            match self.durations.last_mut() {
                Some((same, duration)) if *duration == sample.duration => *same += 1,
                _ => self.durations.push((1, sample.duration)),
            }
        }
        self.data.drain(..bytes);
    }
}

pub struct Mp4Writer<W> {
    pub file: W,
    tracks: Vec<Track>,
    /// Behind everything that is written completely.
    length: u64,
    /// Where the pieces become plain data at the end; `None` before the beginning is written.
    pieces_at: Option<u64>,
    pieces: u32,
    /// Seconds since 1904.
    created: u64,
    buffer: Vec<u8>,
}

impl<W: Write + Seek> Mp4Writer<W> {
    pub fn new(file: W, has_sound: bool) -> Self {
        let scales = [VIDEO_SCALE, RATE as u32];
        let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Self {
            file,
            tracks: scales[..if has_sound { 2 } else { 1 }].iter().map(|&s| Track::new(s)).collect(),
            length: 0,
            pieces_at: None,
            pieces: 0,
            created: since_1970 + 2_082_844_800,
            buffer: Vec::new(),
        }
    }

    /// Has to be told before the first sample of a track.
    pub fn describe(&mut self, track: usize, format: Format) {
        if self.pieces_at.is_none() {
            self.tracks[track].format = Some(format);
        }
    }

    pub fn is_described(&self, track: usize) -> bool {
        self.tracks[track].format.is_some()
    }

    /// The times are in 100 ns units. `duration` counts only for the last sample of all.
    pub fn add(&mut self, track: usize, time: i64, duration: i64, stands_alone: bool, data: &[u8]) -> io::Result<()> {
        let t = &mut self.tracks[track];
        if t.format.is_none() {
            return Ok(()); // it came too late
        }
        let time = t.units(time).max(t.last);
        match t.waiting.last_mut() {
            Some(before) => before.duration = (time - t.last) as u32,
            None => t.first = time,
        }
        t.last = time;
        t.waiting.push(Sample { size: data.len() as u32, duration: t.units(duration) as u32, stands_alone });
        t.data.extend_from_slice(data);
        let seconds = (time - t.first) / u64::from(t.scale);
        if seconds >= 1 && (seconds >= PATIENCE || self.tracks.iter().all(|t| t.format.is_some())) {
            self.write_piece(false)?;
        }
        Ok(())
    }

    /// Writes what is waiting, without the last sample of each track unless nothing more comes.
    fn write_piece(&mut self, is_last: bool) -> io::Result<()> {
        // How many samples, and how many bytes they have.
        let ready: Vec<(usize, usize)> = (self.tracks.iter())
            .map(|t| t.waiting.len().saturating_sub(if is_last { 0 } else { 1 }))
            .zip(&self.tracks)
            .map(|(count, t)| (count, t.waiting[..count].iter().map(|s| s.size as usize).sum()))
            .collect();
        if ready.iter().all(|r| r.0 == 0) {
            return Ok(());
        }
        self.file.seek(SeekFrom::Start(self.length))?;
        if self.pieces_at.is_none() {
            self.write_beginning()?;
        }

        let mut out = std::mem::take(&mut self.buffer);
        out.clear();
        let mut places = Vec::new();
        put(&mut out, b"moof", |out| {
            put_full(out, b"mfhd", 0, 0, |out| words(out, [self.pieces + 1]));
            for (i, (t, &(count, _))) in self.tracks.iter().zip(&ready).enumerate().filter(|(_, (_, r))| r.0 > 0) {
                put(out, b"traf", |out| {
                    put_full(out, b"tfhd", 0, 0x2_0000, |out| words(out, [i as u32 + 1])); // places are counted from here
                    put_full(out, b"tfdt", 1, 0, |out| long(out, t.first));
                    // Every sample with its duration, its size and whether it stands alone.
                    put_full(out, b"trun", 0, 0x701, |out| {
                        words(out, [count as u32]);
                        places.push(out.len());
                        words(out, [0]);
                        for s in &t.waiting[..count] {
                            words(out, [s.duration, s.size, if s.stands_alone { STANDS_ALONE } else { NEEDS_OTHERS }]);
                        }
                    });
                });
            }
        });
        let mut at = out.len() + 8;
        let mut offsets = Vec::new();
        let mut places = places.into_iter();
        for &(count, bytes) in &ready {
            offsets.push(at);
            if let Some(place) = (count > 0).then(|| places.next()).flatten() {
                out[place..place + 4].copy_from_slice(&(at as u32).to_be_bytes());
            }
            at += bytes;
        }
        let all: usize = ready.iter().map(|r| r.1).sum();
        words(&mut out, [all as u32 + 8]);
        out.extend_from_slice(b"mdat");
        self.file.write_all(&out)?;
        self.buffer = out;
        for (t, &(_, bytes)) in self.tracks.iter().zip(&ready) {
            self.file.write_all(&t.data[..bytes])?;
        }

        for ((t, (count, bytes)), offset) in self.tracks.iter_mut().zip(ready).zip(offsets).filter(|((_, r), _)| r.0 > 0) {
            t.is_written(count, bytes, self.length + offset as u64);
        }
        self.length += at as u64;
        self.pieces += 1;
        Ok(())
    }

    fn write_beginning(&mut self) -> io::Result<()> {
        let mut out = Vec::new();
        put(&mut out, b"ftyp", |out| {
            out.extend_from_slice(b"isom");
            words(out, [512]);
            out.extend_from_slice(b"isomiso2iso5iso6avc1mp41");
        });
        let pieces_at = out.len() as u64;
        // Room for the head of the plain data, with a long size.
        put(&mut out, b"free", |out| long(out, 0));
        self.put_movie(&mut out, false);
        self.file.write_all(&out)?;
        self.length = out.len() as u64;
        self.pieces_at = Some(pieces_at);
        Ok(())
    }

    /// Writes what is left and completes the file. Afterwards, also after an error, whatever is behind [`length`](Self::length) should
    /// be cut off.
    pub fn finish(&mut self) -> io::Result<()> {
        let rest = self.write_piece(true);
        let Some(pieces_at) = self.pieces_at else { return rest };
        let mut table = Vec::new();
        self.put_movie(&mut table, true);
        self.file.seek(SeekFrom::Start(self.length))?;
        self.file.write_all(&table)?;
        self.file.flush()?;
        let end = self.length;
        self.length += table.len() as u64;
        // Until here the pieces count, from here on the table.
        let mut head = Vec::new();
        words(&mut head, [1]);
        head.extend_from_slice(b"mdat");
        long(&mut head, end - pieces_at);
        self.file.seek(SeekFrom::Start(pieces_at))?;
        self.file.write_all(&head)?;
        self.file.flush()?;
        rest
    }

    pub fn length(&self) -> u64 {
        self.length
    }

    /// About everything in the file: with all samples in it, or without any where the pieces say that.
    fn put_movie(&self, out: &mut Vec<u8>, is_complete: bool) {
        let tracks = || self.tracks.iter().enumerate().filter(|(_, t)| t.format.is_some());
        let end = |t: &Track| t.in_movie(t.start.unwrap_or(0) + t.duration());
        let duration = if is_complete { tracks().map(|(_, t)| end(t)).max().unwrap_or(0) } else { 0 };
        put(out, b"moov", |out| {
            put_full(out, b"mvhd", 1, 0, |out| {
                long(out, self.created);
                long(out, self.created);
                words(out, [MOVIE_SCALE]);
                long(out, duration);
                words(out, [0x1_0000, 0x0100_0000, 0, 0]); // plays at its own speed, as loud as it is
                words(out, UPRIGHT);
                words(out, [0; 6]);
                words(out, [self.tracks.len() as u32 + 1]);
            });
            for (i, t) in tracks() {
                put(out, b"trak", |out| self.put_track(out, i as u32 + 1, t, if is_complete { end(t) } else { 0 }));
            }
            if !is_complete {
                put(out, b"mvex", |out| {
                    for (i, _) in tracks() {
                        put_full(out, b"trex", 0, 0, |out| words(out, [i as u32 + 1, 1, 0, 0, 0]));
                    }
                });
            }
        });
    }

    fn put_track(&self, out: &mut Vec<u8>, number: u32, t: &Track, end: u64) {
        let (width, height) = if let Some(Format::H264 { width, height, .. }) = t.format { (width, height) } else { (0, 0) };
        put_full(out, b"tkhd", 1, 3, |out| {
            long(out, self.created);
            long(out, self.created);
            words(out, [number, 0]);
            long(out, end);
            words(out, [0, 0, 0, if t.is_video() { 0 } else { 0x0100_0000 }]);
            words(out, UPRIGHT);
            words(out, [u32::from(width) << 16, u32::from(height) << 16]);
        });
        if end > 0
            && let Some(start) = t.start.filter(|&s| s > 0)
        {
            // First nothing, then the whole track.
            let start = t.in_movie(start);
            put(out, b"edts", |out| {
                put_full(out, b"elst", 0, 0, |out| words(out, [2, start as u32, u32::MAX, 0x1_0000, (end - start) as u32, 0, 0x1_0000]));
            });
        }
        put(out, b"mdia", |out| {
            put_full(out, b"mdhd", 1, 0, |out| {
                long(out, self.created);
                long(out, self.created);
                words(out, [t.scale]);
                long(out, if end > 0 { t.duration() } else { 0 });
                words(out, [0x55C4_0000]); // no language
            });
            put_full(out, b"hdlr", 0, 0, |out| {
                words(out, [0]);
                out.extend_from_slice(if t.is_video() { b"vide" } else { b"soun" });
                words(out, [0; 3]);
                out.extend_from_slice(if t.is_video() { b"Video\0" } else { b"Sound\0" });
            });
            put(out, b"minf", |out| {
                if t.is_video() {
                    put_full(out, b"vmhd", 0, 1, |out| words(out, [0, 0]));
                } else {
                    put_full(out, b"smhd", 0, 0, |out| words(out, [0]));
                }
                put(out, b"dinf", |out| {
                    put_full(out, b"dref", 0, 0, |out| {
                        words(out, [1]);
                        put_full(out, b"url ", 0, 1, |_| {}); // in this file
                    });
                });
                put(out, b"stbl", |out| put_samples(out, t, end > 0));
            });
        });
    }
}

/// `is_complete` with all that were written.
fn put_samples(out: &mut Vec<u8>, t: &Track, is_complete: bool) {
    put_full(out, b"stsd", 0, 0, |out| {
        words(out, [1]);
        match &t.format {
            Some(Format::H264 { width, height, setup }) => put(out, b"avc1", |out| {
                words(out, [0, 1, 0, 0, 0, 0, u32::from(*width) << 16 | u32::from(*height)]);
                words(out, [72 << 16, 72 << 16, 0, 1 << 16]); // one frame in a sample
                out.truncate(out.len() - 2);
                out.extend_from_slice(&[0; 32]); // no name
                words(out, [24 << 16 | 0xFFFF]);
                put(out, b"avcC", |out| out.extend_from_slice(setup));
                // The colours of HD television, not with all of their range.
                put(out, b"colr", |out| out.extend_from_slice(b"nclx\0\x01\0\x01\0\x01\0"));
            }),
            Some(Format::Aac { setup }) => put(out, b"mp4a", |out| {
                put_sound(out);
                put_full(out, b"esds", 0, 0, |out| {
                    let n = setup.len() as u8;
                    out.extend_from_slice(&[3, 23 + n, 0, 0, 0]);
                    out.extend_from_slice(&[4, 15 + n, 0x40, 0x15]); // AAC
                    out.extend_from_slice(&[0; 11]); // of no known bit rate
                    out.extend_from_slice(&[5, n]);
                    out.extend_from_slice(setup);
                    out.extend_from_slice(&[6, 1, 2]);
                });
            }),
            Some(Format::Opus) => put(out, b"Opus", |out| {
                put_sound(out);
                put(out, b"dOps", |out| {
                    let [a, b] = OPUS_DELAY.to_be_bytes();
                    out.extend_from_slice(&[0, CHANNELS as u8, a, b]);
                    words(out, [RATE as u32]);
                    out.extend_from_slice(&[0; 3]);
                });
            }),
            None => {}
        }
    });
    let (mut durations, mut keys, mut sizes, mut chunks) = (&t.durations[..], &t.keys[..], &t.sizes[..], &t.chunks[..]);
    if !is_complete {
        (durations, keys, sizes, chunks) = (&[], &[], &[], &[]);
    }
    put_full(out, b"stts", 0, 0, |out| {
        words(out, [durations.len() as u32]);
        durations.iter().for_each(|&(count, each)| words(out, [count, each]));
    });
    if t.is_video() {
        put_full(out, b"stss", 0, 0, |out| {
            words(out, [keys.len() as u32]);
            words(out, keys.iter().copied());
        });
    }
    put_full(out, b"stsc", 0, 0, |out| {
        // Only where their number changes.
        let is_new = |i: usize| i == 0 || chunks[i].1 != chunks[i - 1].1;
        let new = || (0..chunks.len()).filter(|&i| is_new(i));
        words(out, [new().count() as u32]);
        new().for_each(|i| words(out, [i as u32 + 1, chunks[i].1, 1]));
    });
    put_full(out, b"stsz", 0, 0, |out| {
        words(out, [0, sizes.len() as u32]);
        words(out, sizes.iter().copied());
    });
    // Some old players know only the short kind.
    if chunks.last().is_none_or(|c| u32::try_from(c.0).is_ok()) {
        put_full(out, b"stco", 0, 0, |out| {
            words(out, [chunks.len() as u32]);
            words(out, chunks.iter().map(|c| c.0 as u32));
        });
    } else {
        put_full(out, b"co64", 0, 0, |out| {
            words(out, [chunks.len() as u32]);
            chunks.iter().for_each(|c| long(out, c.0));
        });
    }
}

/// What is said first about any kind of sound: 16 bits a sample, and how many of them.
fn put_sound(out: &mut Vec<u8>) {
    words(out, [0, 1, 0, 0, (CHANNELS as u32) << 16 | 16, 0, (RATE as u32) << 16]);
}

/// A box: how long it is, its kind, and what is in it.
fn put(out: &mut Vec<u8>, kind: &[u8; 4], inside: impl FnOnce(&mut Vec<u8>)) {
    let at = out.len();
    words(out, [0]);
    out.extend_from_slice(kind);
    inside(out);
    let length = (out.len() - at) as u32;
    out[at..at + 4].copy_from_slice(&length.to_be_bytes());
}

/// One that says its version too.
fn put_full(out: &mut Vec<u8>, kind: &[u8; 4], version: u8, flags: u32, inside: impl FnOnce(&mut Vec<u8>)) {
    put(out, kind, |out| {
        words(out, [u32::from(version) << 24 | flags]);
        inside(out);
    });
}

fn words(out: &mut Vec<u8>, all: impl IntoIterator<Item = u32>) {
    all.into_iter().for_each(|n| out.extend_from_slice(&n.to_be_bytes()));
}

fn long(out: &mut Vec<u8>, n: u64) {
    out.extend_from_slice(&n.to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn word(data: &[u8], at: usize) -> usize {
        u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize
    }

    /// The boxes that follow each other: their kind, where what is in them begins, and where it ends.
    fn boxes(data: &[u8], mut at: usize, end: usize) -> Vec<(String, usize, usize)> {
        let mut all = Vec::new();
        while at + 8 <= end {
            let (mut length, mut head) = (word(data, at), 8);
            if length == 1 {
                (length, head) = (word(data, at + 12), 16);
            }
            all.push((String::from_utf8_lossy(&data[at + 4..at + 8]).into_owned(), at + head, at + length));
            at += length;
        }
        all
    }

    /// Goes from box to box; `name#2` is the second one of a kind.
    fn find(data: &[u8], path: &str) -> Option<(usize, usize)> {
        path.split('/').try_fold((0, data.len()), |(from, to), step| {
            let (kind, number) = step.split_once('#').map_or((step, 1), |(k, n)| (k, n.parse().unwrap()));
            boxes(data, from, to).into_iter().filter(|b| b.0 == kind).nth(number - 1).map(|b| (b.1, b.2))
        })
    }

    fn picture(i: usize) -> Vec<u8> {
        vec![i as u8; 10 + i % 7]
    }

    fn sound(i: usize) -> Vec<u8> {
        vec![100 + (i % 100) as u8; 5 + i % 3]
    }

    /// 100 pictures at 30 a second, and sound from half a second on.
    fn write<W: Write + Seek>(mp4: &mut Mp4Writer<W>) -> io::Result<()> {
        mp4.describe(VIDEO, Format::H264 { width: 640, height: 360, setup: vec![1, 2, 3] });
        mp4.describe(SOUND, Format::Aac { setup: vec![0x11, 0x90] });
        let mut pieces = 0;
        for i in 0..100 {
            let time = i as i64 * SECOND / 30;
            mp4.add(VIDEO, time, SECOND / 30, i % 60 == 0, &picture(i))?;
            while SECOND / 2 + pieces as i64 * 1024 * SECOND / 48_000 <= time {
                mp4.add(SOUND, SECOND / 2 + pieces as i64 * 1024 * SECOND / 48_000, 1024 * SECOND / 48_000, true, &sound(pieces))?;
                pieces += 1;
            }
        }
        Ok(())
    }

    /// Every sample of a track as the table at the end says.
    fn samples(data: &[u8], track: usize) -> Vec<Vec<u8>> {
        let table = |kind: &str| find(data, &format!("moov/trak#{track}/mdia/minf/stbl/{kind}")).unwrap().0 + 4;
        let (sizes, chunks, counts) = (table("stsz"), table("stco"), table("stsc"));
        let (mut all, mut next) = (Vec::new(), 0);
        for chunk in 0..word(data, chunks) {
            let entry = (0..word(data, counts)).rev().find(|&i| word(data, counts + 4 + i * 12) <= chunk + 1).unwrap();
            let mut at = word(data, chunks + 4 + chunk * 4);
            for _ in 0..word(data, counts + 8 + entry * 12) {
                let size = word(data, sizes + 8 + next * 4);
                all.push(data[at..at + size].to_vec());
                at += size;
                next += 1;
            }
        }
        assert_eq!(next, word(data, sizes + 4));
        all
    }

    #[test]
    fn a_complete_file_is_plain_data_and_one_table_that_finds_everything() {
        let mut mp4 = Mp4Writer::new(Cursor::new(Vec::new()), true);
        write(&mut mp4).unwrap();
        mp4.finish().unwrap();
        let data = mp4.file.get_ref();
        assert_eq!(data.len() as u64, mp4.length());
        let kinds: Vec<String> = boxes(data, 0, data.len()).into_iter().map(|b| b.0).collect();
        assert_eq!(kinds, ["ftyp", "mdat", "moov"]);

        assert_eq!(samples(data, 1), (0..100).map(picture).collect::<Vec<_>>());
        let pieces = samples(data, 2);
        assert_eq!(pieces, (0..pieces.len()).map(sound).collect::<Vec<_>>());
        // All pictures stay equally long, and two of them stand alone.
        let durations = find(data, "moov/trak/mdia/minf/stbl/stts").unwrap().0 + 4;
        assert_eq!([0, 4, 8].map(|i| word(data, durations + i)), [1, 100, 3000]);
        let keys = find(data, "moov/trak/mdia/minf/stbl/stss").unwrap().0 + 4;
        assert_eq!([0, 4, 8].map(|i| word(data, keys + i)), [2, 1, 61]);
        // The sound begins later, so nothing comes first.
        assert_eq!(find(data, "moov/trak/edts"), None);
        let edits = find(data, "moov/trak#2/edts/elst").unwrap().0 + 4;
        assert_eq!([0, 4, 8].map(|i| word(data, edits + i)), [2, 500, u32::MAX as usize]);
        assert_eq!(word(data, find(data, "moov/mvhd").unwrap().0 + 28), 3333);
    }

    #[test]
    fn a_file_that_was_never_completed_says_in_every_piece_what_is_in_it() {
        let mut mp4 = Mp4Writer::new(Cursor::new(Vec::new()), true);
        write(&mut mp4).unwrap();
        let data = mp4.file.get_ref();
        let kinds: Vec<String> = boxes(data, 0, data.len()).into_iter().map(|b| b.0).collect();
        assert_eq!(kinds, ["ftyp", "free", "moov", "moof", "mdat", "moof", "mdat", "moof", "mdat"]);
        assert!(find(data, "moov/mvex/trex#2").is_some());

        let mut shown = 0;
        for piece in 1..=3 {
            let begin = find(data, &format!("moof#{piece}")).unwrap().0 - 8;
            let run = find(data, &format!("moof#{piece}/traf/trun")).unwrap().0 + 4;
            let time = find(data, &format!("moof#{piece}/traf/tfdt")).unwrap().0 + 8;
            assert_eq!(word(data, time), shown * 3000);
            let mut at = begin + word(data, run + 4);
            for i in 0..word(data, run) {
                let [duration, size, flags] = [0, 4, 8].map(|n| word(data, run + 8 + i * 12 + n));
                assert_eq!((duration, &data[at..at + size]), (3000, &picture(shown)[..]));
                assert_eq!(flags as u32 == STANDS_ALONE, shown % 60 == 0);
                at += size;
                shown += 1;
            }
        }
        // All but what is not a whole second yet.
        assert!((70..100).contains(&shown), "{shown}");
    }

    #[test]
    fn sound_that_never_comes_is_left_out() {
        let mut mp4 = Mp4Writer::new(Cursor::new(Vec::new()), true);
        mp4.describe(VIDEO, Format::H264 { width: 640, height: 360, setup: vec![1] });
        for i in 0..200 {
            mp4.add(VIDEO, i * SECOND / 30, SECOND / 30, true, &[7]).unwrap();
        }
        mp4.describe(SOUND, Format::Opus);
        mp4.add(SOUND, 0, SECOND, true, &[8]).unwrap();
        mp4.finish().unwrap();
        let data = mp4.file.get_ref();
        assert_eq!(samples(data, 1).len(), 200);
        assert_eq!(find(data, "moov/trak#2"), None);
    }

    /// A disk with little room.
    struct Small(Cursor<Vec<u8>>, u64);

    impl Write for Small {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            let room = self.1.saturating_sub(self.0.position()) as usize;
            if room == 0 { Err(io::ErrorKind::StorageFull.into()) } else { self.0.write(&data[..data.len().min(room)]) }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Seek for Small {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.0.seek(to)
        }
    }

    #[test]
    fn a_full_disk_leaves_the_pieces_before() {
        let mut whole = Mp4Writer::new(Cursor::new(Vec::new()), true);
        write(&mut whole).unwrap();
        let whole = whole.file.into_inner();
        let second = find(&whole, "moof#2").unwrap().0 - 8;
        for (room, expected) in [
            (0, &[][..]),
            (700, &[]),
            // The second piece does not fit, and neither does the table; then the second piece does not fit, but the table does.
            (second + 100, &["ftyp", "free", "moov", "moof", "mdat"]),
            (whole.len() - 10, &["ftyp", "mdat", "moov"]),
        ] {
            let mut mp4 = Mp4Writer::new(Small(Cursor::new(Vec::new()), room as u64), true);
            assert!(write(&mut mp4).is_err());
            assert!(mp4.finish().is_err());
            let kept = &mp4.file.0.get_ref()[..mp4.length() as usize];
            let kinds: Vec<String> = boxes(kept, 0, kept.len()).into_iter().map(|b| b.0).collect();
            assert_eq!(kinds, expected, "{room}");
            if kinds.last().is_some_and(|k| k == "moov") {
                let pictures = samples(kept, 1);
                assert!(pictures.len() > 50);
                assert_eq!(pictures, (0..pictures.len()).map(picture).collect::<Vec<_>>());
            }
        }
    }
}
