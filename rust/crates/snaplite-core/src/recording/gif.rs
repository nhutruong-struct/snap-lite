//! Writes an animated GIF while it is being recorded. Only the part of the picture that changed is stored, and a picture
//! without changes only makes the one before it stay longer, so a quiet screen takes next to no space. Each part has 255
//! colours of its own: exact when it has no more than that, as most of an app's window does, else the ones that stand
//! best for all (median cut).

use std::io::{self, Write};

use crate::geometry::Rect;

const MAX_COLORS: usize = 255;
/// In hundredths of a second; the format allows 65535.
const MAX_DELAY: i64 = 65_000;
/// A pixel that is never seen. Colours have no top byte.
const HOLE: u32 = 1 << 24;

/// The frame rate is [`GIF_FPS`](super::setup::GIF_FPS). What is written is flushed after every picture, so that the file
/// plays even when its end is never written.
pub struct GifWriter<W: Write> {
    file: W,
    width: i32,
    height: i32,
    indices: Vec<u8>,
    lzw: LzwEncoder,
    colors: Colors,
    shown: Vec<u32>,
    next: Vec<u32>,
    /// The pixels that are transparent all the time, by their number.
    holes: Vec<usize>,
    /// The last picture that changed: written once it is known how long it stays.
    waiting: Vec<u8>,
    /// Which of its colours stands for pixels that stay as they are.
    transparent: u8,
    /// How many hundredths of a second have been written, so that rounding does not add up.
    written: i64,
}

fn push16(to: &mut Vec<u8>, value: i32) {
    to.extend_from_slice(&(value as u16).to_le_bytes());
}

impl<W: Write> GifWriter<W> {
    pub fn new(mut file: W, width: i32, height: i32) -> io::Result<Self> {
        let mut head = b"GIF89a".to_vec();
        push16(&mut head, width);
        push16(&mut head, height);
        head.extend_from_slice(&[0x70, 0, 0]); // no colours for all pictures, 8 bits per colour
        head.extend_from_slice(&[0x21, 0xFF, 11]);
        head.extend_from_slice(b"NETSCAPE2.0");
        head.extend_from_slice(&[3, 1, 0, 0, 0]); // starts again for ever
        file.write_all(&head)?;
        let pixels = width.max(0) as usize * height.max(0) as usize;
        Ok(Self {
            file,
            width,
            height,
            indices: vec![0; pixels],
            lzw: LzwEncoder::new(),
            colors: Colors::new(),
            shown: vec![0; pixels],
            next: vec![0; pixels],
            holes: Vec::new(),
            waiting: Vec::new(),
            transparent: 0,
            written: 0,
        })
    }

    /// Leaves out these pixels of all pictures.
    pub fn with_holes(mut self, holes: Vec<usize>) -> Self {
        holes.iter().for_each(|&i| self.shown[i] = HOLE);
        Self { holes, ..self }
    }

    /// Adds the picture of a moment. `fill` gets the rows to fill, without gaps between them; `time` is since the start, in
    /// 100 ns units.
    pub fn write(&mut self, time: i64, fill: impl FnOnce(&mut [u32])) -> io::Result<()> {
        fill(&mut self.next);
        // The top byte means nothing and must not count as a change.
        self.next.iter_mut().for_each(|p| *p &= 0x00FF_FFFF);
        self.holes.iter().for_each(|&i| self.next[i] = HOLE);
        let first = self.waiting.is_empty();
        let part = if first { Rect::new(0, 0, self.width, self.height) } else { self.changed() };
        if part.is_empty() {
            return Ok(());
        }
        if !first {
            self.write_waiting(time)?;
        }
        self.encode(part, first);
        std::mem::swap(&mut self.shown, &mut self.next);
        Ok(())
    }

