using System.Diagnostics;
using System.Runtime.InteropServices;
using SnapLite.App;
using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.Overlay;

/// <summary>The full-screen window shown while capturing. At most one exists.</summary>
internal sealed unsafe class OverlayWindow : IOverlayHost
{
    private const string ClassName = "SnapLite.Overlay";
    private const int TileRows = 256;
    private const nuint CaretTimer = 1;
    private const uint RegionsMessage = Win32.WM_APP + 1;

    private static OverlayWindow? s_current;
    /// <summary>What was captured or recorded last, in screen pixels.</summary>
    private static RectI s_last;
    private static bool s_registered;

    private readonly nint _hwnd;
    private readonly RectI _screen;
    private readonly OverlayController _controller;
    private readonly Settings _settings;
    private readonly Stamp _stamp;
    private readonly Action<PixelCopy, string, ImageFormat> _save;
    private Action<RectI?>? _record;
    private Bitmap32? _tile;
    private RegionFinder? _finder;
    private (AppWindow Window, PointI Point)? _firstRequest;
    private (nint Window, RectI[] Regions)? _found; // written by the thread of the finder
    private int _wheel;
    private bool _dialogOpen, _firstPaintLogged, _releasing, _ime;
    /// <summary>How often to try again to get the keyboard.</summary>
    private int _frontTries;

    public static bool IsOpen => s_current != null;
    /// <summary>Closes the overlay as if the user had cancelled.</summary>
    public static void CloseCurrent() => s_current?.Close();

    /// <param name="settings">User settings; drawing colour and width and what to record are written back to it.</param>
    /// <param name="save">Encodes and writes the picture in the background.</param>
    /// <param name="record">
    /// Set to choose an area to record instead: receives it in screen pixels, or null when the user closed the overlay.
    /// </param>
    public static void Open(Settings settings, Action<PixelCopy, string, ImageFormat> save, Action<RectI?>? record = null)
    {
        if (s_current != null) return;
        Trace.Start("capture");
        var screen = ScreenCapture.VirtualScreen();
        var image = ScreenCapture.Capture(screen, settings.CaptureCursor);
        Trace.Mark("captured");
        var windows = WindowList.Find(screen);
        Trace.Mark($"{windows.Count} windows found");
        s_current = new OverlayWindow(screen, image, windows, settings, save, record);
        s_current.Show();
    }

    private OverlayWindow(RectI screen, Bitmap32 image, List<AppWindow> windows, Settings settings, Action<PixelCopy, string, ImageFormat> save, Action<RectI?>? record)
    {
        _screen = screen;
        _settings = settings;
        _save = save;
        _record = record;
        _stamp = new Stamp(record == null ? settings.ImageStamp : StampPlace.None) { Time = DateTime.Now };
        _controller = new OverlayController(image, settings.Style, this, windows, record != null ? settings.Recording : null,
            s_last.Offset(-screen.L, -screen.T), settings.Magnifier, _stamp);
        if (!s_registered)
        {
            Win32.RegisterClass(ClassName, &WndProc);
            s_registered = true;
        }
        _hwnd = Win32.CreateWindowExW(Win32.WS_EX_TOPMOST | Win32.WS_EX_TOOLWINDOW, ClassName, "SnapLite", Win32.WS_POPUP,
            screen.L, screen.T, screen.Width, screen.Height, 0, 0, Win32.GetModuleHandleW(0), 0);
        if (_hwnd == 0)
        {
            int error = Marshal.GetLastPInvokeError();
            _controller.Dispose(); // it holds the capture, as large as the screen
            throw new InvalidOperationException(Strings.WindowFailed(error));
        }
        Win32.EnableIme(_hwnd, false);
    }

    private void Show()
    {
        // The window under the mouse is highlighted from the first paint, without waiting for the mouse to move.
        if (Win32.GetCursorPos(out var mouse) != 0) _controller.MouseMove(new PointI(mouse.X - _screen.L, mouse.Y - _screen.T));
        Win32.CloseOpenMenu(); // it is in the picture already
        Win32.ShowWindow(_hwnd, 5);
        _frontTries = 2;
        ComeToFront();
        SetCursor(CursorKind.Cross);
        Win32.UpdateWindow(_hwnd);
        Win32.SetTimer(_hwnd, CaretTimer, 530, 0);
    }

    private void ComeToFront()
    {
        Win32.BringToFront(_hwnd);
        Win32.SetFocus(_hwnd);
        if (Win32.GetForegroundWindow() == _hwnd) _frontTries = 0;
    }

