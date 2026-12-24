using System.Buffers.Binary;

namespace SnapLite.Recording;

/// <summary>
/// Puts right how long the frames of a finished fragmented MP4 stay. Such a file has only the lengths of its frames,
/// not their times. After slots that got no frame, those lengths are right in some places and wrong in others, depending
/// on where a fragment ended; the picture then runs ahead of the sound for the rest of the video.
/// </summary>
internal static class Mp4Lengths
{
    private const int LengthGiven = 0x100;

    /// <param name="track">The number of the video in the file.</param>
    /// <param name="fps">Slots per second.</param>
    /// <param name="stays">The frames that stay for more than one slot, counted from zero and in order.</param>
    public static void Apply(string path, uint track, int fps, IReadOnlyList<(long Frame, int Slots)> stays)
    {
        using var file = new FileStream(path, FileMode.Open, FileAccess.ReadWrite);
        var firstFrames = new Dictionary<long, long>(); // of the fragments, by their place in the file
        long frame = 0, slot = 0, scale = 0;
        int next = 0;
        var head = new byte[16];
        for (long at = 0, size; at + 8 <= file.Length; at += size)
        {
            file.Position = at;
            int read = file.ReadAtLeast(head, 8, throwOnEndOfStream: false);
            size = BinaryPrimitives.ReadUInt32BigEndian(head);
            if (size == 1 && read == 16) size = BinaryPrimitives.ReadInt64BigEndian(head.AsSpan(8));
            if (size < 8 || at + size > file.Length) return;
            string kind = Kind(head);
            if (kind is not ("moov" or "moof" or "mfra")) continue;

            // None of them holds pictures, so they are small.
            var box = new byte[size];
            file.Position = at;
            file.ReadExactly(box);
            var inside = box.AsMemory(8);
            if (kind == "moov")
            {
                scale = TimeScale(inside);
                if (scale == 0) return;
                continue;
            }
            if (kind == "moof")
            {
                firstFrames[at] = frame;
                foreach (var part in Boxes(inside, "traf"))
                    if (Boxes(part, "tfhd") is [var about, ..] && Number(about, 4) == track)
                        foreach (var run in Boxes(part, "trun")) SetLengths(run.Span);
            }
            else foreach (var index in Boxes(inside, "tfra")) SetTimes(index.Span);
            file.Position = at;
            file.Write(box);
        }

        long TimeOf(long slot) => slot * scale / fps;

        long TimeScale(Memory<byte> movie)
        {
            foreach (var part in Boxes(movie, "trak"))
                if (Boxes(part, "tkhd") is [var about, ..] && Boxes(part, "mdia") is [var media, ..] && Boxes(media, "mdhd") is [var times, ..]
                    && Number(about, about.Span[0] == 1 ? 20 : 12) == track)
                    return Number(times, times.Span[0] == 1 ? 20 : 12);
            return 0;
        }

        void SetLengths(Span<byte> run)
        {
            int flags = BinaryPrimitives.ReadInt32BigEndian(run) & 0xFFFFFF, count = BinaryPrimitives.ReadInt32BigEndian(run[4..]);
            // The length comes first of what is said about each frame.
            int first = 8 + ((flags & 1) != 0 ? 4 : 0) + ((flags & 4) != 0 ? 4 : 0), each = 4 * System.Numerics.BitOperations.PopCount((uint)flags & 0xF00);
            for (int i = 0; i < count; i++, frame++)
            {
                long end = slot + (next < stays.Count && stays[next].Frame == frame ? stays[next++].Slots : 1);
                if ((flags & LengthGiven) != 0) BinaryPrimitives.WriteUInt32BigEndian(run[(first + i * each)..], (uint)(TimeOf(end) - TimeOf(slot)));
                slot = end;
            }
        }

        // Where players that seek find the time of some frames, in order.
        void SetTimes(Span<byte> index)
        {
            if (BinaryPrimitives.ReadUInt32BigEndian(index[4..]) != track) return;
            bool wide = index[0] == 1;
            int sizes = BinaryPrimitives.ReadInt32BigEndian(index[8..]), count = BinaryPrimitives.ReadInt32BigEndian(index[12..]);
            int numbers = 2 + (sizes >> 4 & 3) + (sizes >> 2 & 3), last = 1 + (sizes & 3), pair = wide ? 16 : 8, each = pair + numbers + last;
            long more = 0;
            int stay = 0;
            for (int i = 0; i < count; i++)
            {
                var entry = index.Slice(16 + i * each, each);
                long at = wide ? BinaryPrimitives.ReadInt64BigEndian(entry[8..]) : BinaryPrimitives.ReadUInt32BigEndian(entry[4..]), number = 0;
                foreach (byte b in entry[(pair + numbers)..]) number = number << 8 | b;
                if (!firstFrames.TryGetValue(at, out long shown)) continue;
                shown += number - 1; // counted from one
                for (; stay < stays.Count && stays[stay].Frame < shown; stay++) more += stays[stay].Slots - 1;
                if (wide) BinaryPrimitives.WriteInt64BigEndian(entry, TimeOf(shown + more));
                else BinaryPrimitives.WriteUInt32BigEndian(entry, (uint)TimeOf(shown + more));
            }
        }
    }

    private static uint Number(Memory<byte> box, int at) => BinaryPrimitives.ReadUInt32BigEndian(box.Span[at..]);
    private static string Kind(ReadOnlySpan<byte> box) => System.Text.Encoding.ASCII.GetString(box[4..8]);

    /// <summary>What is inside the boxes of a kind.</summary>
    private static List<Memory<byte>> Boxes(Memory<byte> inside, string kind)
    {
        var found = new List<Memory<byte>>();
        for (int i = 0; i + 8 <= inside.Length;)
        {
            int length = BinaryPrimitives.ReadInt32BigEndian(inside.Span[i..]);
            if (length < 8 || i + length > inside.Length) break;
            if (Kind(inside.Span[i..]) == kind) found.Add(inside[(i + 8)..(i + length)]);
            i += length;
        }
        return found;
    }
}
