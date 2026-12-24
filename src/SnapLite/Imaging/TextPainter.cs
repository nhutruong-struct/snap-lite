using SnapLite.Interop;

namespace SnapLite.Imaging;

/// <summary>
/// GDI text: small, and it falls back to other fonts for characters its own font lacks.
/// "Typed" text is what the user writes on the image: semibold, and the same font in every interface language.
/// A recording draws the time into the video on one thread and its bar on another, so they take turns.
/// </summary>
internal static unsafe class TextPainter
{
    private static readonly Dictionary<(string Face, int Px, bool Typed), nint> s_fonts = [];
    private static readonly nint s_measureDc = Win32.CreateCompatibleDC(0);

    private static nint Font(int px, bool typed)
    {
        string face = typed ? Strings.TextFace : Strings.LabelFace;
        if (!s_fonts.TryGetValue((face, px, typed), out nint font))
            s_fonts[(face, px, typed)] = font = Win32.CreateFontW(-px, 0, 0, 0, typed ? 600 : 400, 0, 0, 0, 1, 0, 0, 4, 0, face);
        return font;
    }

    public static void ReleaseFonts()
    {
        lock (s_fonts)
        {
            foreach (nint font in s_fonts.Values) Win32.DeleteObject(font);
            s_fonts.Clear();
        }
    }

    public static int LineHeight(int px, bool typed = false)
    {
        lock (s_fonts)
        {
            nint old = Win32.SelectObject(s_measureDc, Font(px, typed));
            Win32.GetTextMetricsW(s_measureDc, out var tm);
            Win32.SelectObject(s_measureDc, old);
            return tm.Height;
        }
    }

    /// <summary>
    /// The top of a line that looks centred in a height. Centring its box puts the letters too low, because the box has
    /// room for accents over the capitals but hardly any under the letters. What the eye takes for their middle is a third
    /// of their size above the line they stand on: between the middle of capitals and that of words with a g or a y.
    /// </summary>
    public static int Centre(int top, int height, int px, bool typed = false)
    {
        lock (s_fonts)
        {
            nint old = Win32.SelectObject(s_measureDc, Font(px, typed));
            int y = Centre(s_measureDc, top, height);
            Win32.SelectObject(s_measureDc, old);
            return y;
        }
    }

    /// <summary>The same for the font that a device context has.</summary>
    public static int Centre(nint dc, int top, int height)
    {
        Win32.GetTextMetricsW(dc, out var tm);
        return (int)MathF.Round(top + height / 2f + (tm.Height - tm.InternalLeading) / 3f) - tm.Ascent;
    }

    public static int MeasureWidth(ReadOnlySpan<char> text, int px, bool typed = false)
    {
        if (text.IsEmpty) return 0;
        lock (s_fonts)
        {
            nint old = Win32.SelectObject(s_measureDc, Font(px, typed));
            SizeI size;
            fixed (char* p = text) Win32.GetTextExtentPoint32W(s_measureDc, p, text.Length, out size);
            Win32.SelectObject(s_measureDc, old);
            return size.W;
        }
    }

    /// <summary>Size of text that may contain line breaks.</summary>
    public static (int Width, int Height) Measure(string text, int px, bool typed = false)
    {
        int width = 0, lines = 0;
        foreach (var line in text.AsSpan().EnumerateLines())
        {
            width = Math.Max(width, MeasureWidth(line, px, typed));
            lines++;
        }
        return (width, Math.Max(1, lines) * LineHeight(px, typed));
    }

    public static void Draw(Surface s, string text, int x, int y, int px, uint argb, bool typed = false)
    {
        if (s.Area.IsEmpty || text.Length == 0) return;
        lock (s_fonts) DrawLines(s, text, x, y, px, argb, typed);
    }

    private static void DrawLines(Surface s, string text, int x, int y, int px, uint argb, bool typed)
    {
        nint dc = s.Bitmap.Hdc;
        int saved = Win32.SaveDC(dc);
        Win32.IntersectClipRect(dc, s.BitmapX, s.BitmapY, s.BitmapX + s.Area.Width, s.BitmapY + s.Area.Height);
        Win32.SelectObject(dc, Font(px, typed));
        Win32.SetBkMode(dc, 1);
        Win32.SetTextColor(dc, (argb & 0xFF) << 16 | argb & 0xFF00 | (argb >> 16) & 0xFF);
        int lineHeight = LineHeight(px, typed), dx = s.BitmapX - s.Area.L, dy = s.BitmapY - s.Area.T;
        foreach (var line in text.AsSpan().EnumerateLines())
        {
            fixed (char* p = line) if (line.Length > 0) Win32.TextOutW(dc, x + dx, y + dy, p, line.Length);
            y += lineHeight;
        }
        Win32.RestoreDC(dc, saved);
        Win32.GdiFlush();
    }
}