    /// The smallest rectangle with everything that is not as it is shown.
    fn changed(&self) -> Rect {
        let width = self.width as usize;
        let rows = || self.shown.chunks_exact(width).zip(self.next.chunks_exact(width));
        let Some(top) = rows().position(|(a, b)| a != b) else { return Rect::default() };
        let bottom = self.height as usize - rows().rev().position(|(a, b)| a != b).unwrap_or(0);
        let (mut left, mut right) = (width, 0);
        for (a, b) in rows().skip(top).take(bottom - top) {
            left = a[..left].iter().zip(b).position(|(x, y)| x != y).unwrap_or(left);
            let mut x = width;
            while x > right && a[x - 1] == b[x - 1] {
                x -= 1;
            }
            right = right.max(x);
        }
        Rect::new(left as i32, top as i32, right as i32, bottom as i32)
    }

    fn encode(&mut self, r: Rect, first: bool) {
        let (width, l, w) = (self.width as usize, r.l as usize, r.width() as usize);
        let rows = (r.t as usize..r.b as usize).map(|y| y * width + l..y * width + l + w);
        // Pixels that stay as they are become transparent, which packs best.
        self.colors.start();
        for row in rows.clone() {
            for (&next, &shown) in self.next[row.clone()].iter().zip(&self.shown[row]) {
                if first && next != HOLE || next != shown {
                    self.colors.add(next);
                }
            }
        }
        self.colors.finish();
        let count = self.colors.count;
        let transparent = count as u8;
        let mut n = 0;
        for row in rows {
            let to = &mut self.indices[n..n + w];
            for ((index, &next), &shown) in to.iter_mut().zip(&self.next[row.clone()]).zip(&self.shown[row]) {
                *index = if first && next != HOLE || next != shown { self.colors.index_of(next) } else { transparent };
            }
            n += w;
        }

        let mut bits = 1;
        while 1 << bits < count + 1 {
            bits += 1;
        }
        self.waiting.clear();
        self.waiting.push(0x2C);
        for v in [r.l, r.t, r.width(), r.height()] {
            push16(&mut self.waiting, v);
        }
        self.waiting.push(0x80 | (bits - 1)); // its own colours follow
        for i in 0..1 << bits {
            let c = if i < count { self.colors.palette[i] } else { 0 };
            self.waiting.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        }
        self.lzw.encode(&self.indices[..n], bits.max(2), &mut self.waiting);
        self.transparent = transparent;
    }

    /// Writes the picture that has been shown until now.
    fn write_waiting(&mut self, until: i64) -> io::Result<()> {
        let end = (until / 100_000).max(self.written + 2); // many programs show anything shorter much longer
        let mut left = end - self.written;
        self.written = end;
        self.write_delay(left.min(MAX_DELAY), self.transparent)?;
        self.file.write_all(&self.waiting)?;
        // Longer than a picture can stay: go on with pictures that change nothing.
        loop {
            left -= MAX_DELAY;
            if left <= 0 {
                break;
            }
            self.write_delay(left.min(MAX_DELAY), 0)?;
            self.file.write_all(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0x80, 0, 0, 0, 0, 0, 0, 2, 2, 0x44, 1, 0])?;
        }
        self.file.flush() // what is there so far plays, whatever happens to this process
    }

    fn write_delay(&mut self, hundredths: i64, transparent: u8) -> io::Result<()> {
        let [low, high] = (hundredths as u16).to_le_bytes();
        // Stays when the next one comes, has a transparent colour.
        self.file.write_all(&[0x21, 0xF9, 4, 1 << 2 | 1, low, high, transparent, 0])
    }

    /// Writes the last picture and the end of the file, and hands the file back. `time` is when the recording ended, in
    /// 100 ns units since the start.
    pub fn finish(mut self, time: i64) -> io::Result<W> {
        if !self.waiting.is_empty() {
            self.write_waiting(time)?;
        }
        self.file.write_all(&[0x3B])?;
        self.file.flush()?;
        Ok(self.file)
    }
}

const CELLS: usize = 1 << 16;
/// Of the hash table for exact colours.
const SLOTS: usize = 1024;

#[derive(Clone, Copy, Default)]
struct Cell {
    count: u32,
    r: u32,
    g: u32,
    b: u32,
}

/// A range of the used cells, the side along which it is cut, and how much there is to gain by that: the more negative,
/// the more.
struct ColorBox {
    from: usize,
    to: usize,
    shift: u32,
    mask: u32,
    gain: f64,
}

fn cell_of(c: u32) -> usize {
    (c >> 8 & 0xF800 | c >> 5 & 0x7E0 | c >> 3 & 0x1F) as usize
}

