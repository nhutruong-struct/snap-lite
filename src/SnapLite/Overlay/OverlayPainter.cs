using SnapLite.Imaging;
using SnapLite.Recording;

namespace SnapLite.Overlay;

/// <summary>Draws the overlay's own controls: selection frame, toolbars, palette and labels.</summary>
internal static class OverlayPainter
{
    private const uint BarFill = 0xFF1E2329, BarBorder = 0xFF3C444D, Hover = 0xFF343C46, Accent = 0xFF14B8A6, Icon = 0xFFE8EDF2, IconOff = 0xFF6B7580, HintText = 0xFFAEB8C2;
    private const uint Dark = 0x101418, Light = 0xFFFFFF;

    public static int HandleSize(float scale) => (int)(3 * scale) * 2 + 1;

    /// <summary>One-pixel dashed frame just outside the selection, with eight handles.</summary>
    public static unsafe void Frame(Surface s, RectI sel, RectI image, float scale)
    {
        var f = sel.Inflate(1);
        f = new RectI(Math.Max(f.L, image.L), Math.Max(f.T, image.T), Math.Min(f.R, image.R), Math.Min(f.B, image.B));
        int dash = Math.Max(3, (int)(4 * scale));
        void Edge(RectI r)
        {
            r = r.Intersect(s.Area);
            for (int y = r.T; y < r.B; y++)
                for (int x = r.L; x < r.R; x++) *s.At(x, y) = (x + y) / dash % 2 == 0 ? Light : Dark;
        }
        Edge(new RectI(f.L, f.T, f.R, f.T + 1));
        Edge(new RectI(f.L, f.B - 1, f.R, f.B));
        Edge(new RectI(f.L, f.T, f.L + 1, f.B));
        Edge(new RectI(f.R - 1, f.T, f.R, f.B));

        int size = HandleSize(scale), cx = (f.L + f.R) / 2, cy = (f.T + f.B) / 2;
        void Handle(int x, int y)
        {
            var r = RectI.FromSize(x - size / 2, y - size / 2, size, size);
            s.Fill(r, Dark);
            s.Fill(r.Inflate(-1), Light);
        }
        Handle(f.L, f.T); Handle(cx, f.T); Handle(f.R - 1, f.T);
        Handle(f.L, cy); Handle(f.R - 1, cy);
        Handle(f.L, f.B - 1); Handle(cx, f.B - 1); Handle(f.R - 1, f.B - 1);
    }

    /// <summary>Border just inside the window or region that a click would select.</summary>
    public static void Target(Surface s, RectI r, float scale)
    {
        int d = Math.Max(2, (int)(3 * scale));
        s.Fill(new RectI(r.L, r.T, r.R, r.T + d), Accent);
        s.Fill(new RectI(r.L, r.B - d, r.R, r.B), Accent);
        s.Fill(new RectI(r.L, r.T, r.L + d, r.B), Accent);
        s.Fill(new RectI(r.R - d, r.T, r.R, r.B), Accent);
    }

