using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.Recording;

internal enum DiscardAnswer { None, Discard, Keep }

/// <summary>The question whether to throw a video away: where its parts go, relative to its top left corner, and how it looks.</summary>
internal sealed class DiscardLayout
{
    public RectI Panel { get; }
    public RectI Badge { get; }
    public PointI Text { get; }
    public RectI Discard { get; }
    public RectI Keep { get; }
    public string DetailText { get; }
    public string KeepText { get; }
    public float Scale { get; }
    private int TitleSize => (int)(18 * Scale);
    public int TextSize => (int)(14 * Scale);
    /// <summary>Larger than the text over them: letters of that size look lost in buttons this high.</summary>
    public int ButtonSize => (int)(15 * Scale);
    /// <summary>The semibold font has no Japanese characters, and those from others look patched together beside it.</summary>
    public static bool Bold => Strings.Language != Language.Japanese;

    /// <param name="length">How long the video is so far, as the bar shows it.</param>
    /// <param name="wasPaused">Whether the user had paused the recording before, so that it will not go on by itself.</param>
    public DiscardLayout(string length, bool wasPaused, float scale)
    {
        Scale = scale;
        KeepText = wasPaused ? Strings.KeepVideo : Strings.Resume;
        DetailText = Strings.DiscardDetail(length);
        int pad = (int)(22 * scale), badge = (int)(44 * scale), gap = (int)(8 * scale), between = (int)(12 * scale), height = (int)(36 * scale);
        Badge = RectI.FromSize(pad, pad, badge, badge);
        Text = new PointI(Badge.R + (int)(16 * scale), pad);
        var (width, lines) = TextPainter.Measure(DetailText, TextSize);
        width = Math.Max((int)(300 * scale), Math.Max(width, TextPainter.MeasureWidth(Strings.DiscardQuestion, TitleSize, typed: Bold)));
        int right = Text.X + width, top = Text.Y + TextPainter.LineHeight(TitleSize, typed: Bold) + gap + lines + (int)(22 * scale);
        int button = Math.Max((int)(108 * scale), Math.Max(TextPainter.MeasureWidth(Strings.DiscardVideo, ButtonSize, typed: Bold), TextPainter.MeasureWidth(KeepText, ButtonSize, typed: Bold)) + (int)(40 * scale));
        Keep = RectI.FromSize(right - button, top, button, height);
        Discard = Keep.Offset(-button - between, 0);
        Panel = new RectI(0, 0, right + pad, Keep.B + pad - (int)(4 * scale));
    }

    public DiscardAnswer ButtonAt(PointI p) => Discard.Contains(p) ? DiscardAnswer.Discard : Keep.Contains(p) ? DiscardAnswer.Keep : DiscardAnswer.None;

    /// <param name="focus">The button that Enter presses.</param>
    public void Paint(Surface s, DiscardAnswer focus, DiscardAnswer hover)
    {
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            g.RoundRect(Panel, 8 * Scale, Bar.Fill, Bar.Border);
            g.FillEllipse(0x33000000 | Bar.Red & 0xFFFFFF, Badge.L, Badge.T, Badge.Width, Badge.Height);
            Icons.Draw(g, Glyph.Trash, Badge, Bar.Red, 1.2f * Scale);
            g.RoundRect(Discard, 7 * Scale, hover == DiscardAnswer.Discard ? Bar.RedHover : Bar.RedFill);
            g.RoundRect(Keep, 7 * Scale, hover == DiscardAnswer.Keep ? Bar.Pressed : Bar.Hover);
            var r = focus == DiscardAnswer.Discard ? Discard : Keep;
            float ring = 2 * Scale, off = 2.5f * Scale;
            g.RoundFrame(Bar.Accent, ring, r.L - off, r.T - off, r.Width + 2 * off, r.Height + 2 * off, 9 * Scale);
        }
        TextPainter.Draw(s, Strings.DiscardQuestion, Text.X, Text.Y, TitleSize, Bar.Ink, typed: Bold);
        TextPainter.Draw(s, DetailText, Text.X, Text.Y + TextPainter.LineHeight(TitleSize, typed: Bold) + (int)(8 * Scale), TextSize, Bar.InkDim);
        void Middle(RectI r, string text, uint ink) =>
            TextPainter.Draw(s, text, r.L + (r.Width - TextPainter.MeasureWidth(text, ButtonSize, typed: Bold)) / 2, TextPainter.Centre(r.T, r.Height, ButtonSize, typed: Bold),
                ButtonSize, ink, typed: Bold);
        Middle(Discard, Strings.DiscardVideo, 0xFFFFFFFF);
        Middle(Keep, KeepText, Bar.Ink);
    }
}

