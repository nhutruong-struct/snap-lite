namespace SnapLite.Overlay;

internal enum ButtonId { None, Pen, Line, Arrow, Box, Marker, Text, Pixelate, Color, Undo, Copy, Save, Close, FullScreen, NoTaskbar, Record }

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
}

/// <summary>Where the two toolbars go around a selection.</summary>
internal sealed class ToolbarLayout
{
    private static readonly ButtonId[] s_tools =
        [ButtonId.Pen, ButtonId.Line, ButtonId.Arrow, ButtonId.Box, ButtonId.Marker, ButtonId.Text, ButtonId.Pixelate, ButtonId.Color, ButtonId.Undo];
    private static readonly ButtonId[] s_actions = [ButtonId.Copy, ButtonId.Save, ButtonId.Close];
    private static readonly ButtonId[] s_recordActions = [ButtonId.Record, ButtonId.Close];

    /// <summary>Empty when recording: there is nothing to draw on a video.</summary>
    public RectI Tools { get; }
    public RectI Actions { get; }
    public UiButton[] Buttons { get; }

    public ToolbarLayout(RectI selection, RectI monitor, float scale, bool record = false)
    {
        ButtonId[] tools = record ? [] : s_tools, actions = record ? s_recordActions : s_actions;
        int cell = (int)(32 * scale), pad = (int)(4 * scale), gap = (int)(8 * scale);
        int toolsW = cell + 2 * pad, toolsH = tools.Length * cell + 2 * pad;
        int actionsW = actions.Length * cell + 2 * pad, actionsH = cell + 2 * pad;
        var s = selection.Intersect(monitor) is { IsEmpty: false } inside ? inside : selection;
        if (record) (Tools, Actions) = (default, PlaceAlone(s, monitor, gap, actionsW, actionsH));
        else (Tools, Actions) = Place(s, monitor, gap, toolsW, toolsH, actionsW, actionsH);

        Buttons = new UiButton[tools.Length + actions.Length];
        for (int i = 0; i < tools.Length; i++)
            Buttons[i] = new UiButton(tools[i], RectI.FromSize(Tools.L + pad, Tools.T + pad + i * cell, cell, cell));
        for (int i = 0; i < actions.Length; i++)
            Buttons[tools.Length + i] = new UiButton(actions[i], RectI.FromSize(Actions.L + pad + i * cell, Actions.T + pad, cell, cell));
    }

    /// <summary>Below the selection at its right end, else above it, else inside.</summary>
    private static RectI PlaceAlone(RectI s, RectI m, int gap, int aw, int ah)
    {
        int x = Clamp(s.R - aw, m.L, m.R - aw);
        foreach (int y in (ReadOnlySpan<int>)[s.B + gap, s.T - gap - ah, s.B - gap - ah])
            if (m.Contains(RectI.FromSize(x, y, aw, ah))) return RectI.FromSize(x, y, aw, ah);
        return RectI.FromSize(x, Math.Max(m.T, m.B - ah), aw, ah);
    }

    /// <summary>Tools beside the selection and actions below it, moving to the other side or inside when there is no room.</summary>
    private static (RectI, RectI) Place(RectI s, RectI m, int gap, int tw, int th, int aw, int ah)
    {
        int toolsY = Clamp(s.B - th, m.T, m.B - gap - th);
        ReadOnlySpan<int> toolsXs = [s.R + gap, s.L - gap - tw, s.R - gap - tw];
        ReadOnlySpan<int> actionsYs = [s.B + gap, s.T - gap - ah, s.B - gap - ah];
        foreach (int tx in toolsXs)
        {
            var tools = RectI.FromSize(tx, toolsY, tw, th);
            if (!m.Contains(tools)) continue;
            foreach (int ay in actionsYs)
            {
                ReadOnlySpan<int> actionsXs = [Clamp(s.R - aw, m.L, m.R - aw), tools.L - gap - aw, tools.R + gap];
                foreach (int ax in actionsXs)
                {
                    var actions = RectI.FromSize(ax, ay, aw, ah);
                    if (m.Contains(actions) && !actions.Intersects(tools)) return (tools, actions);
                }
            }
        }
        // Nothing fits (tiny monitor): bottom-right corner, side by side.
        var corner = RectI.FromSize(m.R - tw, Math.Max(m.T, m.B - th), tw, th);
        return (corner, RectI.FromSize(corner.L - gap - aw, m.B - ah, aw, ah));
    }

    private static int Clamp(int v, int min, int max) => Math.Max(min, Math.Min(v, max));

    public RectI RectOf(ButtonId id) => Buttons.RectOf(id);

    public bool Covers(PointI p) => Tools.Contains(p) || Actions.Contains(p);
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
    public RectI[] ColorCells { get; }
    public RectI[] WidthCells { get; }

    public PaletteLayout(RectI button, RectI toolbar, RectI monitor, float scale)
    {
        int cell = (int)(30 * scale), pad = (int)(6 * scale), gap = (int)(6 * scale);
        int w = Columns * cell + 2 * pad, h = 3 * cell + 2 * pad + gap;
        int x = toolbar.L - gap - w;
        if (x < monitor.L) x = toolbar.R + gap;
        x = Math.Max(monitor.L, Math.Min(x, monitor.R - w));
        int y = Math.Max(monitor.T, Math.Min(button.B - h, monitor.B - h));
        Panel = RectI.FromSize(x, y, w, h);

        ColorCells = new RectI[Colors.Length];
        for (int i = 0; i < Colors.Length; i++)
            ColorCells[i] = RectI.FromSize(x + pad + i % Columns * cell, y + pad + i / Columns * cell, cell, cell);
        WidthCells = new RectI[Widths.Length];
        for (int i = 0; i < Widths.Length; i++)
            WidthCells[i] = RectI.FromSize(x + pad + i * cell, y + pad + 2 * cell + gap, cell, cell);
    }
}
