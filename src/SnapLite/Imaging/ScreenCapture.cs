using System.Runtime.InteropServices;
using SnapLite.Interop;

namespace SnapLite.Imaging;

internal static unsafe class ScreenCapture
{
    private static readonly List<(RectI Bounds, RectI Work)> s_monitors = [];

    /// <summary>All monitors together, in screen coordinates.</summary>
    public static RectI VirtualScreen() => RectI.FromSize(
        Win32.GetSystemMetrics(76), Win32.GetSystemMetrics(77), Win32.GetSystemMetrics(78), Win32.GetSystemMetrics(79));

    public static Bitmap32 Capture(RectI screen, bool includeCursor)
    {
        var bitmap = new Bitmap32(screen.Width, screen.Height);
        nint dc = Win32.GetDC(0);
        int ok = Win32.BitBlt(bitmap.Hdc, 0, 0, screen.Width, screen.Height, dc, screen.L, screen.T, Win32.SRCCOPY);
        Win32.ReleaseDC(0, dc);
        if (ok == 0)
        {
            // Happens on the lock screen and on UAC prompts, which Windows does not let apps read.
            bitmap.Dispose();
            throw new InvalidOperationException(Strings.ScreenUnreadable);
        }
        if (includeCursor) DrawCursor(bitmap, screen);
        Win32.GdiFlush();
        return bitmap;
    }

    /// <summary>Removes the taskbars from a picture of the given screen area and returns the part that is left.</summary>
    public static RectI RemoveTaskbars(Bitmap32 image, RectI screen)
    {
        s_monitors.Clear();
        Win32.EnumDisplayMonitors(0, null, &AddMonitor, 0);
        return KeepWorkAreas(image, s_monitors.Select(m => (m.Bounds.Offset(-screen.L, -screen.T), m.Work.Offset(-screen.L, -screen.T))));
    }

    /// <summary>With several monitors a taskbar can lie in the middle of the picture, so it is blanked and not just cut off.</summary>
    public static RectI KeepWorkAreas(Bitmap32 image, IEnumerable<(RectI Bounds, RectI Work)> monitors)
    {
        var kept = default(RectI);
        foreach (var (bounds, work) in monitors)
        {
            foreach (var taskbar in bounds.Except(work)) image.AsSurface().Fill(taskbar, 0xFF000000);
            kept = kept.Union(work);
        }
        return kept.Intersect(image.Bounds) is { IsEmpty: false } area ? area : image.Bounds;
    }

    /// <summary>The monitor that shows most of an area, or the nearest one. The scale is 1.5 for 150 %.</summary>
    public static (RectI Bounds, RectI Work, float Scale) MonitorAt(RectI area)
    {
        nint monitor = Win32.MonitorFromRect(area, 2);
        var info = new MonitorInfo { Size = sizeof(MonitorInfo) };
        Win32.GetMonitorInfoW(monitor, ref info);
        return (info.Monitor, info.Work, Win32.GetDpiForMonitor(monitor, 0, out uint dpi, out _) == 0 ? dpi / 96f : 1);
    }

    private static readonly List<(nint Handle, RectI Bounds)> s_handles = [];

    /// <summary>Every monitor with its bounds in screen pixels.</summary>
    public static List<(nint Handle, RectI Bounds)> Monitors()
    {
        s_handles.Clear();
        Win32.EnumDisplayMonitors(0, null, &AddHandle, 0);
        return [.. s_handles];
    }

    [UnmanagedCallersOnly]
    private static int AddHandle(nint monitor, nint dc, RectI* bounds, nint lp)
    {
        s_handles.Add((monitor, *bounds));
        return 1;
    }

    [UnmanagedCallersOnly]
    private static int AddMonitor(nint monitor, nint dc, RectI* bounds, nint lp)
    {
        var info = new MonitorInfo { Size = sizeof(MonitorInfo) };
        if (Win32.GetMonitorInfoW(monitor, ref info) != 0) s_monitors.Add((info.Monitor, info.Work));
        return 1;
    }

    private static void DrawCursor(Bitmap32 bitmap, RectI screen)
    {
        var info = new CursorInfo { Size = sizeof(CursorInfo) };
        if (Win32.GetCursorInfo(ref info) == 0 || info.Flags != 1 || Win32.GetIconInfo(info.Cursor, out var icon) == 0) return;
        Win32.DrawIconEx(bitmap.Hdc, info.Pos.X - icon.XHotspot - screen.L, info.Pos.Y - icon.YHotspot - screen.T, info.Cursor, 0, 0, 0, 0, 3);
        if (icon.Mask != 0) Win32.DeleteObject(icon.Mask);
        if (icon.Color != 0) Win32.DeleteObject(icon.Color);
    }
}
