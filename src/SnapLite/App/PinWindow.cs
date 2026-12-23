using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.App;

/// <summary>
/// A picture that stays in front of all windows, to compare or copy from while working in another app. Dragged like
/// a window, zoomed with the wheel, made see-through with Ctrl and the wheel, closed with a double click or Esc.
/// </summary>
internal sealed unsafe class PinWindow
{
    private const string ClassName = "SnapLite.Pin";
    private const int Edge = 1, MinSize = 24, MinOpacity = 20;
    private enum Command { Copy = 1, Save, FullSize, Opaque, HalfOpaque, Close, CloseAll }

    private static readonly List<PinWindow> s_open = [];

    private readonly Settings _settings;
    private readonly Action<PixelCopy, string, ImageFormat> _save;
    private readonly Bitmap32 _picture;
    private readonly nint _hwnd;
    private float _zoom = 1;
    private int _opacity = 100, _wheel;
    private bool _active;

    /// <param name="save">Encodes and writes the picture in the background.</param>
    /// <param name="at">Where the picture goes on the screen.</param>
    public static void Open(Settings settings, Action<PixelCopy, string, ImageFormat> save, Bitmap32 image, RectI area, PointI at)
    {
        const uint dropShadow = 0x20000;
        if (s_open.Count == 0) Win32.RegisterClass(ClassName, &WndProc, style: dropShadow);
        var pin = new PinWindow(settings, save, image, area, at);
        if (pin._hwnd == 0) { pin._picture.Dispose(); return; }
        s_open.Add(pin);
        Win32.ShowWindow(pin._hwnd, 5);
        Win32.UpdateWindow(pin._hwnd);
    }