fn slot_of(c: u32) -> usize {
    ((c & 0x00FF_FFFF).wrapping_mul(2_654_435_761) >> 22) as usize
}

/// Chooses at most 255 colours for a set of pixels.
struct Colors {
    palette: [u32; MAX_COLORS],
    count: usize,
    // While there are few colours: each one, found by its hash.
    keys: [u32; SLOTS],
    values: [u8; SLOTS],
    exact: bool,
    // Else all pixels, counted in cells of similar colours, and the palette entry of each cell.
    cells: Box<[Cell]>,
    entry: Box<[u8]>,
    used: Vec<u32>,
}

impl Colors {
    fn new() -> Self {
        Self {
            palette: [0; MAX_COLORS],
            count: 0,
            keys: [0; SLOTS],
            values: [0; SLOTS],
            exact: true,
            cells: vec![Cell::default(); CELLS].into_boxed_slice(),
            entry: vec![0; CELLS].into_boxed_slice(),
            used: Vec::new(),
        }
    }

    fn start(&mut self) {
        (self.count, self.exact) = (0, true);
        self.keys.fill(0);
        self.cells.fill(Cell::default());
    }

    fn add(&mut self, c: u32) {
        let cell = &mut self.cells[cell_of(c)];
        cell.count += 1;
        cell.r += c >> 16 & 255;
        cell.g += c >> 8 & 255;
        cell.b += c & 255;
        if !self.exact {
            return;
        }
        let key = c | 0xFF00_0000; // an empty slot is 0
        let mut slot = slot_of(c);
        while self.keys[slot] != 0 {
            if self.keys[slot] == key {
                return;
            }
            slot = (slot + 1) % SLOTS;
        }
        if self.count == MAX_COLORS {
            self.exact = false;
            return;
        }
        self.keys[slot] = key;
        self.values[slot] = self.count as u8;
        self.palette[self.count] = key;
        self.count += 1;
    }

    fn index_of(&self, c: u32) -> u8 {
        if !self.exact {
            return self.entry[cell_of(c)];
        }
        let mut slot = slot_of(c);
        while self.keys[slot] != c | 0xFF00_0000 {
            slot = (slot + 1) % SLOTS;
        }
        self.values[slot]
    }

    fn color_box(&self, from: usize, to: usize) -> ColorBox {
        let cells = &self.used[from..to];
        let (mut side, mut shift, mut mask) = (0, 0, 0);
        for (s, m, unit) in [(5, 63, 4), (11, 31, 8), (0, 31, 8)] {
            // green first, to which eyes are most sensitive
            let (mut min, mut max) = (u32::MAX, 0);
            for &cell in cells {
                let v = cell >> s & m;
                (min, max) = (min.min(v), max.max(v));
            }
            if max.saturating_sub(min) * unit > side {
                (side, shift, mask) = ((max - min) * unit, s, m);
            }
        }
        let count: u64 = cells.iter().map(|&cell| self.cells[cell as usize].count as u64).sum();
        // By the square root of the pixels: a small button should keep its colour beside a large photo.
        let gain = if side == 0 { 0.0 } else { -(side as f64) * side as f64 * (count as f64).sqrt() };
        ColorBox { from, to, shift, mask, gain }
    }

