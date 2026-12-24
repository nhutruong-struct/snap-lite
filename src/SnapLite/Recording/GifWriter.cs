using System.Runtime.InteropServices;

namespace SnapLite.Recording;

/// <summary>
/// Writes an animated GIF while it is being recorded. Only the part of the picture that changed is stored, and
/// a picture without changes only makes the one before it stay longer, so a quiet screen takes next to no space. Each
/// part has 255 colours of its own: exact when it has no more than that, as most of an app's window does, else the
/// ones that stand best for all (median cut).
/// </summary>
internal sealed unsafe class GifWriter : IDisposable
{
    /// <summary>Smooth enough to follow the pointer; the format knows no more than 256 colours and little compression.</summary>
    public const int Fps = 15;
    private const int MaxColors = 255, MaxDelay = 65_000; // hundredths of a second; the format allows 65535

    private readonly FileStream _file;
    private readonly int _width, _height;
    private readonly byte[] _indices;
    private readonly LzwEncoder _lzw = new();
    private readonly Colors _colors = new();
    private uint* _shown, _next;
    private bool _finished;

    /// <summary>The last picture that changed: written once it is known how long it stays.</summary>
    private readonly MemoryStream _waiting = new();
    /// <summary>Which of its colours stands for pixels that stay as they are.</summary>
    private byte _transparent;
    /// <summary>How many hundredths of a second have been written, so that rounding does not add up.</summary>
    private long _written;

    public GifWriter(string path, int width, int height)
    {
        (_width, _height) = (width, height);
        _indices = new byte[width * height];
        _file = new FileStream(path, FileMode.Create, FileAccess.Write, FileShare.Read, 64 * 1024);
        nuint bytes = (nuint)width * (nuint)height * 4;
        _shown = (uint*)NativeMemory.Alloc(bytes);
        _next = (uint*)NativeMemory.Alloc(bytes);

        _file.Write("GIF89a"u8);
        Write16(_file, width);
        Write16(_file, height);
        _file.Write([0x70, 0, 0]); // no colours for all pictures, 8 bits per colour
        _file.Write([0x21, 0xFF, 11]);
        _file.Write("NETSCAPE2.0"u8);
        _file.Write([3, 1, 0, 0, 0]); // starts again for ever
    }

    /// <summary>Adds the picture of a moment.</summary>
    /// <param name="fill">Gets rows of 0xAARRGGBB pixels to fill, and the bytes per row.</param>
    /// <param name="time">Since the start, in 100 ns units.</param>
    public void Write(Mp4Writer.FillPixels fill, long time)
    {
        fill((byte*)_next, _width * 4);
        bool first = _waiting.Length == 0;
        var part = first ? new RectI(0, 0, _width, _height) : Changed();
        if (part.IsEmpty) return;
        if (!first) WriteWaiting(time);
        Encode(part, first);
        uint* free = _shown;
        _shown = _next;
        _next = free;
    }

    /// <summary>The smallest rectangle with everything that is not as it is shown.</summary>
    private RectI Changed()
    {
        ReadOnlySpan<uint> Row(uint* pixels, int y) => new(pixels + (long)y * _width, _width);
        int top = 0, bottom = _height;
        while (top < bottom && Row(_shown, top).SequenceEqual(Row(_next, top))) top++;
        if (top == bottom) return default;
        while (Row(_shown, bottom - 1).SequenceEqual(Row(_next, bottom - 1))) bottom--;
        int left = _width, right = 0;
        for (int y = top; y < bottom; y++)
        {
            ReadOnlySpan<uint> a = Row(_shown, y), b = Row(_next, y);
            int same = a[..left].CommonPrefixLength(b);
            left = Math.Min(left, same);
            int x = _width;
            while (x > right && a[x - 1] == b[x - 1]) x--;
            right = Math.Max(right, x);
        }
        return new RectI(left, top, right, bottom);
    }

    private void Encode(RectI r, bool first)
    {
        // Pixels that stay as they are become transparent, which packs best.
        _colors.Start();
        for (int y = r.T; y < r.B; y++)
        {
            uint* next = _next + (long)y * _width, shown = first ? null : _shown + (long)y * _width;
            for (int x = r.L; x < r.R; x++) if (shown == null || next[x] != shown[x]) _colors.Add(next[x]);
        }
        _colors.Finish();
        int n = 0;
        for (int y = r.T; y < r.B; y++)
        {
            uint* next = _next + (long)y * _width, shown = first ? null : _shown + (long)y * _width;
            for (int x = r.L; x < r.R; x++) _indices[n++] = shown == null || next[x] != shown[x] ? _colors.IndexOf(next[x]) : (byte)_colors.Count;
        }

        int bits = 1;
        while (1 << bits < _colors.Count + 1) bits++;
        _waiting.SetLength(0);
        _waiting.WriteByte(0x2C);
        foreach (int v in (ReadOnlySpan<int>)[r.L, r.T, r.Width, r.Height]) Write16(_waiting, v);
        _waiting.WriteByte((byte)(0x80 | bits - 1)); // its own colours follow
        for (int i = 0; i < 1 << bits; i++)
        {
            uint c = i < _colors.Count ? _colors[i] : 0;
            _waiting.Write([(byte)(c >> 16), (byte)(c >> 8), (byte)c]);
        }
        _lzw.Encode(_indices.AsSpan(0, n), Math.Max(2, bits), _waiting);
        _transparent = (byte)_colors.Count;
    }

