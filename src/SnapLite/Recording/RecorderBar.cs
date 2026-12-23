using SnapLite.Imaging;

namespace SnapLite.Recording;

/// <summary>What the recorder is doing, as its bar shows it. Preparing includes the countdown.</summary>
internal enum RecorderState { Preparing, Recording, Paused, Saving }

internal enum RecorderButton { None, Pause, Stop, Discard }

/// <summary>Where the parts of the small bar shown while recording go, relative to its top left corner.</summary>
internal sealed class RecorderBarLayout
{
    public RectI Panel { get; }
    public RectI Dot { get; }
    public RectI Time { get; }
    public RectI Note { get; }
    /// <summary>Pauses the recording, or goes on with a paused one.</summary>
    public RectI Pause { get; }
    /// <summary>Stops the recording, or cancels it before the first frame.</summary>
    public RectI Stop { get; }
    /// <summary>Stops without keeping the video; asks for a second press.</summary>
    public RectI Discard { get; }
    public string? NoteText { get; }
    public int FontSize { get; }
    public float Scale { get; }

    public RecorderBarLayout(string? note, float scale)
    {
        Scale = scale;
        FontSize = (int)(13 * scale);
        NoteText = note;
        // Wide enough for every text a part can show, so that nothing moves while recording.
        int Widest(params ReadOnlySpan<string> texts)
        {
            int width = 0;
            foreach (string text in texts) width = Math.Max(width, TextPainter.MeasureWidth(text, FontSize));
            return width;
        }
        int pad = (int)(5 * scale), height = (int)(28 * scale), gap = (int)(10 * scale), dot = (int)(10 * scale), icon = (int)(39 * scale);
        int x = pad + (int)(8 * scale);
        Dot = RectI.FromSize(x, pad + (height - dot) / 2, dot, dot);
        x = Dot.R + (int)(8 * scale);
        Time = RectI.FromSize(x, pad, Widest("00:00:00", Strings.SavingVideo, Strings.PreparingVideo), height);
        x = Time.R + gap;
        if (note != null)
        {
            Note = RectI.FromSize(x, pad, Widest(note), height);
            x = Note.R + gap;
        }
        Pause = RectI.FromSize(x, pad, icon + Widest(Strings.Pause, Strings.Resume), height);
        Stop = RectI.FromSize(Pause.R + pad, pad, icon + Widest(Strings.Stop, Strings.Cancel), height);
        Discard = RectI.FromSize(Stop.R + pad, pad, icon + Widest(Strings.Discard, Strings.DiscardSure), height);
        Panel = new RectI(0, 0, Discard.R + pad, height + 2 * pad);
    }

    /// <summary>The button at a point, if it does something now.</summary>
    public RecorderButton ButtonAt(PointI p, RecorderState state)
    {
        if (state != RecorderState.Saving && Stop.Contains(p)) return RecorderButton.Stop;
        if (!IsRunning(state)) return RecorderButton.None;
        return Pause.Contains(p) ? RecorderButton.Pause : Discard.Contains(p) ? RecorderButton.Discard : RecorderButton.None;
    }

    /// <summary>Whether there is a video that can be paused or discarded.</summary>
    private static bool IsRunning(RecorderState state) => state is RecorderState.Recording or RecorderState.Paused;

    /// <summary>What the bar shows where the time goes: preparing until the first frame, saving once stopped.</summary>
    /// <param name="elapsed">The length of the video so far.</param>
    public static string TimeText(RecorderState state, TimeSpan elapsed) => state switch
    {
        RecorderState.Preparing => Strings.PreparingVideo,
        RecorderState.Saving => Strings.SavingVideo,
        _ => Elapsed(elapsed),
    };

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

    /// <param name="sure">Whether discarding waits for its second press.</param>
    public void Paint(Surface s, RecorderState state, TimeSpan elapsed, RecorderButton hover, bool sure = false)
    {
        bool paused = state == RecorderState.Paused, saving = state == RecorderState.Saving;
        uint pauseInk = IsRunning(state) ? Bar.Ink : Bar.InkOff, stopInk = saving ? Bar.InkOff : Bar.Ink, discardInk = !IsRunning(state) ? Bar.InkOff : sure ? 0xFFFFFFFF : Bar.InkDim;
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            g.RoundRect(Panel, 8 * Scale, Bar.Fill, Bar.Border);
            if (hover is RecorderButton.Stop or RecorderButton.Pause) g.RoundRect(hover == RecorderButton.Stop ? Stop : Pause, 6 * Scale, Bar.Hover);
            if (sure || hover == RecorderButton.Discard) g.RoundRect(Discard, 6 * Scale, !sure ? Bar.Hover : hover == RecorderButton.Discard ? Bar.RedHover : Bar.RedFill);
            // The dot blinks while recording and stands still while paused.
            if (state == RecorderState.Recording && elapsed.Milliseconds >= 500)
                g.Ellipse(Bar.Red, 1.5f * Scale, Dot.L + Scale, Dot.T + Scale, Dot.Width - 2 * Scale, Dot.Height - 2 * Scale);
            else g.FillEllipse(paused ? Bar.Yellow : Bar.Red, Dot.L, Dot.T, Dot.Width, Dot.Height);
            RectI Icon(RectI button) => button with { R = button.L + (int)(33 * Scale) };
            Icons.Draw(g, paused ? Glyph.Play : Glyph.Pause, Icon(Pause), pauseInk, 0.8f * Scale);
            Icons.Draw(g, Glyph.Stop, Icon(Stop), saving ? Bar.InkOff : Bar.Red, 0.8f * Scale);
            Icons.Draw(g, Glyph.Trash, Icon(Discard), discardInk, 0.8f * Scale);
        }
        int Y(RectI r) => r.T + (r.Height - TextPainter.LineHeight(FontSize)) / 2;
        int text = (int)(29 * Scale);
        TextPainter.Draw(s, TimeText(state, elapsed), Time.L, Y(Time), FontSize, paused ? Bar.Yellow : Bar.Ink);
        if (NoteText != null) TextPainter.Draw(s, NoteText, Note.L, Y(Note), FontSize, Bar.Yellow);
        TextPainter.Draw(s, paused ? Strings.Resume : Strings.Pause, Pause.L + text, Y(Pause), FontSize, pauseInk);
        TextPainter.Draw(s, state == RecorderState.Preparing ? Strings.Cancel : Strings.Stop, Stop.L + text, Y(Stop), FontSize, stopInk);
        TextPainter.Draw(s, sure ? Strings.DiscardSure : Strings.Discard, Discard.L + text, Y(Discard), FontSize, discardInk);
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
