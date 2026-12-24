using SnapLite.Imaging;
using SnapLite.Recording;

namespace SnapLite.Overlay;

/// <summary>
/// The bar at an area that is about to be recorded: what goes into the video, how it starts, and the button to
/// start. All buttons are icons of the same size; what a button does and what is chosen is said in its tooltip.
/// </summary>
internal sealed class RecordBar
{
    private static readonly ButtonId[] s_choices =
        [ButtonId.SystemSound, ButtonId.Microphone, ButtonId.Pointer, ButtonId.ClickMark, ButtonId.ClickSound, ButtonId.Countdown, ButtonId.FrameRate, ButtonId.Format];

    public RectI Panel { get; }
    /// <summary>The line between the choices and the buttons that act.</summary>
    public RectI Divider { get; }
    public UiButton[] Buttons { get; }
    public float Scale { get; }
    /// <summary>Pixels per unit of the grid that icons are drawn on.</summary>
    public float IconScale => Bar.IconUnit * Scale;

    /// <param name="work">The monitor without its taskbar.</param>
    public RecordBar(RectI selection, RectI work, float scale)
    {
        Scale = scale;
        int pad = (int)(Bar.Pad * scale), cell = (int)(Bar.Cell * scale), divider = 2 * pad + 1;
        Buttons = new UiButton[s_choices.Length + 2];
        Panel = UiButtons.Place(selection, work, (int)(10 * scale), Buttons.Length * cell + divider + 2 * pad, cell + 2 * pad);
        int x = Panel.L + pad, y = Panel.T + pad;
        for (int i = 0; i < Buttons.Length; i++, x += cell)
        {
            if (i == s_choices.Length)
            {
                Divider = RectI.FromSize(x + pad, y + 2 * pad, 1, cell - 4 * pad);
                x += divider;
            }
            var id = i < s_choices.Length ? s_choices[i] : i == s_choices.Length ? ButtonId.Record : ButtonId.Close;
            Buttons[i] = new UiButton(id, RectI.FromSize(x, y, cell, cell));
        }
    }

    /// <summary>What is chosen, where a choice has more than on and off: part of its icon. Empty for all others.</summary>
    public static string ValueOf(ButtonId id, RecordingSetup setup) => id switch
    {
        ButtonId.Countdown when setup.Countdown > 0 => $"{setup.Countdown}",
        ButtonId.FrameRate => $"{setup.Effective().Fps}",
        ButtonId.Format when setup.Gif => "GIF",
        _ => "",
    };

    /// <summary>What a choice does and how it stands, with the key that changes it.</summary>
    public static string TipOf(ButtonId id, RecordingSetup setup)
    {
        if (!IsEnabled(id, setup)) return id == ButtonId.FrameRate ? Strings.FramesPerSecond(setup.Effective().Fps) : Strings.NoSoundInGif;
        string Switch(string what) => $"{what}: {(IsOn(id, setup) ? Strings.SwitchedOn : Strings.SwitchedOff)}";
        return id switch
        {
            ButtonId.SystemSound => Switch(Strings.SystemSoundTip) + " (S)",
            ButtonId.Microphone => Switch(Strings.MicrophoneTip) + " (M)",
            ButtonId.Pointer => Switch(Strings.PointerTip) + " (P)",
            ButtonId.ClickMark => Switch(Strings.ClickMarkTip) + " (H)",
            ButtonId.ClickSound => Switch(Strings.ClickSoundTip) + " (C)",
            ButtonId.Countdown => (setup.Countdown == 0 ? Strings.NoCountdown : Strings.CountdownSeconds(setup.Countdown)) + " (T)",
            ButtonId.FrameRate => Strings.FramesPerSecond(setup.Fps) + " (R)",
            _ => (setup.Gif ? Strings.FormatGif : Strings.FormatMp4) + " (G)",
        };
    }

    /// <summary>Whether a choice means anything: a GIF has no sound, and a frame rate of its own.</summary>
    public static bool IsEnabled(ButtonId id, RecordingSetup setup) =>
        !setup.Gif || id is not (ButtonId.SystemSound or ButtonId.Microphone or ButtonId.ClickSound or ButtonId.FrameRate);

    /// <summary>Whether a choice is on; drawn dim and struck through when it is not.</summary>
    public static bool IsOn(ButtonId id, RecordingSetup setup) => id switch
    {
        ButtonId.SystemSound => setup.Effective().SystemSound,
        ButtonId.Microphone => setup.Effective().Microphone,
        ButtonId.Pointer => setup.Pointer,
        ButtonId.ClickMark => setup.ClickMark,
        ButtonId.ClickSound => setup.Effective().ClickSound,
        ButtonId.Countdown => setup.Countdown > 0,
        _ => true,
    };

    /// <summary>The setup after a click on a choice.</summary>
    public static RecordingSetup Change(ButtonId id, RecordingSetup setup) => !IsEnabled(id, setup) ? setup : id switch
    {
        ButtonId.SystemSound => setup with { SystemSound = !setup.SystemSound },
        ButtonId.Microphone => setup with { Microphone = !setup.Microphone },
        ButtonId.Pointer => setup with { Pointer = !setup.Pointer },
        ButtonId.ClickMark => setup with { ClickMark = !setup.ClickMark },
        ButtonId.ClickSound => setup with { ClickSound = !setup.ClickSound },
        ButtonId.Countdown => setup.NextCountdown(),
        ButtonId.FrameRate => setup.NextFps(),
        ButtonId.Format => setup with { Gif = !setup.Gif },
        _ => setup,
    };

    /// <summary>The choice a key changes, or none.</summary>
    public static ButtonId ChoiceFor(int vk) => vk switch
    {
        'S' => ButtonId.SystemSound,
        'M' => ButtonId.Microphone,
        'P' => ButtonId.Pointer,
        'H' => ButtonId.ClickMark,
        'C' => ButtonId.ClickSound,
        'T' => ButtonId.Countdown,
        'R' => ButtonId.FrameRate,
        'G' => ButtonId.Format,
        _ => ButtonId.None,
    };
}
