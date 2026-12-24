using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Overlay;
using SnapLite.Recording;

namespace SnapLite.IntroVideo;

/// <summary>A capture: the app's own overlay over the picture of a made-up desktop, on one monitor at 200%.</summary>
internal sealed unsafe class OverlayClip : Clip, IOverlayHost
{
    public const int Width = 1920, Height = 1080, Taskbar = 72;
    public const float Scale = 2;

    private readonly OverlayController _c;
    private readonly Bitmap32 _image, _frame = new(Width, Height);
    private readonly DrawingStyle _style = new();
    private readonly (AppWindow Window, RectI[] Regions)[] _windows;
    private CursorKind _cursor = CursorKind.Cross;
    private int _blink;

    /// <param name="desktop">The desktop as rows of BGRA pixels.</param>
    /// <param name="windows">From front to back: where they are, and the parts that light up in them.</param>
    public OverlayClip(string folder, string name, string desktop, PointI mouse, (RectI Bounds, RectI[] Regions)[] windows, bool record = false, RectI last = default, Stamp? stamp = null)
        : base(folder, name, mouse.X, mouse.Y)
    {
        _image = Load(desktop);
        _windows = [.. windows.Select((w, i) => (new AppWindow(i + 1, w.Bounds), w.Regions))];
        // No wait: the scene shows a countdown in a clip of its own.
        _c = new OverlayController(_image, _style, this, [.. _windows.Select(w => w.Window)], record ? RecordingSetup.Default : null, last, magnify: true, stamp);
        _c.MouseMove(mouse);
    }

    public static Bitmap32 Load(string desktop)
    {
        var image = new Bitmap32(Width, Height);
        using var file = File.OpenRead(desktop);
        file.ReadExactly(new Span<byte>(image.Bits, Width * Height * 4));
        return image;
    }

    protected override CursorKind Cursor => _cursor;

    protected override void Paint(Action<Bitmap32> save)
    {
        if (_c.IsTyping && ++_blink % 16 == 0) _c.BlinkCaret();
        _c.Paint(_frame.AsSurface());
        save(_frame);
    }

    protected override void MouseMoved(bool shift) => _c.MouseMove(Mouse, shift);
    protected override void MouseDown() => _c.MouseDown(Mouse);
    protected override void MouseUp(bool shift) => _c.MouseUp(Mouse, shift);

    // ---- what the script calls

    public void Key(char key) => Press(key, key.ToString(), ctrl: false);
    public void Ctrl(char key) => Press(key, "Ctrl+" + key, ctrl: true);
    public void Enter() => Press(Win32.VK_RETURN, "Enter", ctrl: false);

    private void Press(int vk, string name, bool ctrl)
    {
        Pressed(name);
        if (!_c.KeyDown(vk, ctrl, shift: false)) throw new InvalidOperationException($"{name} did nothing");
        Tick();
    }

    public void Wheel(int steps)
    {
        _c.Wheel(steps);
        Tick();
    }

    public void Back()
    {
        _c.RightClick();
        Tick();
    }

    public void Type(string text, double seconds)
    {
        double each = seconds * Fps / text.Length, due = 0;
        foreach (char c in text)
        {
            _c.Char(c);
            for (due += each; due >= 1; due--) Tick();
        }
    }

    /// <summary>Goes to a button of the toolbar or the recording bar and clicks it.</summary>
    public void Click(ButtonId id, double seconds)
    {
        Point(id, seconds);
        Wait(.1);
        Click();
    }

    /// <summary>Goes to a button, which then says what it does.</summary>
    public void Point(ButtonId id, double seconds)
    {
        var (x, y) = Centre((_c.Toolbar?.Buttons ?? _c.RecordBar?.Buttons ?? _c.Start!.Buttons).RectOf(id));
        Move(x, y, seconds);
    }

    /// <param name="color">Its place in the palette, which has to be open.</param>
    public void Pick(int color, double seconds)
    {
        var (x, y) = Centre(_c.Palette!.ColorCells[color]);
        Move(x, y, seconds);
        Wait(.1);
        Click();
    }

    private static (int X, int Y) Centre(RectI r) => ((r.L + r.R) / 2, (r.T + r.B) / 2);

    // ---- what the app asks its window for

    public void Invalidate(RectI area) { }
    public void SetCursor(CursorKind cursor) => _cursor = cursor;
    public (RectI Bounds, RectI Work, float Scale) MonitorAt(RectI area) => (new(0, 0, Width, Height), new(0, 0, Width, Height - Taskbar), Scale);

    public void FindRegions(AppWindow window, PointI p) =>
        _c.RegionsFound(window.Handle, [.. _windows.First(w => w.Window == window).Regions.Where(r => r.Contains(p))]);

    public string? ClipboardText() => null;
    public bool CopyText(string text) => true;
    public void Copy(RectI area) => Save(area);
    public void Save(RectI area) => Save(_image, area, PathOf("result"));
    public void Pin(RectI area) => Save(area);
    public void SetupChanged(RecordingSetup setup) { }
    public void Record(RectI area) { }
    public void Close() { }
}