/// <summary>
/// Asks whether to throw the video away, with the sound that Windows has for warnings. It is left out of the video
/// like the bar. The recorder pauses meanwhile, so neither the time nor the sound gets into the video either.
/// </summary>
internal static unsafe class DiscardDialog
{
    private const string ClassName = "SnapLite.Discard";
    private const nuint HoverTimer = 1;
    /// <summary>Clicks that come sooner were meant for what was there before: the second half of a double-click on the bar.</summary>
    public const int DoubleClickTime = 500;

    private static nint s_hwnd, s_before;
    private static DiscardLayout? s_layout;
    private static Bitmap32? s_buffer;
    private static DiscardAnswer s_focus, s_hover, s_pressed;
    private static Action<bool>? s_answered;
    private static long s_shownAt;

    public static bool IsOpen => s_hwnd != 0;

    /// <param name="answered">Told whether to discard the video, once the question is gone.</param>
    public static void Show(RectI area, RectI work, float scale, string length, bool wasPaused, Action<bool> answered)
    {
        Close();
        Win32.RegisterClass(ClassName, &WndProc);
        s_layout = new DiscardLayout(length, wasPaused, scale);
        var r = RectI.InMiddle(area, work, s_layout.Panel.Width, s_layout.Panel.Height);
        (s_focus, s_hover, s_pressed) = (DiscardAnswer.Keep, DiscardAnswer.None, DiscardAnswer.None); // Enter must not cost a video
        (s_answered, s_shownAt, s_before) = (answered, Environment.TickCount64, Win32.GetForegroundWindow());
        s_hwnd = Win32.CreateWindowExW(Win32.WS_EX_TOPMOST | Win32.WS_EX_TOOLWINDOW, ClassName, Strings.DiscardQuestion, Win32.WS_POPUP,
            r.L, r.T, r.Width, r.Height, 0, 0, Win32.GetModuleHandleW(0), 0);
        if (s_hwnd == 0) { answered(false); return; }
        Recorder.KeepOutOfCaptures(s_hwnd);
        s_buffer = new Bitmap32(r.Width, r.Height);
        Win32.ShowWindow(s_hwnd, 5);
        Win32.BringToFront(s_hwnd);
        Win32.SetTimer(s_hwnd, HoverTimer, 100, 0);
        const uint async = 0x1, noDefault = 0x2, alias = 0x10000, asSystemSound = 0x200000;
        Win32.PlaySoundW("SystemExclamation", 0, async | noDefault | alias | asSystemSound);
    }

    public static void Answer(DiscardAnswer answer)
    {
        if (!IsOpen || answer == DiscardAnswer.None) return;
        Close();
        s_answered?.Invoke(answer == DiscardAnswer.Discard);
    }

