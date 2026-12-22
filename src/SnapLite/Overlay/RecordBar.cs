using SnapLite.Imaging;
using SnapLite.Recording;

namespace SnapLite.Overlay;

/// <summary>
/// The bar at an area that is about to be recorded: what goes into the video, how it starts, and the button to
/// start. Every choice is written under its icon, so nothing has to be looked up in the settings.
/// </summary>
internal sealed class RecordBar
{
    private static readonly ButtonId[] s_choices =
        [ButtonId.SystemSound, ButtonId.Microphone, ButtonId.Pointer, ButtonId.ClickSound, ButtonId.Countdown, ButtonId.FrameRate];

    public RectI Panel { get; }
    /// <summary>The line between the choices and the buttons that act.</summary>
    public RectI Divider { get; }
    public UiButton[] Buttons { get; }
    public float Scale { get; }
    public int LabelSize => (int)(11 * Scale);
    public int ButtonTextSize => (int)(14 * Scale);

    public RecordBar(RectI selection, RectI monitor, float scale)
    {
        Scale = scale;
        int pad = (int)(5 * scale), gap = (int)(8 * scale), height = (int)(46 * scale);
        var widths = new int[s_choices.Length];
        int width = 2 * pad;
        for (int i = 0; i < s_choices.Length; i++)
        {
            int label = 0;
            foreach (string text in LabelsOf(s_choices[i])) label = Math.Max(label, TextPainter.MeasureWidth(text, LabelSize));
            widths[i] = Math.Max((int)(52 * scale), label + (int)(12 * scale));
            width += widths[i];
        }
        int divider = 2 * pad + 1, record = (int)(50 * scale) + TextPainter.MeasureWidth(Strings.Record, ButtonTextSize), close = (int)(36 * scale);
        width += divider + record + pad + close;

        Panel = Place(selection.Intersect(monitor) is { IsEmpty: false } inside ? inside : selection, monitor, gap, width, height + 2 * pad);
        int x = Panel.L + pad, y = Panel.T + pad;
        Buttons = new UiButton[s_choices.Length + 2];
        for (int i = 0; i < s_choices.Length; x += widths[i++]) Buttons[i] = new UiButton(s_choices[i], RectI.FromSize(x, y, widths[i], height));
        Divider = RectI.FromSize(x + pad, y + pad, 1, height - 2 * pad);
        x += divider;
        Buttons[^2] = new UiButton(ButtonId.Record, RectI.FromSize(x, y, record, height));
        Buttons[^1] = new UiButton(ButtonId.Close, RectI.FromSize(x + record + pad, y, close, height));
    }

    /// <summary>Centred below the selection, else above it, else inside at the bottom.</summary>
    private static RectI Place(RectI s, RectI m, int gap, int w, int h)
    {
        int x = Math.Max(m.L, Math.Min(s.L + (s.Width - w) / 2, m.R - w));
        foreach (int y in (ReadOnlySpan<int>)[s.B + gap, s.T - gap - h, s.B - gap - h])
            if (y >= m.T && y + h <= m.B) return RectI.FromSize(x, y, w, h);
        return RectI.FromSize(x, Math.Max(m.T, m.B - h), w, h);
    }

    /// <summary>What stands under a choice.</summary>
    public static string LabelOf(ButtonId id, RecordingSetup setup) => id switch
    {
        ButtonId.SystemSound => Strings.ComputerSound,
        ButtonId.Microphone => Strings.Microphone,
        ButtonId.Pointer => Strings.Pointer,
        ButtonId.ClickSound => Strings.ClickSound,
        ButtonId.Countdown => setup.Countdown == 0 ? Strings.NoCountdown : Strings.WaitSeconds(setup.Countdown),
        ButtonId.FrameRate => $"{setup.Fps} fps",
        _ => "",
    };

    /// <summary>Every label a choice can have, so that the bar does not change its width when it is clicked.</summary>
    private static IEnumerable<string> LabelsOf(ButtonId id) => id switch
    {
        ButtonId.Countdown => RecordingSetup.Countdowns.Select(c => LabelOf(id, RecordingSetup.Default with { Countdown = c })),
        ButtonId.FrameRate => [LabelOf(id, RecordingSetup.Default with { Fps = 60 })],
        _ => [LabelOf(id, RecordingSetup.Default)],
    };

    /// <summary>Whether a choice is on; drawn dim and struck through when it is not.</summary>
    public static bool IsOn(ButtonId id, RecordingSetup setup) => id switch
    {
        ButtonId.SystemSound => setup.SystemSound,
        ButtonId.Microphone => setup.Microphone,
        ButtonId.Pointer => setup.Pointer,
        ButtonId.ClickSound => setup.ClickSound,
        ButtonId.Countdown => setup.Countdown > 0,
        _ => true,
    };

    /// <summary>The setup after a click on a choice.</summary>
    public static RecordingSetup Change(ButtonId id, RecordingSetup setup) => id switch
    {
        ButtonId.SystemSound => setup with { SystemSound = !setup.SystemSound },
        ButtonId.Microphone => setup with { Microphone = !setup.Microphone },
        ButtonId.Pointer => setup with { Pointer = !setup.Pointer },
        ButtonId.ClickSound => setup with { ClickSound = !setup.ClickSound },
        ButtonId.Countdown => setup.NextCountdown(),
        ButtonId.FrameRate => setup.NextFps(),
        _ => setup,
    };

    /// <summary>The choice a key changes, or none.</summary>
    public static ButtonId ChoiceFor(int vk) => vk switch
    {
        'S' => ButtonId.SystemSound,
        'M' => ButtonId.Microphone,
        'P' => ButtonId.Pointer,
        'C' => ButtonId.ClickSound,
        'T' => ButtonId.Countdown,
        'R' => ButtonId.FrameRate,
        _ => ButtonId.None,
    };
}
