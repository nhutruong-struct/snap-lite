using SnapLite.App;
using SnapLite.Imaging;
using SnapLite.Overlay;

namespace SnapLite.Recording;

/// <summary>What the recorder is doing, as its bar shows it. Preparing includes the countdown; asking is about discarding.</summary>
internal enum RecorderState { Preparing, Recording, Paused, Asking, Saving }

internal enum RecorderButton { None, Move, Pause, Stop, Discard }

/// <summary>
/// The bar shown while recording, relative to its top left corner: the time, then buttons that look like those of the
/// bar before it (<see cref="RecordBar"/>), icons of one size whose tooltips say what they do.
/// </summary>
internal sealed class RecorderBarLayout
{
    public RectI Panel { get; }
    /// <summary>Shows that the bar can be moved out of the way. All of it but the buttons can be dragged; this says so.</summary>
    public RectI Grip { get; }
    public RectI Dot { get; }
    public RectI Time { get; }
    public RectI Note { get; }
    /// <summary>The line between what is said and the buttons.</summary>
    public RectI Divider { get; }
    /// <summary>Pauses the recording, or goes on with a paused one.</summary>
    public RectI Pause { get; }
    /// <summary>Stops the recording, or cancels it before the first frame.</summary>
    public RectI Stop { get; }
    /// <summary>Stops without keeping the video, after a question.</summary>
    public RectI Discard { get; }
    public string? NoteText { get; }
    /// <summary>Of the words, and of the numbers of the time.</summary>
    public int FontSize { get; }
    public int TimeSize { get; }
    public float Scale { get; }

    public RecorderBarLayout(string? note, float scale)
    {
        (Scale, NoteText, FontSize, TimeSize) = (scale, note, (int)(13 * scale), (int)(18 * scale));
        int pad = (int)(Bar.Pad * scale), cell = (int)(Bar.Cell * scale), divider = 2 * pad + 1, gap = (int)(12 * scale), dot = (int)(12 * scale);
        Grip = RectI.FromSize(pad, pad, (int)(26 * scale), cell);
        Dot = RectI.FromSize(Grip.R + (int)(7 * scale), pad + (cell - dot) / 2, dot, dot);
        // Wide enough for everything that is shown there, so that nothing moves while recording.
        int time = Math.Max(TextPainter.MeasureWidth("00:00:00", TimeSize), Math.Max(TextPainter.MeasureWidth(Strings.SavingVideo, FontSize), TextPainter.MeasureWidth(Strings.PreparingVideo, FontSize)));
        Time = RectI.FromSize(Dot.R + (int)(10 * scale), pad, time, cell);
        int x = Time.R + gap;
        if (note != null)
        {
            Note = RectI.FromSize(x, pad, TextPainter.MeasureWidth(note, FontSize), cell);
            x = Note.R + gap;
        }
        Divider = RectI.FromSize(x, 3 * pad, 1, cell - 4 * pad);
        Pause = RectI.FromSize(x - pad + divider, pad, cell, cell);
        Stop = Pause.Offset(cell, 0);
        Discard = Stop.Offset(cell, 0);
        Panel = new RectI(0, 0, Discard.R + pad, cell + 2 * pad);
    }

    /// <summary>The button at a point, if it does something now.</summary>
    public RecorderButton ButtonAt(PointI p, RecorderState state)
    {
        if (Grip.Contains(p)) return RecorderButton.Move;
        if (CanStop(state) && Stop.Contains(p)) return RecorderButton.Stop;
        if (!IsRunning(state)) return RecorderButton.None;
        return Pause.Contains(p) ? RecorderButton.Pause : Discard.Contains(p) ? RecorderButton.Discard : RecorderButton.None;
    }

    public RectI RectOf(RecorderButton button) => button switch { RecorderButton.Move => Grip, RecorderButton.Pause => Pause, RecorderButton.Stop => Stop, RecorderButton.Discard => Discard, _ => default };

    /// <summary>Whether there is a video that can be paused or discarded.</summary>
    private static bool IsRunning(RecorderState state) => state is RecorderState.Recording or RecorderState.Paused;
    private static bool CanStop(RecorderState state) => IsRunning(state) || state == RecorderState.Preparing;

