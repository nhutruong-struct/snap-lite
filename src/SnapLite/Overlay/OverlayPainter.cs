using SnapLite.Imaging;
using SnapLite.Recording;

namespace SnapLite.Overlay;

/// <summary>Draws the overlay's own controls: selection frame, toolbars, palette and labels.</summary>
internal static class OverlayPainter
{
    private const uint White = 0xFFFFFFFF;

    private static int HandleSize(float scale) => (int)(5 * scale) * 2 + 1;
    private static int Thickness(float scale) => Math.Max(2, (int)(2 * scale));

    /// <summary>How far the frame and its handles reach to both sides of the edge of the selection.</summary>
    public static int FrameReach(float scale) => HandleSize(scale) / 2 + Thickness(scale) + 2;

    /// <summary>A line just outside the selection, with round handles in the corners and, where there is room, between them.</summary>
    public static void Frame(Surface s, RectI sel, RectI image, float scale)
    {
        int t = Thickness(scale);
        var f = sel.Inflate(t).Intersect(image);
        s.Fill(new RectI(f.L, f.T, f.R, f.T + t), Bar.Accent);
        s.Fill(new RectI(f.L, f.B - t, f.R, f.B), Bar.Accent);
        s.Fill(new RectI(f.L, f.T, f.L + t, f.B), Bar.Accent);
        s.Fill(new RectI(f.R - t, f.T, f.R, f.B), Bar.Accent);

        int size = HandleSize(scale), room = 5 * size;
        using var g = new Graphics2D(s, edgeAligned: true);
        int l = f.L + t / 2, r = f.R - t / 2, top = f.T + t / 2, b = f.B - t / 2, cx = (f.L + f.R) / 2, cy = (f.T + f.B) / 2;
        ReadOnlySpan<(int X, int Y, bool Shown)> handles =
        [
            (l, top, true), (r, top, true), (l, b, true), (r, b, true),
            (cx, top, f.Width > room), (cx, b, f.Width > room), (l, cy, f.Height > room), (r, cy, f.Height > room),
        ];
        foreach (var (x, y, shown) in handles)
        {
            if (!shown || !RectI.FromSize(x, y, 1, 1).Inflate(size).Intersects(s.Area)) continue;
            float d = size - 1.5f * scale;
            g.FillEllipse(White, x - d / 2, y - d / 2, d, d);
            g.Ellipse(Bar.Accent, 1.5f * scale, x - d / 2, y - d / 2, d, d);
        }
    }

    /// <summary>Border just inside the window or region that a click would select.</summary>
    public static void Target(Surface s, RectI r, float scale)
    {
        int d = Math.Max(2, (int)(3 * scale));
        s.Fill(new RectI(r.L, r.T, r.R, r.T + d), Bar.Accent);
        s.Fill(new RectI(r.L, r.B - d, r.R, r.B), Bar.Accent);
        s.Fill(new RectI(r.L, r.T, r.L + d, r.B), Bar.Accent);
        s.Fill(new RectI(r.R - d, r.T, r.R, r.B), Bar.Accent);
    }

    private static bool Shows(Surface s, RectI panel, float scale) => panel.Inflate(Bar.Reach(scale)).Intersects(s.Area);

    private static int Middle(RectI r, int font) => TextPainter.Centre(r.T, r.Height, font);