    /// <summary>Takes the question back without an answer.</summary>
    public static void Close()
    {
        if (s_hwnd == 0) return;
        nint hwnd = s_hwnd;
        s_hwnd = 0;
        Win32.PlaySoundW(null, 0, 0); // what is left of the sound would be in the video when it goes on
        if (Win32.GetForegroundWindow() == hwnd) Win32.SetForegroundWindow(s_before);
        Win32.DestroyWindow(hwnd);
        s_buffer?.Dispose();
        s_buffer = null;
    }

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        try
        {
            if (hwnd == s_hwnd && Handle(hwnd, msg, wp, lp) is { } result) return result;
        }
        catch (Exception ex) { ErrorLog.Write(ex); }
        return Win32.DefWindowProcW(hwnd, msg, wp, lp);
    }

    private static nint? Handle(nint hwnd, uint msg, nint wp, nint lp)
    {
        switch (msg)
        {
            case Win32.WM_ERASEBKGND: return 1;
            case Win32.WM_PAINT: Paint(hwnd); return 0;
            // Everything but the buttons moves it when dragged, as the title of a window does.
            case Win32.WM_NCHITTEST:
                const int client = 1, caption = 2;
                return ButtonAt(Win32.PointFrom(lp)) != DiscardAnswer.None ? client : caption;
            case Win32.WM_SETCURSOR:
                Win32.SetCursor(Win32.LoadCursorW(0, s_hover != DiscardAnswer.None ? 32649 : 32512));
                return 1;
            case Win32.WM_MOUSEMOVE or Win32.WM_NCMOUSEMOVE or Win32.WM_TIMER:
                Win32.GetCursorPos(out var mouse);
                Change(s_focus, Win32.WindowFromPoint(mouse) == hwnd ? ButtonAt(mouse) : DiscardAnswer.None);
                return 0;
            case Win32.WM_LBUTTONDOWN:
                s_pressed = Environment.TickCount64 - s_shownAt < DoubleClickTime ? DiscardAnswer.None : s_layout!.ButtonAt(Win32.PointFrom(lp));
                if (s_pressed != DiscardAnswer.None) Change(s_pressed, s_hover);
                return 0;
            case Win32.WM_LBUTTONUP:
                var pressed = s_pressed;
                s_pressed = DiscardAnswer.None;
                if (s_layout!.ButtonAt(Win32.PointFrom(lp)) == pressed) Answer(pressed);
                return 0;
            case Win32.WM_KEYDOWN when (lp & 0x40000000) == 0: // not one that is held down
                switch ((int)wp)
                {
                    case Win32.VK_ESCAPE: Answer(DiscardAnswer.Keep); break;
                    case Win32.VK_RETURN or ' ': Answer(s_focus); break;
                    case Win32.VK_TAB or Win32.VK_LEFT or Win32.VK_RIGHT: Change(s_focus == DiscardAnswer.Keep ? DiscardAnswer.Discard : DiscardAnswer.Keep, s_hover); break;
                }
                return 0;
            case Win32.WM_CLOSE: Answer(DiscardAnswer.Keep); return 0;
        }
        return null;
    }

    private static DiscardAnswer ButtonAt(PointI screen)
    {
        Win32.GetWindowRect(s_hwnd, out var r);
        return s_layout!.ButtonAt(new PointI(screen.X - r.L, screen.Y - r.T));
    }

    private static void Change(DiscardAnswer focus, DiscardAnswer hover)
    {
        if ((focus, hover) == (s_focus, s_hover)) return;
        (s_focus, s_hover) = (focus, hover);
        Win32.InvalidateRect(s_hwnd, s_layout!.Panel, 0);
    }

    private static void Paint(nint hwnd)
    {
        nint dc = Win32.BeginPaint(hwnd, out var ps);
        if (s_buffer != null && s_layout != null)
        {
            var s = s_buffer.AsSurface();
            s.Fill(s_layout.Panel, Bar.Fill);
            s_layout.Paint(s, s_focus, s_hover);
            Win32.GdiFlush();
            Win32.BitBlt(dc, 0, 0, s_buffer.Width, s_buffer.Height, s_buffer.Hdc, 0, 0, Win32.SRCCOPY);
        }
        Win32.EndPaint(hwnd, ps);
    }
}
