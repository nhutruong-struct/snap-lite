namespace SnapLite.Recording;

/// <summary>
/// The part of the screen that is recorded and the size of the video. H.264 with 4:2:0 colour needs even sizes, and
/// encoders accept at most 4096×2304 (level 5.1): larger areas are reduced to fit. Areas smaller than Full HD are
/// enlarged to it by whole numbers, each pixel becoming 2×2, 3×3 and so on: a player that fills the screen then has
/// little left to blur, and colours, of which H.264 keeps one for every 2×2 pixels, stay as sharp as the screen's.
/// </summary>
internal readonly record struct VideoPlan(RectI Source, int Width, int Height)
{
    public const int MaxWidth = 4096, MaxHeight = 2304, FullWidth = 1920, FullHeight = 1080, MinSize = 32;

    public bool IsEnlarged => Width > Source.Width;
    public bool IsReduced => Width < Source.Width || Height < Source.Height;
    /// <summary>How often the area can be halved without getting smaller than the video.</summary>
    public int Halvings
    {
        get
        {
            int n = 0;
            while (Source.Width >> (n + 1) >= Width && Source.Height >> (n + 1) >= Height) n++;
            return n;
        }
    }
    /// <summary>The same without enlarging, for encoders to which every pixel is work for the processor.</summary>
    public VideoPlan NotEnlarged() => IsEnlarged ? new VideoPlan(Source, Source.Width, Source.Height) : this;

    /// <summary>For a GIF: as on the screen, or reduced to Full HD, beyond which such files become too large to send.</summary>
    public VideoPlan ForGif() => Source.Width > FullWidth || Source.Height > FullHeight ? Reduce(Source, FullWidth, FullHeight) : NotEnlarged();

    private static VideoPlan Reduce(RectI source, int maxWidth, int maxHeight)
    {
        int width = source.Width, height = source.Height;
        bool wide = (long)width * maxHeight > (long)height * maxWidth;
        return new VideoPlan(source,
            wide ? maxWidth : Math.Max(MinSize, (int)((long)width * maxHeight / height) & ~1),
            wide ? Math.Max(MinSize, (int)((long)height * maxWidth / width) & ~1) : maxHeight);
    }

    /// <param name="area">What the user chose, in screen pixels.</param>
    /// <param name="bounds">The monitor it is on; a tiny area grows inside it to the smallest size encoders accept.</param>
    public static VideoPlan For(RectI area, RectI bounds)
    {
        area = area.Intersect(bounds);
        if (area.Width < MinSize || area.Height < MinSize)
        {
            int w = Math.Min(Math.Max(area.Width, MinSize), bounds.Width), h = Math.Min(Math.Max(area.Height, MinSize), bounds.Height);
            int x = Math.Clamp(area.L + (area.Width - w) / 2, bounds.L, bounds.R - w), y = Math.Clamp(area.T + (area.Height - h) / 2, bounds.T, bounds.B - h);
            area = RectI.FromSize(x, y, w, h);
        }
        var source = RectI.FromSize(area.L, area.T, area.Width & ~1, area.Height & ~1);
        int width = source.Width, height = source.Height;
        if (width > MaxWidth || height > MaxHeight) return Reduce(source, MaxWidth, MaxHeight);
        int full = Math.Min((FullWidth + width - 1) / width, (FullHeight + height - 1) / height); // one side at least is Full HD
        int times = Math.Max(1, Math.Min(full, Math.Min(MaxWidth / width, MaxHeight / height)));
        return new VideoPlan(source, width * times, height * times);
    }

    /// <summary>
    /// Bits per second for encoders that cannot keep a constant quality: 0.2 bit per pixel and frame, so that text is
    /// sharp again soon after the screen changed.
    /// </summary>
    public static uint Bitrate(int width, int height, int fps) => (uint)Math.Clamp((long)width * height * fps / 5, 2_000_000, 80_000_000);
}

