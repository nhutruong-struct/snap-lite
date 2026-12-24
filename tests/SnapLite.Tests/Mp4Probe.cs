using System.Runtime.InteropServices;
using SnapLite.Interop;
using SnapLite.Recording;

namespace SnapLite.Tests;

/// <summary>Media Foundation's source reader, which reads videos back as players on Windows do. Only tests need it.</summary>
internal static unsafe partial class SourceReader
{
    [LibraryImport("mfreadwrite", StringMarshalling = StringMarshalling.Utf16)] private static partial int MFCreateSourceReaderFromURL(string url, nint attributes, out nint reader);

    public static nint Open(string path, nint attributes = 0)
    {
        Com.Check(MFCreateSourceReaderFromURL(path, attributes, out nint reader), "MFCreateSourceReaderFromURL");
        return reader;
    }

    public static Guid GetGuid(nint attributes, in Guid key)
    {
        Guid v;
        fixed (Guid* k = &key) Com.Check(((delegate* unmanaged<nint, Guid*, Guid*, int>)Com.Slot(attributes, 10))(attributes, k, &v), "GetGUID");
        return v;
    }

    public static ulong GetUInt64(nint attributes, in Guid key)
    {
        ulong v;
        fixed (Guid* k = &key) Com.Check(((delegate* unmanaged<nint, Guid*, ulong*, int>)Com.Slot(attributes, 8))(attributes, k, &v), "GetUINT64");
        return v;
    }
}

/// <summary>What a video file contains.</summary>
internal sealed record Mp4Info(Guid VideoFormat, int Width, int Height, int Frames, long FirstFrame, long LastFrameEnd, bool HasAudio, Guid AudioFormat, long AudioStart, long AudioEnd, long Duration)
{
    private const uint FirstVideo = 0xFFFFFFFC, FirstAudio = 0xFFFFFFFD, MediaSource = 0xFFFFFFFF, EndOfStream = 0x2;
    private static readonly Guid DurationKey = new("6c990d33-bb8e-477a-8598-0d5d96fcd88a"); // MF_PD_DURATION

    /// <summary>Counts the frames without decoding them. Media Foundation must be started.</summary>
    public static unsafe Mp4Info Read(string path)
    {
        nint reader = SourceReader.Open(path);
        try
        {
            long duration = 0;
            byte* variant = stackalloc byte[24];
            new Span<byte>(variant, 24).Clear();
            var key = DurationKey;
            if (((delegate* unmanaged<nint, uint, Guid*, byte*, int>)Com.Slot(reader, 12))(reader, MediaSource, &key, variant) == 0) duration = *(long*)(variant + 8);

            nint type = Com.Get(reader, 6, unchecked((nint)FirstVideo), "GetCurrentMediaType video");
            var video = SourceReader.GetGuid(type, Mf.Subtype);
            ulong size = SourceReader.GetUInt64(type, Mf.FrameSize);
            Com.Release(type);

            bool hasAudio = Com.Call(reader, 6, unchecked((nint)FirstAudio), (nint)(&type)) == 0;
            var audio = Guid.Empty;
            if (hasAudio)
            {
                audio = SourceReader.GetGuid(type, Mf.Subtype);
                Com.Release(type);
            }
            var (frames, firstFrame, videoEnd) = Count(reader, FirstVideo);
            var (_, audioStart, audioEnd) = hasAudio ? Count(reader, FirstAudio) : default;
            return new Mp4Info(video, (int)(size >> 32), (int)(uint)size, frames, firstFrame, videoEnd, hasAudio, audio, audioStart, audioEnd, duration);
        }
        finally { Com.Release(reader); }
    }

    /// <summary>When each frame of the picture is shown, without decoding them, from the start or from where a player lands that seeks.</summary>
    public static unsafe List<long> FrameTimes(string path, long from = 0)
    {
        nint reader = SourceReader.Open(path);
        var times = new List<long>();
        try
        {
            Count(reader, FirstVideo, times, from);
            return times;
        }
        finally { Com.Release(reader); }
    }

    private static unsafe (int Count, long Start, long End) Count(nint reader, uint stream, List<long>? times = null, long from = 0)
    {
        // Only this stream, so the reader does not keep the other one's samples waiting.
        Com.Call(reader, 4, unchecked((nint)(int)0xFFFFFFFE), 0); // SetStreamSelection(all, false)
        Com.Call(reader, 4, (nint)stream, 1);
        var start = stackalloc byte[24];
        new Span<byte>(start, 24).Clear();
        *(ushort*)start = 20; // VT_I8
        *(long*)(start + 8) = from;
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
                times?.Add(time);
                count++;
                Com.Release(sample);
            }
            if ((flags & EndOfStream) != 0) return (count, count == 0 ? 0 : start0, end);
        }
    }
}
