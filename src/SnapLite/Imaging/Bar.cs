namespace SnapLite.Imaging;

/// <summary>
/// How everything looks that floats over the screen: toolbars, labels, the recording bar. Always dark, whatever the
/// theme of Windows, so that it stands out from the picture and does not dazzle.
/// </summary>
internal static class Bar
{
    public const uint Fill = 0xFF1B1E24, Border = 0xFF3A404A, Hover = 0xFF31363F, Pressed = 0xFF3C424D;
    public const uint Ink = 0xFFF1F4F8, InkDim = 0xFFA9B2BE, InkOff = 0xFF6B7480;
    public const uint Accent = 0xFF14B8A6, AccentHover = 0xFF22CDBA, Red = 0xFFFF453A, RedFill = 0xFFE5342A, RedHover = 0xFFFF5A50, Yellow = 0xFFFFD60A;
    /// <summary>Laid over the bar behind a choice that is on.</summary>
    public const uint AccentTint = 0x2E14B8A6;
    /// <summary>Of the bars for recording, before and while it runs, in 96-dpi pixels: a button, the space around them, and a unit of the grid of their icons.</summary>
    public const float Cell = 46, Pad = 5, IconUnit = 1.5f;

    /// <summary>How far a panel and its shadow reach beyond the panel: what has to be repainted when it changes.</summary>
    public static int Reach(float scale) => (int)(10 * scale) + 1;

    /// <summary>What lies behind the icon of a button on the bars for recording.</summary>
    public static void Tile(in Graphics2D g, RectI button, float scale, uint color) => g.RoundRect(button.Inflate(-(int)(2 * scale)), 8 * scale, color);

    /// <summary>A rounded panel with a soft shadow.</summary>
    public static void Panel(in Graphics2D g, RectI r, float radius, float scale)
    {
        // One layer for every pixel, or the edge of each would be seen on a large screen.
        int layers = (int)(8 * scale);
        uint color = (uint)(88 / layers) << 24;
        for (int d = layers; d > 0; d--) g.RoundRect(r.Inflate(d).Offset(0, (int)(2 * scale)), radius * scale + d, color);
        g.RoundRect(r, radius * scale, Fill, Border);
    }
}
