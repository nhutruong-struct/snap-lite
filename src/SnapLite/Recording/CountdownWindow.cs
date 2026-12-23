using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>The seconds left until recording begins, as a large number in a ring that empties.</summary>
internal static class CountdownFace
{
    public static int SizeOf(float scale) => (int)(132 * scale);

    /// <summary>The number to show: 3 for the whole first second of three.</summary>
    /// <param name="left">Time left, in 100 ns units.</param>
    public static int NumberFor(long left) => (int)((left + RecordingClock.Second - 1) / RecordingClock.Second);

    /// <summary>In the middle of the area, moved so that all of it is on the monitor.</summary>
    public static RectI Place(RectI area, RectI monitor, float scale)
    {
        int size = SizeOf(scale);
        int x = Math.Clamp(area.L + (area.Width - size) / 2, monitor.L, Math.Max(monitor.L, monitor.R - size));
        int y = Math.Clamp(area.T + (area.Height - size) / 2, monitor.T, Math.Max(monitor.T, monitor.B - size));
        return RectI.FromSize(x, y, size, size);
    }

    /// <param name="part">How much of the whole time is left, from 1 to 0.</param>
    public static void Paint(Surface s, int number, float part, float scale)
    {
        int size = SizeOf(scale), font = (int)(60 * scale);
        s.Fill(new RectI(0, 0, size, size), RecorderBarLayout.Background);
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            float at = 14 * scale, d = size - 2 * at, width = 5 * scale;
            g.Ellipse(0xFF3C444D, width, at, at, d, d);
            if (part > 0) g.Arc(RecorderBarLayout.Red, width, at, at, d, d, -90, 360 * Math.Min(part, 1));
        }
        string text = number.ToString();
        TextPainter.Draw(s, text, (size - TextPainter.MeasureWidth(text, font, typed: true)) / 2, (size - TextPainter.LineHeight(font, typed: true)) / 2,
            font, RecorderBarLayout.Ink, typed: true);
    }
}

/// <summary>
/// Shows the countdown over the area to record. Clicks go through it, so the user can still arrange what is below,
/// and it is left out of the video like the bar. It closes by itself.
/// </summary>
internal static unsafe class CountdownWindow
{
    private const string ClassName = "SnapLite.Countdown";
    private const nuint Tick = 1;
    /// <summary>Gone this long before the first frame, for Windows versions that cannot leave a window out of a capture.</summary>
    private const long Early = RecordingClock.Second / 10;

    private static nint s_hwnd;
    private static long s_from, s_to;
    private static float s_scale;
    private static Bitmap32? s_buffer;

    /// <param name="to">When recording begins, on the clock of <see cref="RecordingClock.Now"/>.</param>
    public static void Show(RectI area, RectI monitor, float scale, long from, long to)
    {
        Close();
        if (to - from <= Early) return;
        (s_from, s_to, s_scale) = (from, to, scale);
        Win32.RegisterClass(ClassName, &WndProc);
        var r = CountdownFace.Place(area, monitor, scale);
        s_hwnd = Win32.CreateWindowExW(
            Win32.WS_EX_TOPMOST | Win32.WS_EX_TOOLWINDOW | Win32.WS_EX_NOACTIVATE | Win32.WS_EX_TRANSPARENT | Win32.WS_EX_LAYERED,
            ClassName, "SnapLite", Win32.WS_POPUP, r.L, r.T, r.Width, r.Height, 0, 0, Win32.GetModuleHandleW(0), 0);
        if (s_hwnd == 0) return; // the bar still says that recording is coming
        Recorder.KeepOutOfCaptures(s_hwnd);
        Win32.SetLayeredWindowAttributes(s_hwnd, 0, 232, 2);
        s_buffer = new Bitmap32(r.Width, r.Height);
        Win32.ShowWindow(s_hwnd, 4); // without activating it
        Win32.SetTimer(s_hwnd, Tick, 33, 0);
    }

    public static void Close()
    {
        if (s_hwnd == 0) return;
        Win32.DestroyWindow(s_hwnd);
        s_hwnd = 0;
        s_buffer?.Dispose();
        s_buffer = null;
    }

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        try
        {
            switch (msg)
            {
                case Win32.WM_ERASEBKGND: return 1;
                case Win32.WM_TIMER:
                    if (s_to - RecordingClock.Now <= Early) Close();
                    else if (s_buffer != null) Win32.InvalidateRect(hwnd, s_buffer.Bounds, 0);
                    return 0;
                case Win32.WM_PAINT: Paint(hwnd); return 0;
            }
        }
        catch (Exception ex) { ErrorLog.Write(ex); }
        return Win32.DefWindowProcW(hwnd, msg, wp, lp);
    }

    private static void Paint(nint hwnd)
    {
        nint dc = Win32.BeginPaint(hwnd, out var ps);
        if (s_buffer != null)
        {
            long left = Math.Max(1, s_to - RecordingClock.Now);
            CountdownFace.Paint(s_buffer.AsSurface(), CountdownFace.NumberFor(left), (float)left / (s_to - s_from), s_scale);
            Win32.GdiFlush();
            Win32.BitBlt(dc, 0, 0, s_buffer.Width, s_buffer.Height, s_buffer.Hdc, 0, 0, Win32.SRCCOPY);
        }
        Win32.EndPaint(hwnd, ps);
    }
}