    /// To be called after all pixels were added.
    fn finish(&mut self) {
        if self.exact {
            return;
        }
        self.used.clear();
        self.used.extend((0..CELLS as u32).filter(|&i| self.cells[i as usize].count > 0));

        // Cut the box with the most to gain in two, at the median of its longest side, until there are enough.
        let mut boxes = Vec::with_capacity(MAX_COLORS);
        boxes.push(self.color_box(0, self.used.len()));
        while boxes.len() < MAX_COLORS {
            let best = boxes.iter().enumerate().min_by(|a, b| a.1.gain.total_cmp(&b.1.gain));
            let Some((index, _)) = best.filter(|(_, b)| b.gain < 0.0) else { break };
            let ColorBox { from, to, shift, mask, .. } = boxes.swap_remove(index);
            let key = |cell: u32| cell >> shift & mask;
            self.used[from..to].sort_unstable_by_key(|&cell| key(cell));
            let pixels = |i: usize| self.cells[self.used[i] as usize].count as u64;
            let count: u64 = (from..to).map(pixels).sum();
            let (mut cut, mut half) = (from, 0);
            while cut < to - 1 && half + pixels(cut) <= count / 2 {
                half += pixels(cut);
                cut += 1;
            }
            // Not between two cells with the same value, and with something on both sides.
            while cut > from && key(self.used[cut - 1]) == key(self.used[cut]) {
                cut -= 1;
            }
            if cut == from {
                while key(self.used[cut]) == key(self.used[from]) {
                    cut += 1;
                }
            }
            boxes.push(self.color_box(from, cut));
            boxes.push(self.color_box(cut, to));
        }

        self.count = 0;
        for b in &boxes {
            let (mut n, mut r, mut g, mut blue) = (0u64, 0u64, 0u64, 0u64);
            for &index in &self.used[b.from..b.to] {
                let cell = self.cells[index as usize];
                n += cell.count as u64;
                r += cell.r as u64;
                g += cell.g as u64;
                blue += cell.b as u64;
                self.entry[index as usize] = self.count as u8;
            }
            let mean = |sum: u64| ((sum + n / 2) / n) as u32;
            self.palette[self.count] = 0xFF00_0000 | mean(r) << 16 | mean(g) << 8 | mean(blue);
            self.count += 1;
        }
    }
}

const CODE_SLOTS: usize = 1 << 14;
const MAX_CODES: i32 = 4096;

/// The compression of GIF: LZW with codes that get longer, in blocks of up to 255 bytes.
struct LzwEncoder {
    keys: Box<[i32]>,
    codes: Box<[u16]>,
    block: [u8; 256],
    block_length: usize,
    bits: u32,
    buffer: u32,
}

impl LzwEncoder {
    fn new() -> Self {
        Self {
            keys: vec![0; CODE_SLOTS].into_boxed_slice(),
            codes: vec![0; CODE_SLOTS].into_boxed_slice(),
            block: [0; 256],
            block_length: 0,
            bits: 0,
            buffer: 0,
        }
    }

    /// `indices` must not be empty.
    fn encode(&mut self, indices: &[u8], min_bits: u8, to: &mut Vec<u8>) {
        let clear = 1i32 << min_bits;
        let (mut next, mut size) = (clear + 2, min_bits as u32 + 1);
        (self.block_length, self.bits, self.buffer) = (0, 0, 0);
        to.push(min_bits);
        self.keys.fill(-1);
        self.put(clear, size, to);
        let mut prefix = indices[0] as i32;
        for &index in &indices[1..] {
            let key = prefix << 8 | index as i32;
            let mut slot = ((key as u32).wrapping_mul(2_654_435_761) >> 18) as usize;
            while self.keys[slot] != key && self.keys[slot] != -1 {
                slot = (slot + 1) % CODE_SLOTS;
            }
            if self.keys[slot] == key {
                prefix = self.codes[slot] as i32;
                continue;
            }
            self.put(prefix, size, to);
            if next < MAX_CODES {
                (self.keys[slot], self.codes[slot]) = (key, next as u16);
                if next == 1 << size {
                    size += 1;
                }
                next += 1;
            } else {
                self.put(clear, size, to);
                self.keys.fill(-1);
                (next, size) = (clear + 2, min_bits as u32 + 1);
            }
            prefix = index as i32;
        }
        self.put(prefix, size, to);
        // The decoder has added a code for that one too, which may have made the codes longer.
        if next == 1 << size && size < 12 {
            size += 1;
        }
        self.put(clear + 1, size, to);
        if self.bits > 0 {
            self.put_byte(self.buffer as u8, to);
        }
        self.flush(to);
        to.push(0);
    }

    fn put(&mut self, code: i32, size: u32, to: &mut Vec<u8>) {
        self.buffer |= (code as u32) << self.bits;
        self.bits += size;
        while self.bits >= 8 {
            self.put_byte(self.buffer as u8, to);
            self.buffer >>= 8;
            self.bits -= 8;
        }
    }

