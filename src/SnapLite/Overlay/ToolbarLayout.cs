using SnapLite.Imaging;

namespace SnapLite.Overlay;

internal enum ButtonId { None,
    // drawing
    Pen, Line, Arrow, Box, Ellipse, Marker, Text, Step, Pixelate, Color, Undo, Redo,
    // what to do with the picture
    Pin, Save, Copy, Close,
    // what to capture, on the start bar
    FullScreen, NoTaskbar, LastArea,
    Record,
    // what to record, on the record bar
    SystemSound, Microphone, Pointer, ClickMark, ClickSound, Countdown, FrameRate, Format }

internal readonly record struct UiButton(ButtonId Id, RectI Rect);

internal static class UiButtons
{
    public static ButtonId HitTest(this UiButton[] buttons, PointI p)
    {
        foreach (var b in buttons) if (b.Rect.Contains(p)) return b.Id;
        return ButtonId.None;
    }

    public static RectI RectOf(this UiButton[] buttons, ButtonId id)
    {
        foreach (var b in buttons) if (b.Id == id) return b.Rect;
        return default;
    }

    /// <summary>Where a bar goes that belongs to a selection: centred below it, else above it, else inside at the bottom.</summary>
    public static RectI Place(RectI selection, RectI monitor, int gap, int w, int h)
    {
        var s = selection.Intersect(monitor) is { IsEmpty: false } inside ? inside : selection;
        int x = Math.Max(monitor.L, Math.Min(s.L + (s.Width - w) / 2, monitor.R - w));
        foreach (int y in (ReadOnlySpan<int>)[s.B + gap, s.T - gap - h, s.B - gap - h])
            if (y >= monitor.T && y + h <= monitor.B) return RectI.FromSize(x, y, w, h);
        return RectI.FromSize(x, Math.Max(monitor.T, monitor.B - h), w, h);
    }
}

/// <summary>The toolbar at a selection: drawing tools, their colour and history, and what to do with the picture.</summary>
internal sealed class ToolbarLayout
{
    private static readonly ButtonId[][] s_groups =
    [
        [ButtonId.Pen, ButtonId.Line, ButtonId.Arrow, ButtonId.Box, ButtonId.Ellipse, ButtonId.Marker, ButtonId.Text, ButtonId.Step, ButtonId.Pixelate],
        [ButtonId.Color, ButtonId.Undo, ButtonId.Redo],
        [ButtonId.Pin, ButtonId.Save, ButtonId.Copy, ButtonId.Close],
    ];

    public RectI Panel { get; }
    /// <summary>The lines between the groups.</summary>
    public RectI[] Dividers { get; }
    public UiButton[] Buttons { get; }
    public float Scale { get; }
    public int TextSize => (int)(13 * Scale);

    public ToolbarLayout(RectI selection, RectI monitor, float scale)
    {
        Scale = scale;
        int cell = (int)(34 * scale), pad = (int)(5 * scale), divider = 2 * pad + 1;
        // Copying is what most captures end with, so its button says so in a word.
        int copy = (int)(38 * scale) + TextPainter.MeasureWidth(Strings.CopyShort, TextSize), count = s_groups.Sum(g => g.Length);
        int width = 2 * pad + (count - 1) * cell + copy + 2 * pad + (s_groups.Length - 1) * divider;
        Panel = UiButtons.Place(selection, monitor, (int)(10 * scale), width, cell + 2 * pad);

        Buttons = new UiButton[count];
        Dividers = new RectI[s_groups.Length - 1];
        int x = Panel.L + pad, y = Panel.T + pad, n = 0;
        for (int i = 0; i < s_groups.Length; i++)
        {
            if (i > 0)
            {
                Dividers[i - 1] = RectI.FromSize(x + pad, y + 2 * pad, 1, cell - 4 * pad);
                x += divider;
            }
            foreach (var id in s_groups[i])
            {
                bool wide = id == ButtonId.Copy;
                if (wide) x += pad;
                Buttons[n++] = new UiButton(id, RectI.FromSize(x, y, wide ? copy : cell, cell));
                x += wide ? copy + pad : cell;
            }
        }
    }

    public RectI RectOf(ButtonId id) => Buttons.RectOf(id);
}

/// <summary>The small panel with colours and line widths, opened from the colour button.</summary>
internal sealed class PaletteLayout
{
    public const int Columns = 6;
    public static readonly uint[] Colors =
    [
        0xFFFF3B30, 0xFFFF9500, 0xFFFFD60A, 0xFF34C759, 0xFF00C7BE, 0xFF0A84FF,
        0xFF5E5CE6, 0xFFFF2D95, 0xFF8B5E3C, 0xFF000000, 0xFF8E8E93, 0xFFFFFFFF,
    ];
    public static readonly int[] Widths = [1, 2, 3, 5, 8, 12];

    public RectI Panel { get; }
    public RectI Divider { get; }
    public RectI[] ColorCells { get; }
    public RectI[] WidthCells { get; }

    /// <param name="button">The colour button, over or under which the panel is centred.</param>
    public PaletteLayout(RectI button, RectI toolbar, RectI monitor, float scale)
    {
        int cell = (int)(32 * scale), pad = (int)(8 * scale), gap = (int)(8 * scale), between = 2 * pad + 1;
        int w = Columns * cell + 2 * pad, h = 3 * cell + 2 * pad + between;
        int x = Math.Max(monitor.L, Math.Min(button.L + (button.Width - w) / 2, monitor.R - w));
        int y = toolbar.B + gap;
        if (y + h > monitor.B) y = Math.Max(monitor.T, toolbar.T - gap - h);
        Panel = RectI.FromSize(x, y, w, h);

        ColorCells = new RectI[Colors.Length];
        for (int i = 0; i < Colors.Length; i++)
            ColorCells[i] = RectI.FromSize(x + pad + i % Columns * cell, y + pad + i / Columns * cell, cell, cell);
        Divider = RectI.FromSize(x + 2 * pad, y + pad + 2 * cell + pad, w - 4 * pad, 1);
        WidthCells = new RectI[Widths.Length];
        for (int i = 0; i < Widths.Length; i++)
            WidthCells[i] = RectI.FromSize(x + pad + i * cell, y + pad + 2 * cell + between, cell, cell);
    }
}