/// <summary>
/// Gives each frame its slot on a constant frame rate. Times are in 100 ns units since the recording started.
/// Slots that are late are made up for. When there are many, the frames before those left out stay for longer, so that
/// what follows is in its place: a file with a hole in it would play everything after the hole too early.
/// </summary>
internal sealed class FrameClock(int fps)
{
    private int _late;

    public int Fps { get; } = fps;
    /// <summary>The next slot to fill.</summary>
    public long Next { get; private set; }
    /// <summary>How many slots got no frame of their own.</summary>
    public long Skipped { get; private set; }
    /// <summary>How many slots late the clock may be and still fill them all.</summary>
    private int Few => Math.Max(1, Fps / 10);
    /// <summary>How many slots late it may be and still fill some of them.</summary>
    private int Many => Fps * 2;

    public long TimeOf(long slot) => slot * 10_000_000 / Fps;
    /// <param name="slots">How many slots a frame stays.</param>
    public long DurationOf(long slot, int slots = 1) => TimeOf(slot + slots) - TimeOf(slot);

    /// <summary>How long it is until the next slot is due; zero when it is.</summary>
    public long Wait(long elapsed) => elapsed * Fps / 10_000_000 >= Next ? 0 : TimeOf(Next) - elapsed;

    /// <summary>
    /// The slot to fill now that one is due, and how many slots its frame stays. A few late ones are all filled. Of
    /// more, every other one is, and fewer still when that does not help for a while, because the encoder is too slow
    /// for all of them. After seconds without a single frame, one stays for all that time.
    /// </summary>
    public (long Slot, int Slots) Take(long elapsed)
    {
        long slot = Next, behind = elapsed * Fps / 10_000_000 - slot;
        int slots = 1;
        if (behind <= Few) _late = 0;
        else slots = (int)Math.Min(behind, behind > Many ? behind : 2 + _late++ / (1 + Fps / 2));
        Next += slots;
        Skipped += slots - 1;
        return (slot, slots);
    }
}

/// <summary>
/// How a recording ended, sent from the recorder process to the tray app. <see cref="CutShort"/>: an error stopped
/// it after frames were written, which are in the file. <see cref="NoMediaFoundation"/>: Windows has no Media
/// Foundation (N editions without the Media Feature Pack), so nothing can be recorded.
/// </summary>
internal enum RecordingEnd { Saved, DisplayChanged, DiskFull, Failed, NothingRecorded, CutShort, NoMediaFoundation }

/// <summary>What the user is told about a recording that goes ahead anyway: sound that could not be recorded, a smaller video.</summary>
[Flags]
internal enum RecordingIssues { None = 0, NoSpeakers = 1, NoMicrophone = 2, MicrophoneBlocked = 4, AudioFailed = 8, Reduced = 16 }

internal static class IssueText
{
    private static IEnumerable<(RecordingIssues Issue, string Short, string Long)> All =>
    [
        (RecordingIssues.NoSpeakers, Strings.NoSpeakers, Strings.NoSpeakersText),
        (RecordingIssues.NoMicrophone, Strings.NoMicrophone, Strings.NoMicrophoneText),
        (RecordingIssues.MicrophoneBlocked, Strings.MicrophoneBlocked, Strings.MicrophoneBlockedText),
        (RecordingIssues.AudioFailed, Strings.AudioFailed, Strings.AudioFailedText),
        (RecordingIssues.Reduced, Strings.Reduced, Strings.ReducedText),
    ];

    /// <summary>For the recording bar, or null when all is well.</summary>
    public static string? Short(RecordingIssues issues) =>
        issues == RecordingIssues.None ? null : string.Join(", ", All.Where(a => issues.HasFlag(a.Issue)).Select(a => a.Short));

    /// <summary>For the notification at the end, one line per problem.</summary>
    public static string Long(RecordingIssues issues) => string.Join("\n", All.Where(a => issues.HasFlag(a.Issue)).Select(a => a.Long));
}
