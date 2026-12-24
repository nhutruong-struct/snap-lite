using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Overlay;

namespace SnapLite.Recording;

/// <summary>
/// The tooltip of the bar shown while recording. It looks like the one of the bar before, clicks go through it, and it
/// is left out of the video.
/// </summary>
internal static unsafe class TipWindow
{
    private const string ClassName = "SnapLite.Tip";

    private static nint s_hwnd;
    private static string s_text = "";
    private static RectI s_place;
    private static float s_scale;

    /// <param name="place">In screen pixels, from <see cref="OverlayPainter.TipRect"/>.</param>
    public static void Show(string text, RectI place, float scale)
    {
        if (s_hwnd == 0)
        {
            Win32.RegisterClass(ClassName, &WndProc);
            s_hwnd = Win32.CreateWindowExW(
                Win32.WS_EX_TOPMOST | Win32.WS_EX_TOOLWINDOW | Win32.WS_EX_NOACTIVATE | Win32.WS_EX_TRANSPARENT | Win32.WS_EX_LAYERED,
                ClassName, "SnapLite", Win32.WS_POPUP, 0, 0, 0, 0, 0, 0, Win32.GetModuleHandleW(0), 0);
            if (s_hwnd == 0) return;
            Recorder.KeepOutOfCaptures(s_hwnd);
            Win32.SetLayeredWindowAttributes(s_hwnd, 0, 255, 2);
        }
        else if (text == s_text && place == s_place) return;
        (s_text, s_place, s_scale) = (text, place, scale);
        const uint noActivate = 0x10, show = 0x40;
        Win32.SetWindowPos(s_hwnd, -1, place.L, place.T, place.Width, place.Height, noActivate | show);
        Win32.InvalidateRect(s_hwnd, new RectI(0, 0, place.Width, place.Height), 0);
    }

    public static void Hide()
    {
        if (s_hwnd == 0) return;
        Win32.DestroyWindow(s_hwnd);
        s_hwnd = 0;
    }

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        try
        {
            switch (msg)
            {
                case Win32.WM_ERASEBKGND: return 1;
                case Win32.WM_PAINT: Paint(hwnd); return 0;
            }
        }
        catch (Exception ex) { ErrorLog.Write(ex); }
        return Win32.DefWindowProcW(hwnd, msg, wp, lp);
    }

    private static void Paint(nint hwnd)
    {
        nint dc = Win32.BeginPaint(hwnd, out var ps);
        if (!s_place.IsEmpty)
        {
            using var buffer = new Bitmap32(s_place.Width, s_place.Height);
            var s = buffer.AsSurface();
            s.Fill(buffer.Bounds, Bar.Fill);
            OverlayPainter.Label(s, s_text, buffer.Bounds, s_scale);
            Win32.GdiFlush();
            Win32.BitBlt(dc, 0, 0, buffer.Width, buffer.Height, buffer.Hdc, 0, 0, Win32.SRCCOPY);
        }
        Win32.EndPaint(hwnd, ps);
    }
}