    private PinWindow(Settings settings, Action<PixelCopy, string, ImageFormat> save, Bitmap32 image, RectI area, PointI at)
    {
        (_settings, _save) = (settings, save);
        _picture = new Bitmap32(area.Width, area.Height);
        Win32.GdiFlush();
        for (int y = 0; y < area.Height; y++)
            new ReadOnlySpan<uint>(image.Bits + (long)(area.T + y) * image.Width + area.L, area.Width).CopyTo(new Span<uint>(_picture.Bits + (long)y * area.Width, area.Width));
        _hwnd = Win32.CreateWindowExW(Win32.WS_EX_TOPMOST | Win32.WS_EX_TOOLWINDOW, ClassName, "SnapLite", Win32.WS_POPUP,
            at.X - Edge, at.Y - Edge, area.Width + 2 * Edge, area.Height + 2 * Edge, 0, 0, Win32.GetModuleHandleW(0), 0);
    }

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        try
        {
            if (s_open.Find(p => p._hwnd == hwnd) is { } pin && pin.Handle(msg, wp, lp) is { } result) return result;
        }
        catch (Exception ex) { ErrorLog.Write(ex); }
        return Win32.DefWindowProcW(hwnd, msg, wp, lp);
    }

    private nint? Handle(uint msg, nint wp, nint lp)
    {
        const uint activate = 0x6, titleDoubleClick = 0xA3, titleRightUp = 0xA5, dpiChanged = Win32.WM_DPICHANGED;
        switch (msg)
        {
            case Win32.WM_ERASEBKGND: return 1;
            case Win32.WM_PAINT: Paint(); return 0;
            case Win32.WM_NCHITTEST: return 2; // all of it is a title bar, so Windows moves it when dragged
            case titleDoubleClick: Close(); return 0;
            case titleRightUp: ShowMenu(); return 0;
            case activate:
                _active = (wp & 0xFFFF) != 0;
                Win32.InvalidateRect(_hwnd, new RectI(0, 0, 1 << 15, 1 << 15), 0);
                return null;
            case Win32.WM_MOUSEWHEEL:
                _wheel += Win32.HiWord(wp);
                int steps = _wheel / 120;
                _wheel %= 120;
                if (Win32.IsDown(Win32.VK_CONTROL)) SetOpacity(_opacity + 10 * steps);
                else ZoomBy(steps, Win32.PointFrom(lp));
                return 0;
            case Win32.WM_KEYDOWN: return KeyDown((int)wp, Win32.IsDown(Win32.VK_CONTROL)) ? 0 : null;
            case dpiChanged: return 0; // the picture stays as large as it was on the screen
            case Win32.WM_DESTROY:
                s_open.Remove(this);
                _picture.Dispose();
                Win32.SetProcessWorkingSetSize(Win32.GetCurrentProcess(), -1, -1);
                return 0;
            default: return null;
        }
    }

    private bool KeyDown(int vk, bool ctrl)
    {
        switch (vk)
        {
            case Win32.VK_ESCAPE: Close(); return true;
            case 'C' when ctrl: Copy(); return true;
            case 'S' when ctrl: Save(); return true;
            case '0': SetZoom(1, Center()); return true;
            case 0xBB or 0x6B: ZoomBy(1, Center()); return true; // + beside the digits and on the number pad
            case 0xBD or 0x6D: ZoomBy(-1, Center()); return true;
            default: return false;
        }
    }

    private void Close() => Win32.DestroyWindow(_hwnd);

    private PointI Center()
    {
        Win32.GetWindowRect(_hwnd, out var r);
        return new PointI((r.L + r.R) / 2, (r.T + r.B) / 2);
    }

    private void ZoomBy(int steps, PointI at) => SetZoom(_zoom * MathF.Pow(1.1f, steps), at);

    /// <summary>What is at a point of the screen stays there.</summary>
    private void SetZoom(float zoom, PointI at)
    {
        // Back to the exact size when passing it, or the text would stay a little blurred.
        if ((_zoom < 1 && zoom > 1) || (_zoom > 1 && zoom < 1) || Math.Abs(zoom - 1) < 0.03f) zoom = 1;
        float smallest = Math.Min(1, (float)MinSize / Math.Min(_picture.Width, _picture.Height));
        zoom = Math.Clamp(zoom, Math.Max(0.1f, smallest), 8);
        Win32.GetWindowRect(_hwnd, out var r);
        float change = zoom / _zoom;
        _zoom = zoom;
        int w = (int)MathF.Round(_picture.Width * zoom), h = (int)MathF.Round(_picture.Height * zoom);
        int x = at.X - (int)((at.X - r.L) * change), y = at.Y - (int)((at.Y - r.T) * change);
        const uint noZOrder = 0x4, noActivate = 0x10;
        Win32.SetWindowPos(_hwnd, 0, x, y, w + 2 * Edge, h + 2 * Edge, noZOrder | noActivate);
        Win32.InvalidateRect(_hwnd, new RectI(0, 0, w + 2 * Edge, h + 2 * Edge), 0);
    }

    private void SetOpacity(int percent)
    {
        _opacity = Math.Clamp(percent, MinOpacity, 100);
        nint style = Win32.GetWindowLongPtrW(_hwnd, Win32.GWL_EXSTYLE);
        // Only while it is see-through: such windows have no shadow.
        Win32.SetWindowLongPtrW(_hwnd, Win32.GWL_EXSTYLE, _opacity < 100 ? style | (nint)Win32.WS_EX_LAYERED : style & ~(nint)Win32.WS_EX_LAYERED);
        if (_opacity < 100) Win32.SetLayeredWindowAttributes(_hwnd, 0, (byte)(_opacity * 255 / 100), 2);
        Win32.InvalidateRect(_hwnd, new RectI(0, 0, 1 << 15, 1 << 15), 0);
    }

    private void Copy()
    {
        if (!ImageExport.CopyToClipboard(_hwnd, _picture, _picture.Bounds)) Win32.MessageBoxW(_hwnd, Strings.ClipboardBusy, "SnapLite", 0x30);
    }

    private void Save()
    {
        if (FileDialogs.ImagePath(_hwnd, _settings) is var (path, format)) _save(new PixelCopy(_picture, _picture.Bounds), path, format);
    }

    private void ShowMenu()
    {
        Command command;
        using (var menu = new PopupMenu())
        {
            menu.Add((int)Command.Copy, Strings.CopyShort + "\tCtrl+C", Glyph.Copy);
            menu.Add((int)Command.Save, Strings.SaveShort + "\tCtrl+S", Glyph.Save);
            menu.AddSeparator();
            menu.Add((int)Command.FullSize, $"{Strings.PinFullSize}\t0", isChecked: _zoom == 1);
            menu.Add((int)Command.Opaque, Strings.PinOpaque, isChecked: _opacity == 100);
            menu.Add((int)Command.HalfOpaque, Strings.PinSeeThrough, isChecked: _opacity < 100);
            menu.AddSeparator();
            menu.Add((int)Command.Close, Strings.PinClose + "\tEsc", Glyph.Close);
            if (s_open.Count > 1) menu.Add((int)Command.CloseAll, Strings.PinCloseAll);
            command = (Command)menu.Show(_hwnd);
        }
        switch (command)
        {
            case Command.Copy: Copy(); break;
            case Command.Save: Save(); break;
            case Command.FullSize: SetZoom(1, Center()); break;
            case Command.Opaque: SetOpacity(100); break;
            case Command.HalfOpaque: SetOpacity(50); break;
            case Command.Close: Close(); break;
            case Command.CloseAll: foreach (var pin in s_open.ToArray()) pin.Close(); break;
        }
    }

    private void Paint()
    {
        nint dc = Win32.BeginPaint(_hwnd, out var ps);
        Win32.GetClientRect(_hwnd, out var r);
        nint brush = Win32.CreateSolidBrush(ColorRef(_active ? Bar.Accent : Bar.InkOff));
        foreach (var side in (ReadOnlySpan<RectI>)[r with { B = Edge }, r with { T = r.B - Edge }, r with { R = Edge }, r with { L = r.R - Edge }]) Win32.FillRect(dc, side, brush);
        Win32.DeleteObject(brush);
        int w = r.Width - 2 * Edge, h = r.Height - 2 * Edge;
        const int halftone = 4;
        Win32.SetStretchBltMode(dc, halftone);
        if (w == _picture.Width && h == _picture.Height) Win32.BitBlt(dc, Edge, Edge, w, h, _picture.Hdc, 0, 0, Win32.SRCCOPY);
        else Win32.StretchBlt(dc, Edge, Edge, w, h, _picture.Hdc, 0, 0, _picture.Width, _picture.Height, Win32.SRCCOPY);
        Win32.EndPaint(_hwnd, ps);
    }

    private static uint ColorRef(uint argb) => (argb & 0xFF) << 16 | argb & 0xFF00 | argb >> 16 & 0xFF;
}