    /// <summary>Letters are text only while something is typed; before and after, an input method would swallow the shortcuts.</summary>
    private void FollowTyping()
    {
        if (s_current != this || _ime == _controller.IsTyping) return;
        _ime = !_ime;
        Win32.EnableIme(_hwnd, _ime);
    }

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        if (s_current is { } self && self._hwnd == hwnd)
        {
            try
            {
                var handled = self.Handle(msg, wp, lp);
                self.FollowTyping();
                if (handled is { } result) return result;
            }
            catch (Exception ex)
            {
                // A stuck full-screen window would lock the user out, so close it whatever went wrong.
                ErrorLog.Write(ex);
                self.Close();
                Win32.MessageBoxW(0, Strings.CaptureFailed(ex.Message), "SnapLite", 0x10);
                return 0;
            }
        }
        return Win32.DefWindowProcW(hwnd, msg, wp, lp);
    }

    private nint? Handle(uint msg, nint wp, nint lp)
    {
        switch (msg)
        {
            case Win32.WM_ERASEBKGND: return 1;
            case Win32.WM_PAINT: Paint(); return 0;
            case Win32.WM_SETCURSOR: return 1;
            case Win32.WM_LBUTTONDOWN:
                Win32.SetCapture(_hwnd);
                _controller.MouseDown(Win32.PointFrom(lp));
                return 0;
            case Win32.WM_MOUSEMOVE: _controller.MouseMove(Win32.PointFrom(lp), Win32.IsDown(Win32.VK_SHIFT)); return 0;
            case Win32.WM_LBUTTONUP:
                // Released first: the button may open a dialog, which needs the mouse.
                _releasing = true;
                Win32.ReleaseCapture();
                _releasing = false;
                _controller.MouseUp(Win32.PointFrom(lp), Win32.IsDown(Win32.VK_SHIFT));
                return 0;
            case Win32.WM_CAPTURECHANGED: if (!_releasing) _controller.CancelDrag(); return 0;
            case Win32.WM_RBUTTONUP: _controller.RightClick(); return 0;
            case Win32.WM_MOUSEWHEEL:
                _wheel += Win32.HiWord(wp);
                _controller.Wheel(_wheel / 120);
                _wheel %= 120;
                return 0;
            case Win32.WM_KEYDOWN:
                // AltGr, which types letters on many keyboards, comes as Ctrl and Alt together.
                bool ctrl = Win32.IsDown(Win32.VK_CONTROL) && !Win32.IsDown(Win32.VK_MENU), repeated = (lp & 0x40000000) != 0;
                if (repeated && !OverlayController.Repeats((int)wp, ctrl)) return 0;
                return _controller.KeyDown((int)wp, ctrl, Win32.IsDown(Win32.VK_SHIFT)) ? 0 : null;
            case Win32.WM_CHAR: _controller.Char((char)wp); return 0;
            case Win32.WM_IME_STARTCOMPOSITION: PlaceImeWindow(); return null;
            case RegionsMessage:
                (nint Window, RectI[] Regions)? found;
                lock (_controller) { found = _found; _found = null; }
                if (found is { } f) _controller.RegionsFound(f.Window, f.Regions);
                return 0;
            case Win32.WM_TIMER:
                if (_frontTries > 0 && !_dialogOpen)
                {
                    _frontTries--;
                    ComeToFront();
                }
                _controller.BlinkCaret();
                return 0;
            // The capture no longer matches the screen.
            case Win32.WM_DISPLAYCHANGE: if (!_dialogOpen) Close(); return 0;
            case Win32.WM_CLOSE: Close(); return 0;
            default: return null;
        }
    }

    private void PlaceImeWindow()
    {
        if (!_controller.IsTyping) return;
        nint imc = Win32.ImmGetContext(_hwnd);
        if (imc == 0) return;
        Win32.ImmSetCompositionWindow(imc, new CompositionForm { Style = 2, Pos = _controller.CaretPosition });
        Win32.ImmReleaseContext(_hwnd, imc);
    }

    private void Paint()
    {
        long started = Stopwatch.GetTimestamp();
        // The exact dirty rectangles, not just their bounding box: a selection drag touches only thin strips.
        nint rgn = Win32.CreateRectRgn(0, 0, 0, 0);
        Win32.GetUpdateRgn(_hwnd, rgn, 0);
        uint size = Win32.GetRegionData(rgn, 0, null);
        var data = new byte[size];
        fixed (byte* p = data)
        {
            Win32.GetRegionData(rgn, size, p);
            Win32.DeleteObject(rgn);
            nint dc = Win32.BeginPaint(_hwnd, out var ps);
            int count = size >= 32 ? *(int*)(p + 8) : 0;
            for (int i = 0; i < count; i++) PaintRect(dc, ((RectI*)(p + 32))[i]);
            Win32.EndPaint(_hwnd, ps);
        }
        if (_firstPaintLogged) { Trace.Paint(started); return; }
        _firstPaintLogged = true;
        Win32.GdiFlush();
        Trace.Mark("overlay visible");
        if (_firstRequest is { } first) FindRegions(first.Window, first.Point);
    }

    private void PaintRect(nint dc, RectI r)
    {
        // Painting in bands keeps the back buffer small even when the whole screen changes.
        for (int y = r.T; y < r.B; y += TileRows)
        {
            var band = new RectI(r.L, y, r.R, Math.Min(r.B, y + TileRows));
            if (_tile == null || _tile.Width < band.Width)
            {
                _tile?.Dispose();
                _tile = new Bitmap32(Math.Max(band.Width, 512), TileRows);
            }
            _controller.Paint(new Surface(_tile, 0, 0, band));
            Win32.GdiFlush();
            Win32.BitBlt(dc, band.L, band.T, band.Width, band.Height, _tile.Hdc, 0, 0, Win32.SRCCOPY);
        }
    }

    public void Close()
    {
        if (s_current != this) return;
        s_current = null;
        Trace.Mark("closing");
        _finder?.Dispose();
        Win32.KillTimer(_hwnd, CaretTimer);
        Win32.DestroyWindow(_hwnd);
        Trace.Mark("window destroyed");
        _tile?.Dispose();
        _controller.Dispose();
        TextPainter.ReleaseFonts();
        // The app now sits idle, possibly for hours: hand the memory back.
        GC.Collect(2, GCCollectionMode.Aggressive, blocking: true, compacting: true);
        Trace.Mark("memory released");
        Win32.SetProcessWorkingSetSize(Win32.GetCurrentProcess(), -1, -1);
        Trace.Mark("closed");
        Trace.Flush();
        // Told last, once the overlay is gone, so that it is not in the recording.
        var record = _record;
        _record = null;
        record?.Invoke(null);
    }

    public void SetupChanged(Recording.RecordingSetup setup) => _settings.Recording = setup;

    public void Record(RectI area)
    {
        Remember(area);
        var record = _record;
        _record = null;
        Close();
        record?.Invoke(area.Offset(_screen.L, _screen.T));
    }

    private void Remember(RectI area) => s_last = area.Offset(_screen.L, _screen.T);

    // ---- IOverlayHost

    public void Invalidate(RectI area)
    {
        if (!area.IsEmpty) Win32.InvalidateRect(_hwnd, area, 0);
    }

    public void SetCursor(CursorKind cursor) => Win32.SetCursor(Win32.LoadCursorW(0, cursor switch
    {
        CursorKind.Cross => 32515,
        CursorKind.Hand => 32649,
        CursorKind.Move => 32646,
        CursorKind.SizeNS => 32645,
        CursorKind.SizeWE => 32644,
        CursorKind.SizeNWSE => 32642,
        CursorKind.SizeNESW => 32643,
        CursorKind.Text => 32513,
        _ => 32512,
    }));

    public (RectI Bounds, RectI Work, float Scale) MonitorAt(RectI area)
    {
        var (bounds, work, scale) = ScreenCapture.MonitorAt(area.Offset(_screen.L, _screen.T));
        return (bounds.Offset(-_screen.L, -_screen.T), work.Offset(-_screen.L, -_screen.T), scale);
    }

    public void FindRegions(AppWindow window, PointI p)
    {
        // Showing the overlay comes first; the work would only slow that down.
        if (!_firstPaintLogged) { _firstRequest = (window, p); return; }
        _finder ??= new RegionFinder(_screen, (handle, regions) =>
        {
            lock (_controller) _found = (handle, regions);
            Win32.PostMessageW(_hwnd, RegionsMessage, 0, 0);
        });
        _finder.Request(window, p);
    }

    public string? ClipboardText()
    {
        if (Win32.OpenClipboard(_hwnd) == 0) return null;
        string? text = null;
        nint memory = Win32.GetClipboardData(13);
        if (memory != 0)
        {
            text = Marshal.PtrToStringUni(Win32.GlobalLock(memory));
            Win32.GlobalUnlock(memory);
        }
        Win32.CloseClipboard();
        return text;
    }

    /// <summary>Puts the date and time into the picture as long as the result is not disposed.</summary>
    private Stamp.Drawn Stamped(RectI area)
    {
        _stamp.Fit(area, MonitorAt(area).Scale);
        return _stamp.On(_controller.Image);
    }

    public bool CopyText(string text) => ImageExport.CopyToClipboard(_hwnd, text);

    public void Pin(RectI area)
    {
        Remember(area);
        // Before the overlay goes, so that the picture does not disappear for a moment.
        using (Stamped(area)) PinWindow.Open(_settings, _save, _controller.Image, area, new PointI(area.L + _screen.L, area.T + _screen.T));
        Close();
    }

    public void Copy(RectI area)
    {
        Remember(area);
        bool copied;
        using (Stamped(area)) copied = ImageExport.CopyToClipboard(_hwnd, _controller.Image, area);
        if (copied) Close();
        else Win32.MessageBoxW(_hwnd, Strings.ClipboardBusy, "SnapLite", 0x30);
    }

    public void Save(RectI area)
    {
        Remember(area);
        _dialogOpen = true;
        var target = FileDialogs.ImagePath(_hwnd, _settings);
        _dialogOpen = false;
        if (target is not var (path, format)) { Win32.SetFocus(_hwnd); return; }
        PixelCopy pixels;
        using (Stamped(area)) pixels = new PixelCopy(_controller.Image, area);
        Close();
        _save(pixels, path, format);
    }
}