    public static void Start(Surface s, StartBar bar, ButtonId hover)
    {
        if (!bar.Panel.Intersects(s.Area)) return;
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            g.RoundRect(bar.Panel, 7 * bar.Scale, BarFill, BarBorder);
            foreach (var (id, rect) in bar.Buttons) g.RoundRect(rect, 5 * bar.Scale, id == hover ? Accent : Hover);
        }
        void Text(string text, RectI r, uint color) => TextPainter.Draw(s, text, r.L + (int)(11 * bar.Scale),
            r.T + (r.Height - TextPainter.LineHeight(bar.FontSize)) / 2, bar.FontSize, color);
        Text(bar.HintText, bar.Hint, HintText);
        foreach (var (id, rect) in bar.Buttons) Text(StartBar.TextOf(id), rect, id == hover ? 0xFFFFFFFF : Icon);
    }

    public static RectI LabelRect(string text, int x, int y, float scale)
    {
        int px = (int)(12 * scale), padX = (int)(7 * scale), padY = (int)(3 * scale);
        return RectI.FromSize(x, y, TextPainter.MeasureWidth(text, px) + 2 * padX, TextPainter.LineHeight(px) + 2 * padY);
    }

    public static void Label(Surface s, string text, RectI r, float scale)
    {
        if (!r.Intersects(s.Area)) return;
        using (var g = new Graphics2D(s, edgeAligned: true)) g.RoundRect(r, 4 * scale, BarFill, BarBorder);
        TextPainter.Draw(s, text, r.L + (int)(7 * scale), r.T + (int)(3 * scale), (int)(12 * scale), Icon);
    }

    public static void Toolbars(Surface s, ToolbarLayout ui, ButtonId active, ButtonId hover, uint color, bool canUndo, float scale)
    {
        if (!s.Area.Intersects(ui.Tools) && !s.Area.Intersects(ui.Actions)) return;
        using var g = new Graphics2D(s, edgeAligned: true);
        if (!ui.Tools.IsEmpty) g.RoundRect(ui.Tools, 7 * scale, BarFill, BarBorder);
        g.RoundRect(ui.Actions, 7 * scale, BarFill, BarBorder);
        foreach (var (id, rect) in ui.Buttons)
        {
            if (!rect.Intersects(s.Area)) continue;
            bool enabled = id != ButtonId.Undo || canUndo;
            if (id == active) g.RoundRect(rect.Inflate(-(int)scale), 5 * scale, Accent);
            else if (id == hover && enabled) g.RoundRect(rect.Inflate(-(int)scale), 5 * scale, Hover);
            DrawIcon(g, id, rect, id == active ? 0xFFFFFFFF : enabled ? Icon : IconOff, color, scale);
        }
    }

    /// <summary>What is on is lit in the accent colour; what is off is dim and struck through.</summary>
    public static void RecordBar(Surface s, RecordBar bar, RecordingSetup setup, ButtonId hover)
    {
        if (!bar.Panel.Intersects(s.Area)) return;
        float k = bar.Scale;
        int text = TextPainter.LineHeight(bar.LabelSize);
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            g.RoundRect(bar.Panel, 8 * k, BarFill, BarBorder);
            foreach (var (id, rect) in bar.Buttons)
            {
                if (id == ButtonId.Record)
                {
                    g.RoundRect(rect.Inflate(-(int)(4 * k)), 6 * k, id == hover ? 0xFFFF5A50 : 0xFFE5342A);
                    float dot = 10 * k;
                    g.FillEllipse(0xFFFFFFFF, rect.L + 16 * k, rect.T + (rect.Height - dot) / 2, dot, dot);
                    continue;
                }
                if (id == hover) g.RoundRect(rect.Inflate(-(int)k), 5 * k, Hover);
                bool choice = id != ButtonId.Close, on = Overlay.RecordBar.IsOn(id, setup);
                var icon = choice ? rect with { B = rect.B - text - (int)(3 * k) } : rect;
                DrawIcon(g, id, icon, !choice ? Icon : on ? Accent : IconOff, 0, k);
                if (!on) Strike(g, icon, k);
            }
        }
        s.Fill(bar.Divider, BarBorder);
        foreach (var (id, rect) in bar.Buttons)
        {
            if (id == ButtonId.Close) continue;
            if (id == ButtonId.Record)
            {
                TextPainter.Draw(s, Strings.Record, rect.L + (int)(34 * k), rect.T + (rect.Height - TextPainter.LineHeight(bar.ButtonTextSize)) / 2, bar.ButtonTextSize, 0xFFFFFFFF);
                continue;
            }
            string label = Overlay.RecordBar.LabelOf(id, setup);
            TextPainter.Draw(s, label, rect.L + (rect.Width - TextPainter.MeasureWidth(label, bar.LabelSize)) / 2, rect.B - text - (int)(4 * k), bar.LabelSize,
                Overlay.RecordBar.IsOn(id, setup) ? Icon : IconOff);
        }
    }

    /// <summary>A line across an icon, with a gap in the colour of the bar so that it stands out from the icon.</summary>
    private static void Strike(in Graphics2D g, RectI icon, float k)
    {
        float x = (icon.L + icon.R) / 2f, y = (icon.T + icon.B) / 2f, d = 7.5f * k, off = 1.4f * k;
        g.Lines(BarFill, 1.8f * k, new PointF(x - d + off, y - d), new PointF(x + d + off, y + d));
        g.Lines(IconOff, 1.6f * k, new PointF(x - d, y - d), new PointF(x + d, y + d));
    }

    public static void Palette(Surface s, PaletteLayout p, uint color, int width, PointI mouse, float scale)
    {
        if (!p.Panel.Intersects(s.Area)) return;
        using var g = new Graphics2D(s, edgeAligned: true);
        g.RoundRect(p.Panel, 7 * scale, BarFill, BarBorder);
        for (int i = 0; i < p.ColorCells.Length; i++)
        {
            var c = p.ColorCells[i];
            float d = (PaletteLayout.Colors[i] == color ? 14 : c.Contains(mouse) ? 21 : 18) * scale, x = c.L + (c.Width - d) / 2, y = c.T + (c.Height - d) / 2;
            g.FillEllipse(PaletteLayout.Colors[i], x, y, d, d);
            if (PaletteLayout.Colors[i] == color)
            {
                float ring = 21 * scale;
                g.Ellipse(0xFFFFFFFF, 1.8f * scale, c.L + (c.Width - ring) / 2, c.T + (c.Height - ring) / 2, ring, ring);
            }
            else if (PaletteLayout.Colors[i] == 0xFF000000) g.Ellipse(IconOff, scale, x, y, d, d);
        }
        for (int i = 0; i < p.WidthCells.Length; i++)
        {
            var c = p.WidthCells[i];
            bool on = PaletteLayout.Widths[i] == width;
            if (on || c.Contains(mouse)) g.RoundRect(c.Inflate(-(int)(2 * scale)), 5 * scale, on ? Accent : Hover);
            float d = (3 + PaletteLayout.Widths[i] * 1.1f) * scale;
            g.FillEllipse(Icon, c.L + (c.Width - d) / 2, c.T + (c.Height - d) / 2, d, d);
        }
    }

    /// <summary>Icons are drawn on a 20×20 grid centred in the button.</summary>
    private static void DrawIcon(in Graphics2D g, ButtonId id, RectI rect, uint ink, uint color, float k)
    {
        float ox = rect.L + (rect.Width - 20 * k) / 2, oy = rect.T + (rect.Height - 20 * k) / 2, w = 1.6f * k;
        PointF P(float x, float y) => new(ox + x * k, oy + y * k);
        switch (id)
        {
            case ButtonId.Pen:
                g.Polygon(ink, w, P(3.5f, 16.5f), P(4.6f, 12.4f), P(13.4f, 3.6f), P(16.4f, 6.6f), P(7.6f, 15.4f));
                g.Lines(ink, w, P(11.2f, 5.8f), P(14.2f, 8.8f));
                break;
            case ButtonId.Line:
                g.Lines(ink, w * 1.2f, P(4, 16), P(16, 4));
                break;
            case ButtonId.Arrow:
                g.Lines(ink, w * 1.1f, P(4, 16), P(15.5f, 4.5f));
                g.Lines(ink, w * 1.1f, P(8.5f, 4.5f), P(15.5f, 4.5f), P(15.5f, 11.5f));
                break;
            case ButtonId.Box:
                g.Rectangle(ink, w, ox + 3.5f * k, oy + 5 * k, 13 * k, 10 * k);
                break;
            case ButtonId.Marker:
                g.Polygon(ink, w, P(7, 9.5f), P(12.5f, 3.2f), P(16.6f, 6.8f), P(11, 13));
                g.FillPolygon(ink, P(7, 9.5f), P(11, 13), P(8.6f, 14.2f), P(5.2f, 14.2f));
                g.Lines(0xFFFFD60A, 2.4f * k, P(4, 17.3f), P(16, 17.3f));
                break;
            case ButtonId.Text:
                g.Lines(ink, w, P(4.5f, 6.5f), P(4.5f, 4), P(15.5f, 4), P(15.5f, 6.5f));
                g.Lines(ink, w, P(10, 4), P(10, 16));
                g.Lines(ink, w, P(7.6f, 16), P(12.4f, 16));
                break;
            case ButtonId.Pixelate:
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                    {
                        uint alpha = (x + y) % 2 == 0 ? 0xFFu : x * y % 3 == 0 ? 0x55u : 0x88u;
                        var a = P(4 + x * 3, 4 + y * 3);
                        var b = P(7 + x * 3, 7 + y * 3);
                        g.FillPolygon(alpha << 24 | ink & 0xFFFFFF, a, new PointF(b.X, a.Y), b, new PointF(a.X, b.Y));
                    }
                break;
            case ButtonId.Color:
                g.FillEllipse(color, ox + 4 * k, oy + 4 * k, 12 * k, 12 * k);
                g.Ellipse(0xFFFFFFFF, w, ox + 3 * k, oy + 3 * k, 14 * k, 14 * k);
                break;
            case ButtonId.Undo:
                g.Lines(ink, w, P(4, 7.5f), P(12, 7.5f));
                g.Arc(ink, w, ox + 8 * k, oy + 7.5f * k, 8 * k, 8 * k, -90, 180);
                g.Lines(ink, w, P(12, 15.5f), P(7, 15.5f));
                g.Lines(ink, w, P(7.5f, 4), P(4, 7.5f), P(7.5f, 11));
                break;
            case ButtonId.Copy:
                g.Rectangle(ink, w, ox + 7.5f * k, oy + 7.5f * k, 9 * k, 9 * k);
                g.Lines(ink, w, P(4.8f, 12.5f), P(3.5f, 12.5f), P(3.5f, 3.5f), P(12.5f, 3.5f), P(12.5f, 4.8f));
                break;
            case ButtonId.Save:
                g.Polygon(ink, w, P(3.5f, 3.5f), P(13.5f, 3.5f), P(16.5f, 6.5f), P(16.5f, 16.5f), P(3.5f, 16.5f));
                g.Lines(ink, w, P(6.5f, 16.5f), P(6.5f, 11), P(13.5f, 11), P(13.5f, 16.5f));
                g.Lines(ink, w, P(6.5f, 3.5f), P(6.5f, 7), P(11.5f, 7), P(11.5f, 3.5f));
                break;
            case ButtonId.SystemSound:
                g.FillPolygon(ink, P(3, 7.5f), P(6, 7.5f), P(10, 4), P(10, 16), P(6, 12.5f), P(3, 12.5f));
                g.Arc(ink, w, ox + 9 * k, oy + 7 * k, 5 * k, 6 * k, -60, 120);
                g.Arc(ink, w, ox + 7 * k, oy + 4 * k, 10.5f * k, 12 * k, -55, 110);
                break;
            case ButtonId.Microphone:
                g.Lines(ink, 5.5f * k, P(10, 5.5f), P(10, 9.5f));
                g.Arc(ink, w, ox + 4.8f * k, oy + 4 * k, 10.4f * k, 10.4f * k, 10, 160);
                g.Lines(ink, w, P(10, 14.6f), P(10, 17.2f));
                g.Lines(ink, w, P(7, 17.2f), P(13, 17.2f));
                break;
            case ButtonId.Pointer:
                g.FillPolygon(ink, P(5, 2.5f), P(5, 15.6f), P(8.3f, 12.6f), P(10.6f, 17.6f), P(13, 16.5f), P(10.7f, 11.7f), P(15, 11.4f));
                break;
            case ButtonId.ClickSound:
                g.FillPolygon(ink, P(8, 7), P(8, 17.4f), P(10.6f, 15), P(12.4f, 18.6f), P(14.2f, 17.8f), P(12.5f, 14.2f), P(16, 13.9f));
                g.Lines(ink, w, P(8, 1.8f), P(8, 3.8f));
                g.Lines(ink, w, P(2.6f, 7.2f), P(4.6f, 7.2f));
                g.Lines(ink, w, P(4.1f, 3.3f), P(5.5f, 4.7f));
                g.Lines(ink, w, P(11.9f, 3.3f), P(10.5f, 4.7f));
                break;
            case ButtonId.Countdown:
                g.Ellipse(ink, w, ox + 3.5f * k, oy + 4.5f * k, 13 * k, 13 * k);
                g.Lines(ink, w, P(10, 7.8f), P(10, 11), P(12.4f, 12.6f));
                g.Lines(ink, w, P(8, 1.9f), P(12, 1.9f));
                break;
            case ButtonId.FrameRate:
                g.Rectangle(ink, w, ox + 2.8f * k, oy + 4.5f * k, 14.4f * k, 11 * k);
                g.FillPolygon(ink, P(8.2f, 7.2f), P(12.8f, 10), P(8.2f, 12.8f));
                break;
            case ButtonId.Close:
                g.Lines(ink, w * 1.1f, P(5, 5), P(15, 15));
                g.Lines(ink, w * 1.1f, P(15, 5), P(5, 15));
                break;
        }
    }
}