    /// <summary>Writes the picture that has been shown until now.</summary>
    private void WriteWaiting(long until)
    {
        long end = Math.Max(until / 100_000, _written + 2); // many programs show anything shorter much longer
        long left = end - _written;
        _written = end;
        WriteDelay((int)Math.Min(left, MaxDelay), _transparent);
        _waiting.WriteTo(_file);
        // Longer than a picture can stay: go on with pictures that change nothing.
        while ((left -= MaxDelay) > 0)
        {
            WriteDelay((int)Math.Min(left, MaxDelay), 0);
            _file.Write([0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0x80, 0, 0, 0, 0, 0, 0, 2, 2, 0x44, 1, 0]);
        }
        _file.Flush(); // what is there so far plays, whatever happens to this process
    }

    private void WriteDelay(int hundredths, byte transparent)
    {
        _file.Write([0x21, 0xF9, 4, 1 << 2 | 1]); // stays when the next one comes, has a transparent colour
        Write16(_file, hundredths);
        _file.Write([transparent, 0]);
    }

    private static void Write16(Stream s, int value) => s.Write([(byte)value, (byte)(value >> 8)]);

    /// <summary>Writes the last picture and the end of the file. Can be called again.</summary>
    /// <param name="time">When the recording ended, in 100 ns units since the start.</param>
    public void Finish(long time)
    {
        if (_finished) return;
        _finished = true;
        if (_waiting.Length > 0) WriteWaiting(time);
        _file.WriteByte(0x3B);
        _file.Dispose();
    }

    public void Dispose()
    {
        _finished = true;
        try { _file.Dispose(); }
        catch (IOException) { } // the disk is full, which was reported
        NativeMemory.Free(_shown);
        NativeMemory.Free(_next);
        _shown = _next = null;
    }

    /// <summary>Chooses at most 255 colours for a set of pixels.</summary>
    internal sealed class Colors
    {
        private const int Cells = 1 << 16, Slots = 1024;
        private struct Cell { public uint Count, R, G, B; }

        private readonly uint[] _palette = new uint[MaxColors];
        // While there are few colours: each one, found by its hash.
        private readonly uint[] _keys = new uint[Slots];
        private readonly byte[] _values = new byte[Slots];
        private bool _exact;
        // Else all pixels, counted in cells of similar colours, and the palette entry of each cell.
        private readonly Cell[] _cells = new Cell[Cells];
        private readonly byte[] _entry = new byte[Cells];

        public int Count { get; private set; }
        public uint this[int i] => _palette[i];

        public void Start()
        {
            (Count, _exact) = (0, true);
            Array.Clear(_keys);
            Array.Clear(_cells);
        }

        private static int CellOf(uint c) => (int)(c >> 8 & 0xF800 | c >> 5 & 0x7E0 | c >> 3 & 0x1F);
        private static int SlotOf(uint c) => (int)((c & 0xFFFFFF) * 2654435761u >> 22);

        public void Add(uint c)
        {
            ref var cell = ref _cells[CellOf(c)];
            cell.Count++;
            cell.R += c >> 16 & 255;
            cell.G += c >> 8 & 255;
            cell.B += c & 255;
            if (!_exact) return;
            uint key = c | 0xFF000000; // an empty slot is 0
            int slot = SlotOf(c);
            for (; _keys[slot] != 0; slot = (slot + 1) % Slots) if (_keys[slot] == key) return;
            if (Count == MaxColors) { _exact = false; return; }
            _keys[slot] = key;
            _values[slot] = (byte)Count;
            _palette[Count++] = key;
        }

        public byte IndexOf(uint c)
        {
            if (!_exact) return _entry[CellOf(c)];
            int slot = SlotOf(c);
            while (_keys[slot] != (c | 0xFF000000)) slot = (slot + 1) % Slots;
            return _values[slot];
        }

