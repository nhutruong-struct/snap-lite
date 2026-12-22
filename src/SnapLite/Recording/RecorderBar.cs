using SnapLite.App;
using SnapLite.Imaging;

namespace SnapLite.Recording;

/// <summary>Where the parts of the small bar shown while recording go, relative to its top left corner.</summary>
internal sealed class RecorderBarLayout
{
    public RectI Panel { get; }
    public RectI Dot { get; }
    public RectI Time { get; }
    public RectI Note { get; }
    public RectI Stop { get; }
    public string? NoteText { get; }
    public int FontSize { get; }
    public float Scale { get; }

    public RecorderBarLayout(string? note, float scale)
    {
        Scale = scale;
        FontSize = (int)(13 * scale);
        NoteText = note;
        int pad = (int)(5 * scale), height = (int)(28 * scale), gap = (int)(10 * scale), dot = (int)(10 * scale);
        int x = pad + (int)(8 * scale);
        Dot = RectI.FromSize(x, pad + (height - dot) / 2, dot, dot);
        x = Dot.R + (int)(8 * scale);
        int time = Math.Max(TextPainter.MeasureWidth("00:00:00", FontSize), TextPainter.MeasureWidth(Strings.SavingVideo, FontSize));
        Time = RectI.FromSize(x, pad, Math.Max(time, TextPainter.MeasureWidth(Strings.PreparingVideo, FontSize)), height);
        x = Time.R + gap;
        if (note != null)
        {
            Note = RectI.FromSize(x, pad, TextPainter.MeasureWidth(note, FontSize), height);
            x = Note.R + gap;
        }
        Stop = RectI.FromSize(x, pad, (int)(36 * scale) + TextPainter.MeasureWidth(Strings.Stop, FontSize), height);
        Panel = new RectI(0, 0, Stop.R + pad, height + 2 * pad);
    }

    /// <summary>What the bar shows where the time goes: preparing until the first frame, saving once stopped.</summary>
    /// <param name="elapsed">Since the first frame, or null before it.</param>
    public static string TimeText(TimeSpan? elapsed, bool stopping) =>
        stopping ? Strings.SavingVideo : elapsed is { } e ? Elapsed(e) : Strings.PreparingVideo;

    /// <summary>
    /// Above the recorded area, else below it, else inside at the top. It is left out of the video in any case, so
    /// this is only about not covering what the user wants to watch.
    /// </summary>
    public static PointI Place(RectI panel, RectI area, RectI monitor, float scale)
    {
        int gap = (int)(8 * scale);
        int x = Math.Clamp(area.L + (area.Width - panel.Width) / 2, monitor.L, Math.Max(monitor.L, monitor.R - panel.Width));
        int y = area.T - gap - panel.Height;
        if (y < monitor.T) y = area.B + gap + panel.Height <= monitor.B ? area.B + gap : Math.Max(monitor.T, area.T) + gap;
        return new PointI(x, y);
    }

    public static string Elapsed(TimeSpan time) => $"{(int)time.TotalHours:00}:{time.Minutes:00}:{time.Seconds:00}";

    public const uint Background = 0xFF1E2329;
    private const uint Fill = Background, Border = 0xFF3C444D, Hover = 0xFF343C46, Red = 0xFFFF3B30, Ink = 0xFFE8EDF2, NoteInk = 0xFFFFD60A;

    public void Paint(Surface s, string time, bool blinkOn, bool hoverStop)
    {
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            g.RoundRect(Panel, 7 * Scale, Fill, Border);
            if (hoverStop) g.RoundRect(Stop, 5 * Scale, Hover);
            if (blinkOn) g.FillEllipse(Red, Dot.L, Dot.T, Dot.Width, Dot.Height);
            else g.Ellipse(Red, 1.5f * Scale, Dot.L + Scale, Dot.T + Scale, Dot.Width - 2 * Scale, Dot.Height - 2 * Scale);
            float square = 10 * Scale;
            g.RoundRect(RectI.FromSize(Stop.L + (int)(12 * Scale), Stop.T + (int)((Stop.Height - square) / 2), (int)square, (int)square), 2 * Scale, Red);
        }
        int Y(RectI r) => r.T + (r.Height - TextPainter.LineHeight(FontSize)) / 2;
        TextPainter.Draw(s, time, Time.L, Y(Time), FontSize, Ink);
        if (NoteText != null) TextPainter.Draw(s, NoteText, Note.L, Y(Note), FontSize, NoteInk);
        TextPainter.Draw(s, Strings.Stop, Stop.L + (int)(29 * Scale), Y(Stop), FontSize, Ink);
    }
}

/// <summary>The tray icon shown while recording: a red dot with a light ring, so it shows on dark and light taskbars.</summary>
internal static class RecordingDot
{
    /// <param name="pixels">Top-down rows of <paramref name="size"/> straight (not premultiplied) 0xAARRGGBB pixels.</param>
    public static void Draw(Span<uint> pixels, int size)
    {
        float c = size / 2f, outer = size * 0.47f, inner = size * 0.36f;
        for (int y = 0; y < size; y++)
            for (int x = 0; x < size; x++)
            {
                float d = MathF.Sqrt((x + 0.5f - c) * (x + 0.5f - c) + (y + 0.5f - c) * (y + 0.5f - c));
                float alpha = Math.Clamp(outer - d + 0.5f, 0, 1), red = Math.Clamp(inner - d + 0.5f, 0, 1);
                // Red inside, white in the ring, blended across the edge between them.
                uint r = 255, g = (uint)(255 * (1 - red) + 0x3B * red), b = (uint)(255 * (1 - red) + 0x30 * red);
                pixels[y * size + x] = ((uint)(alpha * 255 + 0.5f) << 24) | (r << 16) | (g << 8) | b;
            }
    }
}
