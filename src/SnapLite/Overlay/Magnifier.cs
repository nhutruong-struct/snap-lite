using SnapLite.Imaging;

namespace SnapLite.Overlay;

/// <summary>Enlarged pixels beside the mouse, with the colour under it: for exact edges and for picking a colour.</summary>
internal static class Magnifier
{
    // Odd, so that there is a pixel in the middle.
    private const int Columns = 19, Rows = 11;

    private static (int Cell, int Pad, int Font) Sizes(float scale) => ((int)(7 * scale), (int)(6 * scale), (int)(12 * scale));

    /// <summary>The colour as designers and programmers write it.</summary>
    public static unsafe string ColorAt(Bitmap32 image, PointI p) => $"#{*image.AsSurface().At(p.X, p.Y) & 0xFFFFFF:X6}";

    /// <summary>Below and to the right of the mouse, or on the other side where the monitor ends.</summary>
    /// <param name="hint">Whether there is a line for what the C key does.</param>
    public static RectI Place(PointI mouse, RectI monitor, float scale, bool hint)
    {
        var (cell, pad, font) = Sizes(scale);
        int line = TextPainter.LineHeight(font), away = (int)(20 * scale);
        int text = hint ? Math.Max(TextPainter.MeasureWidth(Strings.CopyColorHint, font), TextPainter.MeasureWidth(Strings.ColorCopied, font)) : 0;
        int w = Math.Max(Columns * cell, text) + 2 * pad, h = Rows * cell + (hint ? 2 : 1) * line + 3 * pad;
        int x = mouse.X + away, y = mouse.Y + away;
        if (x + w > monitor.R) x = Math.Max(monitor.L, mouse.X - away - w);
        if (y + h > monitor.B) y = Math.Max(monitor.T, mouse.Y - away - h);
        return RectI.FromSize(x, y, w, h);
    }

    /// <param name="hint">What the C key does or has just done, or null.</param>
    public static unsafe void Paint(Surface s, RectI panel, Bitmap32 image, PointI mouse, float scale, string? hint)
    {
        if (!panel.Inflate(Bar.Reach(scale)).Intersects(s.Area)) return;
        var (cell, pad, font) = Sizes(scale);
        int line = TextPainter.LineHeight(font), left = panel.L + (panel.Width - Columns * cell) / 2, top = panel.T + pad;
        using (var g = new Graphics2D(s, edgeAligned: true)) Bar.Panel(g, panel, 10, scale);

        Interop.Win32.GdiFlush();
        for (int y = 0; y < Rows; y++)
            for (int x = 0; x < Columns; x++)
            {
                var p = new PointI(mouse.X + x - Columns / 2, mouse.Y + y - Rows / 2);
                s.Fill(RectI.FromSize(left + x * cell, top + y * cell, cell, cell), image.Bounds.Contains(p) ? *image.AsSurface().At(p.X, p.Y) : Bar.Hover);
            }
        // The pixel under the mouse, in a frame that shows on light and on dark.
        int thin = Math.Max(1, (int)scale);
        var middle = RectI.FromSize(left + Columns / 2 * cell, top + Rows / 2 * cell, cell, cell);
        uint colour = *image.AsSurface().At(mouse.X, mouse.Y);
        s.Fill(middle.Inflate(2 * thin), 0xFF000000);
        s.Fill(middle.Inflate(thin), 0xFFFFFFFF);
        s.Fill(middle, colour);

        int below = top + Rows * cell + pad, swatch = (int)(10 * scale);
        using (var g = new Graphics2D(s, edgeAligned: true))
            g.RoundRect(RectI.FromSize(left, below + (line - swatch) / 2, swatch, swatch), 2 * scale, colour | 0xFF000000, Bar.InkOff);
        TextPainter.Draw(s, ColorAt(image, mouse), left + swatch + pad, below, font, Bar.Ink);
        if (hint != null) TextPainter.Draw(s, hint, left, below + line, font, Bar.InkDim);
    }
}