    fn put_byte(&mut self, b: u8, to: &mut Vec<u8>) {
        self.block_length += 1;
        self.block[self.block_length] = b;
        if self.block_length == 255 {
            self.flush(to);
        }
    }

    fn flush(&mut self, to: &mut Vec<u8>) {
        if self.block_length == 0 {
            return;
        }
        self.block[0] = self.block_length as u8;
        to.extend_from_slice(&self.block[..=self.block_length]);
        self.block_length = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::clock::SECOND;

    const HUNDREDTH: i64 = SECOND / 100;

    /// What a viewer lets shine through.
    const NEVER_DRAWN: u32 = u32::MAX;

    /// A GIF as a viewer shows it, read as far as the file goes.
    struct Gif {
        width: usize,
        height: usize,
        /// How long each picture stays, in hundredths of a second.
        delays: Vec<u32>,
        frames: Vec<Vec<u32>>,
    }

    fn take<'a>(data: &mut &'a [u8], n: usize) -> &'a [u8] {
        let (head, rest) = data.split_at(n);
        *data = rest;
        head
    }

    fn word(data: &mut &[u8]) -> u32 {
        let b = take(data, 2);
        b[0] as u32 | (b[1] as u32) << 8
    }

    fn blocks(data: &mut &[u8]) -> Vec<u8> {
        let mut all = Vec::new();
        loop {
            let length = take(data, 1)[0] as usize;
            if length == 0 {
                return all;
            }
            all.extend_from_slice(take(data, length));
        }
    }

    fn decompress(bytes: &[u8], min_bits: u32) -> Vec<u8> {
        let clear = 1usize << min_bits;
        let start: Vec<Vec<u8>> = (0..clear + 2).map(|i| vec![i as u8]).collect();
        let (mut table, mut size, mut previous) = (start.clone(), min_bits + 1, None::<usize>);
        let (mut buffer, mut bits, mut at, mut out) = (0u32, 0, 0, Vec::new());
        loop {
            while bits < size {
                buffer |= (bytes[at] as u32) << bits;
                at += 1;
                bits += 8;
            }
            let code = (buffer & ((1 << size) - 1)) as usize;
            buffer >>= size;
            bits -= size;
            if code == clear {
                (table, size, previous) = (start.clone(), min_bits + 1, None);
                continue;
            }
            if code == clear + 1 {
                return out;
            }
            if let Some(p) = previous {
                assert!(code <= table.len(), "code {code} of {}", table.len());
                if table.len() < 4096 {
                    let first = if code == table.len() { table[p][0] } else { table[code][0] };
                    let mut new = table[p].clone();
                    new.push(first);
                    table.push(new);
                    if table.len() == 1 << size && size < 12 {
                        size += 1;
                    }
                }
            }
            out.extend_from_slice(&table[code]);
            previous = Some(code);
        }
    }

    fn read(mut data: &[u8]) -> Gif {
        let data = &mut data;
        assert_eq!(take(data, 6), b"GIF89a");
        let (width, height) = (word(data) as usize, word(data) as usize);
        take(data, 3);
        let mut gif = Gif { width, height, delays: Vec::new(), frames: Vec::new() };
        let mut canvas = vec![NEVER_DRAWN; width * height];
        let mut transparent = None;
        while let Some((&kind, rest)) = data.split_first() {
            *data = rest;
            match kind {
                0x3B => break,
                0x21 => {
                    if take(data, 1)[0] == 0xF9 {
                        let b = blocks(data);
                        gif.delays.push(b[1] as u32 | (b[2] as u32) << 8);
                        transparent = (b[0] & 1 != 0).then_some(b[3]);
                    } else {
                        blocks(data);
                    }
                }
                _ => {
                    assert_eq!(kind, 0x2C);
                    let (l, t) = (word(data) as usize, word(data) as usize);
                    let (w, h) = (word(data) as usize, word(data) as usize);
                    let flags = take(data, 1)[0];
                    let palette = take(data, 3 << ((flags & 7) + 1));
                    let min_bits = take(data, 1)[0] as u32;
                    let indices = decompress(&blocks(data), min_bits);
                    assert_eq!(indices.len(), w * h);
                    for (i, &index) in indices.iter().enumerate() {
                        if Some(index) != transparent {
                            let c = &palette[index as usize * 3..];
                            canvas[(t + i / w) * width + l + i % w] = (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
                        }
                    }
                    gif.frames.push(canvas.clone());
                }
            }
        }
        gif
    }

    fn picture(pixels: &[u32]) -> impl FnOnce(&mut [u32]) + '_ {
        move |rows| {
            for (to, from) in rows.iter_mut().zip(pixels) {
                *to = 0xFF00_0000 | from;
            }
        }
    }

    #[test]
    fn pictures_with_few_colours_come_back_exactly_and_stay_as_long_as_they_were_shown() {
        let (width, height) = (200usize, 120usize);
        // Up to 250 colours, and a box that moves in one corner only.
        let frames: Vec<Vec<u32>> = (0..4)
            .map(|f| {
                (0..width * height)
                    .map(|i| {
                        let (x, y) = (i % width, i / width);
                        if x >= 20 + f * 5 && x < 40 + f * 5 && (30..50).contains(&y) {
                            0xFF2020 + f as u32
                        } else {
                            ((x / 2 % 50 * 5) as u32) << 16 | ((y / 24 * 50) as u32) << 8 | 0x33
                        }
                    })
                    .collect()
            })
            .collect();
        let mut writer = GifWriter::new(Vec::new(), width as i32, height as i32).unwrap();
        // The same picture again and again must not take space, only time.
        for (at, f) in [(0, 0), (7, 0), (13, 1), (20, 2), (27, 2), (33, 2), (100, 3)] {
            writer.write(at * HUNDREDTH, picture(&frames[f])).unwrap();
        }
        let gif = read(&writer.finish(150 * HUNDREDTH).unwrap());
        assert_eq!((gif.width, gif.height), (width, height));
        assert_eq!(gif.delays, [13, 7, 80, 50]);
        assert_eq!(gif.frames, frames);
    }

    #[test]
    fn holes_are_transparent_in_every_picture_and_never_count_as_a_change() {
        let holes = vec![0, 1, 10, 99];
        let mut writer = GifWriter::new(Vec::new(), 10, 10).unwrap().with_holes(holes.clone());
        // Black is a colour like any other.
        let frames = [vec![0u32; 100], (0..100).map(|i| i * 900).collect::<Vec<_>>()];
        writer.write(0, picture(&frames[0])).unwrap();
        let mut only_holes = frames[0].clone();
        holes.iter().for_each(|&i| only_holes[i] = 0x12_3456);
        writer.write(5 * HUNDREDTH, picture(&only_holes)).unwrap();
        writer.write(10 * HUNDREDTH, picture(&frames[1])).unwrap();
        let gif = read(&writer.finish(20 * HUNDREDTH).unwrap());
        assert_eq!(gif.delays, [10, 10]);
        for (shown, frame) in gif.frames.iter().zip(&frames) {
            for (i, &pixel) in shown.iter().enumerate() {
                assert_eq!(pixel, if holes.contains(&i) { NEVER_DRAWN } else { frame[i] }, "{i}");
            }
        }
    }

    /// The numbers of the generator that .NET has for a seed, so that the pictures are the ones the limits were set with.
    struct Random {
        seeds: [i32; 56],
        a: usize,
        b: usize,
    }

    impl Random {
        fn new(seed: i32) -> Self {
            let mut seeds = [0i32; 56];
            let (mut mj, mut mk, mut ii) = (161_803_398 - seed.abs(), 1, 0);
            seeds[55] = mj;
            for _ in 1..55 {
                ii = (ii + 21) % 55;
                seeds[ii] = mk;
                mk = mj - mk;
                if mk < 0 {
                    mk += i32::MAX;
                }
                mj = seeds[ii];
            }
            for _ in 1..5 {
                for i in 1..56 {
                    seeds[i] = seeds[i].wrapping_sub(seeds[1 + (i + 30) % 55]);
                    if seeds[i] < 0 {
                        seeds[i] = seeds[i].wrapping_add(i32::MAX);
                    }
                }
            }
            Self { seeds, a: 0, b: 21 }
        }

        fn next(&mut self, below: i32) -> u32 {
            self.a = self.a % 55 + 1;
            self.b = self.b % 55 + 1;
            let mut v = self.seeds[self.a] - self.seeds[self.b];
            if v == i32::MAX {
                v -= 1;
            }
            if v < 0 {
                v += i32::MAX;
            }
            self.seeds[self.a] = v;
            (v as f64 * (1.0 / i32::MAX as f64) * below as f64) as u32
        }
    }

    #[test]
    fn many_colours_are_replaced_by_close_ones_and_a_long_run_of_codes_is_read_back() {
        let (width, height) = (640usize, 360usize);
        let mut random = Random::new(5);
        // A photo-like half: a smooth field with noise, which fills the table of codes over and over.
        let first: Vec<u32> = (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                if x < 320 {
                    ((x * 255 / 320) as u32) << 16 | ((y * 255 / height) as u32) << 8 | (120 + random.next(16))
                } else if x < 480 {
                    0xFFFFFF
                } else {
                    0x1B1E24
                }
            })
            .collect();
        let mut second = first.clone();
        for (i, p) in second.iter_mut().enumerate() {
            if (101..500).contains(&(i % width)) && (91..200).contains(&(i / width)) {
                *p = random.next(1 << 24) & 0x3F3FFF;
            }
        }
        let mut writer = GifWriter::new(Vec::new(), width as i32, height as i32).unwrap();
        writer.write(0, picture(&first)).unwrap();
        writer.write(10 * HUNDREDTH, picture(&second)).unwrap();
        let gif = read(&writer.finish(20 * HUNDREDTH).unwrap());
        assert_eq!(gif.frames.len(), 2);
        for (expected, actual, limit) in [(&first, &gif.frames[0], 9.0), (&second, &gif.frames[1], 14.0)] {
            let mut sum = 0.0;
            for (e, a) in expected.iter().zip(actual) {
                for shift in [0, 8, 16] {
                    sum += ((e >> shift & 255) as f64 - (a >> shift & 255) as f64).powi(2);
                }
            }
            let error = (sum / expected.len() as f64 / 3.0).sqrt();
            assert!(error < limit, "off by {error:.1} on average");
        }
        // Large plain areas keep their colour although a photo beside them needs most of the palette.
        assert_eq!((gif.frames[0][10 * width + 400], gif.frames[0][10 * width + 600]), (0xFFFFFF, 0x1B1E24));
        // What did not change is still there.
        assert_eq!(gif.frames[0][10 * width + 10], gif.frames[1][10 * width + 10]);
    }

    #[test]
    fn a_picture_that_stays_for_longer_than_the_format_allows_is_continued() {
        let mut writer = GifWriter::new(Vec::new(), 16, 16).unwrap();
        writer.write(0, picture(&[0; 256])).unwrap();
        let gif = read(&writer.finish(150_000 * HUNDREDTH).unwrap()); // 25 minutes
        assert_eq!(gif.delays, [65_000, 65_000, 20_000]);
        assert!(gif.frames.iter().all(|f| f.iter().all(|&p| p == 0)));
    }

    #[test]
    fn a_file_whose_end_is_missing_still_plays() {
        let mut pixels = vec![0; 64 * 64];
        let mut file = Vec::new();
        {
            let mut writer = GifWriter::new(&mut file, 64, 64).unwrap();
            for f in 0..5 {
                pixels[..64 * 10 * (f + 1)].fill(0x101010 * f as u32);
                writer.write(f as i64 * 7 * HUNDREDTH, picture(&pixels)).unwrap();
            }
        } // as when the process ends without finishing
        assert_eq!(read(&file).frames.len(), 4); // all but the last, whose time was not known yet
    }

    #[test]
    fn the_top_byte_is_not_a_change() {
        let mut writer = GifWriter::new(Vec::new(), 8, 8).unwrap();
        writer.write(0, |rows| rows.fill(0x0012_3456)).unwrap();
        writer.write(10 * HUNDREDTH, |rows| rows.fill(0xFF12_3456)).unwrap();
        let gif = read(&writer.finish(20 * HUNDREDTH).unwrap());
        assert_eq!((gif.delays, gif.frames.len()), (vec![20], 1));
    }
}
