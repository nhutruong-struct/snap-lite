using SnapLite.Imaging;

namespace SnapLite.Overlay;

/// <summary>Shown at the top of the monitor while nothing is selected: what the mouse does, and buttons for whole areas.</summary>
internal sealed class StartBar
{
    public RectI Monitor { get; }
    public float Scale { get; }
    public RectI Panel { get; }
    public RectI Hint { get; }
    public string HintText { get; }
    public UiButton[] Buttons { get; }
    public int FontSize => (int)(13 * Scale);
    public int KeySize => (int)(11 * Scale);
    /// <summary>Space before and after the text of a button.</summary>
    public int Inset => (int)(10 * Scale);
    /// <summary>Side of the small square with the key at the end of a button.</summary>
    public int KeyBox => (int)(18 * Scale);

    /// <param name="record">Whether the user is choosing what to record rather than what to capture.</param>
    /// <param name="last">Whether there is an area to choose again.</param>
    public StartBar(RectI monitor, float scale, bool record = false, bool last = false)
    {
        Monitor = monitor;
        Scale = scale;
        HintText = record ? Strings.RecordHint : Strings.StartHint;
        int pad = (int)(5 * scale), height = (int)(32 * scale);
        ButtonId[] ids = last ? [ButtonId.FullScreen, ButtonId.NoTaskbar, ButtonId.LastArea] : [ButtonId.FullScreen, ButtonId.NoTaskbar];
        var widths = Array.ConvertAll(ids, id => Inset + TextPainter.MeasureWidth(TextOf(id), FontSize) + Inset * 3 / 4 + KeyBox + (height - KeyBox) / 2);
        int hint = TextPainter.MeasureWidth(HintText, FontSize) + 2 * Inset;

        int width = hint + widths.Sum() + (ids.Length + 1) * pad;
        Panel = RectI.FromSize(monitor.L + (monitor.Width - width) / 2, monitor.T + (int)(16 * scale), width, height + 2 * pad);
        Hint = RectI.FromSize(Panel.L + pad, Panel.T + pad, hint, height);
        Buttons = new UiButton[ids.Length];
        int x = Hint.R;
        for (int i = 0; i < ids.Length; i++)
        {
            Buttons[i] = new UiButton(ids[i], RectI.FromSize(x, Hint.T, widths[i], height));
            x += widths[i] + pad;
        }
    }

    public static string TextOf(ButtonId id) => id switch
    {
        ButtonId.FullScreen => Strings.FullScreen,
        ButtonId.NoTaskbar => Strings.NoTaskbar,
        _ => Strings.LastArea,
    };

    public static string KeyOf(ButtonId id) => id switch { ButtonId.FullScreen => "F", ButtonId.NoTaskbar => "W", _ => "R" };
}