        /// <summary>To be called after all pixels were added.</summary>
        public void Finish()
        {
            if (_exact) return;
            var used = new List<int>();
            for (int i = 0; i < Cells; i++) if (_cells[i].Count > 0) used.Add(i);
            int[] cells = [.. used], keys = new int[cells.Length];

            // Cut the box with the most to gain in two, at the median of its longest side, until there are enough.
            var boxes = new PriorityQueue<(int From, int To, int Shift, int Mask), double>();
            void AddBox(int from, int to)
            {
                int side = 0, shift = 0, mask = 0;
                ulong count = 0;
                foreach (var (s, m, unit) in (ReadOnlySpan<(int, int, int)>)[(5, 63, 4), (11, 31, 8), (0, 31, 8)]) // green first, to which eyes are most sensitive
                {
                    int min = int.MaxValue, max = 0;
                    for (int i = from; i < to; i++)
                    {
                        int v = cells[i] >> s & m;
                        (min, max) = (Math.Min(min, v), Math.Max(max, v));
                    }
                    if ((max - min) * unit > side) (side, shift, mask) = ((max - min) * unit, s, m);
                }
                for (int i = from; i < to; i++) count += _cells[cells[i]].Count;
                // By the square root of the pixels: a small button should keep its colour beside a large photo.
                boxes.Enqueue((from, to, shift, mask), side == 0 ? 0 : -side * (double)side * Math.Sqrt(count));
            }
            AddBox(0, cells.Length);
            while (boxes.Count < MaxColors && boxes.TryPeek(out var box, out double gain) && gain < 0)
            {
                boxes.Dequeue();
                ulong count = 0, half = 0;
                for (int i = box.From; i < box.To; i++)
                {
                    keys[i] = cells[i] >> box.Shift & box.Mask;
                    count += _cells[cells[i]].Count;
                }
                Array.Sort(keys, cells, box.From, box.To - box.From);
                int cut = box.From;
                while (cut < box.To - 1 && half + _cells[cells[cut]].Count <= count / 2) half += _cells[cells[cut++]].Count;
                // Not between two cells with the same value, and with something on both sides.
                while (cut > box.From && keys[cut - 1] == keys[cut]) cut--;
                if (cut == box.From) while (keys[cut] == keys[box.From]) cut++;
                AddBox(box.From, cut);
                AddBox(cut, box.To);
            }

            Count = 0;
            foreach (var (box, _) in boxes.UnorderedItems)
            {
                ulong n = 0, r = 0, g = 0, b = 0;
                for (int i = box.From; i < box.To; i++)
                {
                    ref var cell = ref _cells[cells[i]];
                    (n, r, g, b) = (n + cell.Count, r + cell.R, g + cell.G, b + cell.B);
                    _entry[cells[i]] = (byte)Count;
                }
                _palette[Count++] = 0xFF000000 | (uint)((r + n / 2) / n) << 16 | (uint)((g + n / 2) / n) << 8 | (uint)((b + n / 2) / n);
            }
        }
    }

    /// <summary>The compression of GIF: LZW with codes that get longer, in blocks of up to 255 bytes.</summary>
    internal sealed class LzwEncoder
    {
        private const int Slots = 1 << 14, MaxCodes = 4096;
        private readonly int[] _keys = new int[Slots];
        private readonly ushort[] _codes = new ushort[Slots];
        private readonly byte[] _block = new byte[256];
        private int _blockLength, _bits;
        private uint _buffer;

        public void Encode(ReadOnlySpan<byte> indices, int minBits, Stream to)
        {
            int clear = 1 << minBits, next = clear + 2, size = minBits + 1;
            (_blockLength, _bits, _buffer) = (0, 0, 0);
            to.WriteByte((byte)minBits);
            Array.Fill(_keys, -1);
            Put(clear, size, to);
            int prefix = indices[0];
            foreach (byte index in indices[1..])
            {
                int key = prefix << 8 | index, slot = (int)((uint)key * 2654435761u >> 18);
                while (_keys[slot] != key && _keys[slot] != -1) slot = (slot + 1) % Slots;
                if (_keys[slot] == key) { prefix = _codes[slot]; continue; }
                Put(prefix, size, to);
                if (next < MaxCodes)
                {
                    (_keys[slot], _codes[slot]) = (key, (ushort)next);
                    if (next++ == 1 << size) size++;
                }
                else
                {
                    Put(clear, size, to);
                    Array.Fill(_keys, -1);
                    (next, size) = (clear + 2, minBits + 1);
                }
                prefix = index;
            }
            Put(prefix, size, to);
            // The decoder has added a code for that one too, which may have made the codes longer.
            if (next == 1 << size && size < 12) size++;
            Put(clear + 1, size, to);
            if (_bits > 0) PutByte((byte)_buffer, to);
            Flush(to);
            to.WriteByte(0);
        }

        private void Put(int code, int size, Stream to)
        {
            _buffer |= (uint)code << _bits;
            for (_bits += size; _bits >= 8; _bits -= 8)
            {
                PutByte((byte)_buffer, to);
                _buffer >>= 8;
            }
        }

        private void PutByte(byte b, Stream to)
        {
            _block[++_blockLength] = b;
            if (_blockLength == 255) Flush(to);
        }

        private void Flush(Stream to)
        {
            if (_blockLength == 0) return;
            _block[0] = (byte)_blockLength;
            to.Write(_block, 0, _blockLength + 1);
            _blockLength = 0;
        }
    }
}
