using System.Runtime.InteropServices;
using SnapLite.Interop;

namespace SnapLite.Imaging;

/// <param name="Handle">The window.</param>
/// <param name="Bounds">Its visible area, relative to the top left corner of the captured screen area.</param>
internal readonly record struct AppWindow(nint Handle, RectI Bounds);

/// <summary>Finds the app windows that can be captured with a click.</summary>
internal static unsafe class WindowList
{
    // Some apps surround their windows with thin helper windows that draw a shadow or a glow.
    private const int MinSize = 24;

    private static readonly List<AppWindow> s_found = [];
    private static RectI s_screen;

    /// <summary>The visible windows from front to back.</summary>
    public static List<AppWindow> Find(RectI screen)
    {
        s_screen = screen;
        s_found.Clear();
        Win32.EnumWindows(&Visit, 0);
        return [.. s_found];
    }

    [UnmanagedCallersOnly]
    private static int Visit(nint hwnd, nint lp)
    {
        if (IsShown(hwnd) && !IsDesktop(hwnd))
        {
            // Unlike GetWindowRect, this leaves out the invisible border used for resizing.
            RectI bounds;
            if (Win32.DwmGetWindowAttribute(hwnd, Win32.DWMWA_EXTENDED_FRAME_BOUNDS, &bounds, sizeof(RectI)) == 0)
            {
                bounds = bounds.Intersect(s_screen).Offset(-s_screen.L, -s_screen.T);
                if (bounds.Width >= MinSize && bounds.Height >= MinSize) s_found.Add(new AppWindow(hwnd, bounds));
            }
        }
        return 1;
    }

    private static bool IsShown(nint hwnd)
    {
        if (Win32.IsWindowVisible(hwnd) == 0 || Win32.IsIconic(hwnd) != 0) return false;
        // The mouse passes through these, so they are decoration on top of what the user points at.
        if ((Win32.GetWindowLongPtrW(hwnd, Win32.GWL_EXSTYLE) & (nint)Win32.WS_EX_TRANSPARENT) != 0) return false;
        // Suspended store apps and windows on other virtual desktops count as visible but are cloaked.
        int cloaked;
        return Win32.DwmGetWindowAttribute(hwnd, Win32.DWMWA_CLOAKED, &cloaked, sizeof(int)) != 0 || cloaked == 0;
    }

    private static bool IsDesktop(nint hwnd)
    {
        char* buffer = stackalloc char[16];
        var name = new ReadOnlySpan<char>(buffer, Win32.GetClassNameW(hwnd, buffer, 16));
        return name is "Progman" or "WorkerW";
    }
}