    public static void Start(Surface s, StartBar bar, ButtonId hover)
    {
        if (!Shows(s, bar.Panel, bar.Scale)) return;
        float k = bar.Scale;
        RectI Key(RectI button) => RectI.FromSize(button.R - (button.Height + bar.KeyBox) / 2, button.T + (button.Height - bar.KeyBox) / 2, bar.KeyBox, bar.KeyBox);
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            Bar.Panel(g, bar.Panel, 11, k);
            foreach (var (id, rect) in bar.Buttons)
            {
                g.RoundRect(rect, 7 * k, id == hover ? Bar.Accent : Bar.Hover);
                g.RoundRect(Key(rect), 4 * k, id == hover ? 0x33000000 : Bar.Fill);
            }
        }
        TextPainter.Draw(s, bar.HintText, bar.Hint.L + bar.Inset, Middle(bar.Hint, bar.FontSize), bar.FontSize, Bar.InkDim);
        foreach (var (id, rect) in bar.Buttons)
        {
            uint ink = id == hover ? White : Bar.Ink;
            TextPainter.Draw(s, StartBar.TextOf(id), rect.L + bar.Inset, Middle(rect, bar.FontSize), bar.FontSize, ink);
            string key = StartBar.KeyOf(id);
            var box = Key(rect);
            TextPainter.Draw(s, key, box.L + (box.Width - TextPainter.MeasureWidth(key, bar.KeySize)) / 2, Middle(box, bar.KeySize), bar.KeySize, id == hover ? White : Bar.InkDim);
        }
    }

    public static RectI LabelRect(string text, int x, int y, float scale)
    {
        int px = (int)(12 * scale), padX = (int)(9 * scale), padY = (int)(4 * scale);
        return RectI.FromSize(x, y, TextPainter.MeasureWidth(text, px) + 2 * padX, TextPainter.LineHeight(px) + 2 * padY);
    }

    /// <summary>Where the tooltip of a button goes: under the bar that the button is on, or over it where there is no room.</summary>
    public static RectI TipRect(string text, RectI button, RectI bar, RectI monitor, float scale)
    {
        var r = LabelRect(text, 0, 0, scale);
        int gap = (int)(8 * scale), x = Math.Max(monitor.L, Math.Min(button.L + (button.Width - r.Width) / 2, monitor.R - r.Width)), y = bar.B + gap;
        return r.Offset(x, y + r.Height > monitor.B ? bar.T - gap - r.Height : y);
    }

    public static void Label(Surface s, string text, RectI r, float scale)
    {
        if (!r.Intersects(s.Area)) return;
        using (var g = new Graphics2D(s, edgeAligned: true)) g.RoundRect(r, 6 * scale, Bar.Fill, Bar.Border);
        int px = (int)(12 * scale);
        TextPainter.Draw(s, text, r.L + (int)(9 * scale), Middle(r, px), px, Bar.Ink);
    }

    public static void Toolbar(Surface s, ToolbarLayout ui, ButtonId active, ButtonId hover, uint color, bool canUndo, bool canRedo)
    {
        if (!Shows(s, ui.Panel, ui.Scale)) return;
        float k = ui.Scale;
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            Bar.Panel(g, ui.Panel, 11, k);
            foreach (var (id, rect) in ui.Buttons)
            {
                if (!rect.Intersects(s.Area)) continue;
                if (id == ButtonId.Copy)
                {
                    g.RoundRect(rect, 7 * k, id == hover ? Bar.AccentHover : Bar.Accent);
                    Icons.Draw(g, Glyph.Copy, rect with { R = rect.L + (int)(32 * k) }, White, 0.9f * k);
                    continue;
                }
                bool enabled = id switch { ButtonId.Undo => canUndo, ButtonId.Redo => canRedo, _ => true };
                if (id == active) g.RoundRect(rect.Inflate(-(int)k), 7 * k, Bar.Accent);
                else if (id == hover && enabled) g.RoundRect(rect.Inflate(-(int)k), 7 * k, Bar.Hover);
                Icons.Draw(g, GlyphOf(id), rect, id == active ? White : enabled ? Bar.Ink : Bar.InkOff, k, color);
            }
        }
        foreach (var line in ui.Dividers) s.Fill(line, Bar.Border);
        var copy = ui.RectOf(ButtonId.Copy);
        TextPainter.Draw(s, Strings.CopyShort, copy.L + (int)(29 * k), Middle(copy, ui.TextSize), ui.TextSize, White);
    }

    private static Glyph GlyphOf(ButtonId id) => id switch
    {
        ButtonId.Pen => Glyph.Pen,
        ButtonId.Line => Glyph.Line,
        ButtonId.Arrow => Glyph.Arrow,
        ButtonId.Box => Glyph.Box,
        ButtonId.Ellipse => Glyph.Ellipse,
        ButtonId.Marker => Glyph.Marker,
        ButtonId.Text => Glyph.Text,
        ButtonId.Step => Glyph.Step,
        ButtonId.Pixelate => Glyph.Pixelate,
        ButtonId.Color => Glyph.Color,
        ButtonId.Undo => Glyph.Undo,
        ButtonId.Redo => Glyph.Redo,
        ButtonId.Pin => Glyph.Pin,
        ButtonId.Save => Glyph.Save,
        ButtonId.SystemSound => Glyph.SystemSound,
        ButtonId.Microphone => Glyph.Microphone,
        ButtonId.Pointer => Glyph.Pointer,
        ButtonId.ClickMark => Glyph.ClickMark,
        ButtonId.ClickSound => Glyph.ClickSound,
        ButtonId.Countdown => Glyph.Countdown,
        ButtonId.FrameRate => Glyph.FrameRate,
        ButtonId.Format => Glyph.Film,
        _ => Glyph.Close,
    };

    /// <summary>What is on is lit in the accent colour; what is off is dim and struck through. Values stand inside their icons.</summary>
    public static void RecordBar(Surface s, RecordBar bar, RecordingSetup setup, ButtonId hover)
    {
        if (!Shows(s, bar.Panel, bar.Scale)) return;
        float k = bar.Scale;
        uint InkOf(ButtonId id) => id == ButtonId.Close ? Bar.Ink : Overlay.RecordBar.IsOn(id, setup) && Overlay.RecordBar.IsEnabled(id, setup) ? Bar.Accent : Bar.InkOff;
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            Bar.Panel(g, bar.Panel, 12, k);
            foreach (var (id, rect) in bar.Buttons)
            {
                if (id == ButtonId.Record)
                {
                    Bar.Tile(g, rect, k, id == hover ? Bar.RedHover : Bar.RedFill);
                    Icons.Draw(g, Glyph.Record, rect, White, bar.IconScale, White);
                    continue;
                }
                bool choice = id != ButtonId.Close, enabled = Overlay.RecordBar.IsEnabled(id, setup), on = Overlay.RecordBar.IsOn(id, setup);
                if (choice && on && enabled) Bar.Tile(g, rect, k, Bar.AccentTint);
                if (id == hover && enabled) Bar.Tile(g, rect, k, on && choice ? Bar.AccentTint : Bar.Hover);
                var glyph = id == ButtonId.Countdown && !on ? Glyph.Timer : id == ButtonId.Format && setup.Gif ? Glyph.Gif : GlyphOf(id);
                Icons.Draw(g, glyph, rect, InkOf(id), bar.IconScale);
                if (!on) Strike(g, rect, id == hover && enabled ? Bar.Hover : Bar.Fill, bar.IconScale);
            }
        }
        s.Fill(bar.Divider, Bar.Border);
        foreach (var (id, rect) in bar.Buttons)
        {
            if (Overlay.RecordBar.ValueOf(id, setup) is not { Length: > 0 } value) continue;
            // Three letters have to fit where otherwise two digits are.
            int size = (int)((value.Length > 2 ? 6.8f : 7.6f) * bar.IconScale);
            // The middle of the ring, the gauge and the frame on the grid of the icons.
            float middle = (id == ButtonId.Format ? 0 : 1) * bar.IconScale;
            int x = rect.L + (rect.Width - TextPainter.MeasureWidth(value, size, typed: true) + 1) / 2;
            int y = rect.T + (int)MathF.Round((rect.Height - TextPainter.LineHeight(size, typed: true)) / 2f + middle);
            TextPainter.Draw(s, value, x, y, size, InkOf(id), typed: true);
        }
    }

    /// <summary>A line across an icon, with a gap in the colour behind it so that it stands out from the icon.</summary>
    private static void Strike(in Graphics2D g, RectI icon, uint behind, float k)
    {
        float x = (icon.L + icon.R) / 2f, y = (icon.T + icon.B) / 2f, d = 7.5f * k, off = 1.4f * k;
        g.Lines(behind, 1.8f * k, new PointF(x - d + off, y - d), new PointF(x + d + off, y + d));
        g.Lines(Bar.InkOff, 1.6f * k, new PointF(x - d, y - d), new PointF(x + d, y + d));
    }

    public static void Palette(Surface s, PaletteLayout p, uint color, int width, PointI mouse, float scale)
    {
        if (!Shows(s, p.Panel, scale)) return;
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            Bar.Panel(g, p.Panel, 12, scale);
            for (int i = 0; i < p.ColorCells.Length; i++)
            {
                var c = p.ColorCells[i];
                float d = (PaletteLayout.Colors[i] == color ? 14 : c.Contains(mouse) ? 24 : 20) * scale, x = c.L + (c.Width - d) / 2, y = c.T + (c.Height - d) / 2;
                g.FillEllipse(PaletteLayout.Colors[i], x, y, d, d);
                if (PaletteLayout.Colors[i] == color)
                {
                    float ring = 22 * scale;
                    g.Ellipse(White, 2 * scale, c.L + (c.Width - ring) / 2, c.T + (c.Height - ring) / 2, ring, ring);
                }
                else if (PaletteLayout.Colors[i] == 0xFF000000) g.Ellipse(Bar.InkOff, scale, x, y, d, d);
            }
            for (int i = 0; i < p.WidthCells.Length; i++)
            {
                var c = p.WidthCells[i];
                bool on = PaletteLayout.Widths[i] == width;
                if (on || c.Contains(mouse)) g.RoundRect(c.Inflate(-(int)(2 * scale)), 7 * scale, on ? Bar.Accent : Bar.Hover);
                float d = (3 + PaletteLayout.Widths[i] * 1.1f) * scale;
                g.FillEllipse(Bar.Ink, c.L + (c.Width - d) / 2, c.T + (c.Height - d) / 2, d, d);
            }
        }
        s.Fill(p.Divider, Bar.Border);
    }
}
