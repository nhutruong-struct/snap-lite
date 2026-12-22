using SnapLite.App;
using SnapLite.Imaging;

namespace SnapLite.Overlay;

/// <summary>Shown at the top of the monitor while nothing is selected: what the mouse does, and buttons for the full screen.</summary>
internal sealed class StartBar
{
    public RectI Monitor { get; }
    public float Scale { get; }
    public RectI Panel { get; }
    public RectI Hint { get; }
    public string HintText { get; }
    public UiButton[] Buttons { get; }
    public int FontSize => (int)(13 * Scale);

    /// <param name="record">Whether the user is choosing what to record rather than what to capture.</param>
    public StartBar(RectI monitor, float scale, bool record = false)
    {
        Monitor = monitor;
        Scale = scale;
        HintText = record ? Strings.RecordHint : Strings.StartHint;
        int pad = (int)(5 * scale), height = (int)(30 * scale);
        int WidthOf(string text) => TextPainter.MeasureWidth(text, FontSize) + 2 * (int)(11 * scale);
        int hint = WidthOf(HintText), full = WidthOf(Strings.FullScreen), work = WidthOf(Strings.NoTaskbar);

        int width = hint + full + work + 4 * pad;
        Panel = RectI.FromSize(monitor.L + (monitor.Width - width) / 2, monitor.T + (int)(14 * scale), width, height + 2 * pad);
        Hint = RectI.FromSize(Panel.L + pad, Panel.T + pad, hint, height);
        var fullRect = RectI.FromSize(Hint.R + pad, Hint.T, full, height);
        Buttons = [new(ButtonId.FullScreen, fullRect), new(ButtonId.NoTaskbar, RectI.FromSize(fullRect.R + pad, Hint.T, work, height))];
    }

    public static string TextOf(ButtonId id) => id == ButtonId.FullScreen ? Strings.FullScreen : Strings.NoTaskbar;
}
