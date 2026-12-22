using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>What a video file contains, read back with Media Foundation's source reader (as players on Windows do).</summary>
internal sealed record Mp4Info(Guid VideoFormat, int Width, int Height, int Frames, long FirstFrame, long LastFrameEnd, bool HasAudio, Guid AudioFormat, long AudioStart, long AudioEnd, long Duration)
{
    private const uint FirstVideo = 0xFFFFFFFC, FirstAudio = 0xFFFFFFFD, MediaSource = 0xFFFFFFFF, EndOfStream = 0x2;

    /// <summary>Counts the frames without decoding them. Media Foundation must be started.</summary>
    public static unsafe Mp4Info Read(string path)
    {
        Com.Check(Mf.MFCreateSourceReaderFromURL(path, 0, out nint reader), "MFCreateSourceReaderFromURL");
        try
        {
            long duration = 0;
            byte* variant = stackalloc byte[24];
            new Span<byte>(variant, 24).Clear();
            var key = Mf.Duration;
            if (((delegate* unmanaged<nint, uint, Guid*, byte*, int>)Com.Slot(reader, 12))(reader, MediaSource, &key, variant) == 0) duration = *(long*)(variant + 8);

            nint type = Com.Get(reader, 6, unchecked((nint)FirstVideo), "GetCurrentMediaType video");
            var video = Mf.GetGuid(type, Mf.Subtype);
            Mf.TryGetUInt64(type, Mf.FrameSize, out ulong size);
            Com.Release(type);

            bool hasAudio = Com.Call(reader, 6, unchecked((nint)FirstAudio), (nint)(&type)) == 0;
            var audio = Guid.Empty;
            if (hasAudio)
            {
                audio = Mf.GetGuid(type, Mf.Subtype);
                Com.Release(type);
            }
            var (frames, firstFrame, videoEnd) = Count(reader, FirstVideo);
            var (_, audioStart, audioEnd) = hasAudio ? Count(reader, FirstAudio) : default;
            return new Mp4Info(video, (int)(size >> 32), (int)(uint)size, frames, firstFrame, videoEnd, hasAudio, audio, audioStart, audioEnd, duration);
        }
        finally { Com.Release(reader); }
    }

    private static unsafe (int Count, long Start, long End) Count(nint reader, uint stream)
    {
        // Only this stream, so the reader does not keep the other one's samples waiting.
        Com.Call(reader, 4, unchecked((nint)(int)0xFFFFFFFE), 0); // SetStreamSelection(all, false)
        Com.Call(reader, 4, (nint)stream, 1);
        var start = stackalloc byte[24];
        new Span<byte>(start, 24).Clear();
        *(ushort*)start = 20; // VT_I8, position 0
        var none = Guid.Empty;
        ((delegate* unmanaged<nint, Guid*, byte*, int>)Com.Slot(reader, 8))(reader, &none, start); // SetCurrentPosition

        int count = 0;
        long start0 = long.MaxValue, end = 0;
        while (true)
        {
            uint actual, flags;
            long time;
            nint sample;
            Com.Check(((delegate* unmanaged<nint, uint, uint, uint*, uint*, long*, nint*, int>)Com.Slot(reader, 9))(reader, stream, 0, &actual, &flags, &time, &sample), "ReadSample");
            if (sample != 0)
            {
                long duration;
                ((delegate* unmanaged<nint, long*, int>)Com.Slot(sample, 37))(sample, &duration);
                end = Math.Max(end, time + duration);
                start0 = Math.Min(start0, time);
                count++;
                Com.Release(sample);
            }
            if ((flags & EndOfStream) != 0) return (count, count == 0 ? 0 : start0, end);
        }
    }
}