    /// <summary>What a button does now, with the shortcut that does the same.</summary>
    public static string TipOf(RecorderButton button, RecorderState state, Hotkey stop, Hotkey pause)
    {
        static string With(string text, Hotkey key) => key.IsSet ? $"{text} ({key})" : text;
        return button switch
        {
            RecorderButton.Move => Strings.MoveBar,
            RecorderButton.Pause => With(state == RecorderState.Paused ? Strings.Resume : Strings.Pause, pause),
            RecorderButton.Stop => With(state == RecorderState.Preparing ? Strings.CancelRecording : Strings.StopAndSave, stop),
            RecorderButton.Discard => Strings.DiscardVideo,
            _ => "",
        };
    }

    /// <summary>What the bar shows where the time goes: preparing until the first frame, saving once stopped.</summary>
    /// <param name="elapsed">The length of the video so far.</param>
    public static string TimeText(RecorderState state, TimeSpan elapsed) => state switch
    {
        RecorderState.Preparing => Strings.PreparingVideo,
        RecorderState.Saving => Strings.SavingVideo,
        _ => Elapsed(elapsed),
    };

    /// <summary>
    /// Where the bar before it was, so that the buttons do not jump away: below the recorded area, else above it, else
    /// inside at the bottom. Only the taskbar stays free, because it is needed while recording.
    /// </summary>
    /// <param name="work">The monitor without its taskbar.</param>
    public static PointI Place(RectI panel, RectI area, RectI work, float scale)
    {
        var place = UiButtons.Place(area, work, (int)(10 * scale), panel.Width, panel.Height);
        return new PointI(place.L, place.T);
    }

    public static string Elapsed(TimeSpan time) => $"{(int)time.TotalHours:00}:{time.Minutes:00}:{time.Seconds:00}";

    public void Paint(Surface s, RecorderState state, TimeSpan elapsed, RecorderButton hover)
    {
        bool paused = state is RecorderState.Paused or RecorderState.Asking, running = IsRunning(state), words = state is RecorderState.Preparing or RecorderState.Saving;
        float icon = Bar.IconUnit * Scale;
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            g.RoundRect(Panel, 8 * Scale, Bar.Fill, Bar.Border);
            if (hover == RecorderButton.Move) Bar.Tile(g, Grip, Scale, Bar.Hover);
            Icons.Draw(g, Glyph.Grip, Grip, hover == RecorderButton.Move ? Bar.Ink : Bar.InkDim, icon * 0.9f);
            // The dot blinks while recording and stands still while paused.
            if (state == RecorderState.Recording && elapsed.Milliseconds >= 500)
                g.Ellipse(Bar.Red, 1.5f * Scale, Dot.L + Scale, Dot.T + Scale, Dot.Width - 2 * Scale, Dot.Height - 2 * Scale);
            else g.FillEllipse(paused ? Bar.Yellow : Bar.Red, Dot.L, Dot.T, Dot.Width, Dot.Height);

            // Lit like a choice that is on in the bar before: the recording stands still until this is pressed again.
            if (state == RecorderState.Paused) Bar.Tile(g, Pause, Scale, Bar.AccentTint);
            if (hover == RecorderButton.Pause) Bar.Tile(g, Pause, Scale, state == RecorderState.Paused ? Bar.AccentTint : Bar.Hover);
            Icons.Draw(g, paused ? Glyph.Play : Glyph.Pause, Pause, !running ? Bar.InkOff : paused ? Bar.Accent : Bar.Ink, icon);
            Bar.Tile(g, Stop, Scale, !CanStop(state) ? Bar.Hover : hover == RecorderButton.Stop ? Bar.RedHover : Bar.RedFill);
            Icons.Draw(g, state == RecorderState.Preparing ? Glyph.Close : Glyph.Stop, Stop, CanStop(state) ? 0xFFFFFFFF : Bar.InkOff, icon);
            if (hover == RecorderButton.Discard) Bar.Tile(g, Discard, Scale, Bar.Hover);
            Icons.Draw(g, Glyph.Trash, Discard, running ? Bar.Ink : Bar.InkOff, icon);
        }
        s.Fill(Divider, Bar.Border);
        void Say(string text, RectI at, int size, uint ink) => TextPainter.Draw(s, text, at.L, at.T + (at.Height - TextPainter.LineHeight(size)) / 2, size, ink);
        Say(TimeText(state, elapsed), Time, words ? FontSize : TimeSize, paused ? Bar.Yellow : Bar.Ink);
        if (NoteText != null) Say(NoteText, Note, FontSize, Bar.Yellow);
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
