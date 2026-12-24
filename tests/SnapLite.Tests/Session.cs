using SnapLite.Imaging;
using SnapLite.Overlay;
using SnapLite.Recording;

// The app draws on a single thread and keeps its fonts and language in static fields, so tests must take turns.
[assembly: CollectionBehavior(DisableTestParallelization = true)]

namespace SnapLite.Tests;

/// <summary>Stands in for the overlay window: one 1280×800 monitor, and it records what the controller asks for.</summary>
internal sealed class FakeHost : IOverlayHost
{
    public RectI Monitor = new(0, 0, 1280, 800);
    public const int TaskbarHeight = 48;
    public float Scale = 1;
    public List<RectI> Dirty = [];
    public CursorKind Cursor;
    public RectI Copied, Saved, Recorded, Pinned;
    public bool Closed;
    public string? Clipboard;
    public RecordingSetup? Setup;
    public (nint Window, PointI Point) Asked;

    public void Invalidate(RectI area) { if (!area.IsEmpty) Dirty.Add(area); }
    public void SetCursor(CursorKind cursor) => Cursor = cursor;
    public (RectI Bounds, RectI Work, float Scale) MonitorAt(RectI area) => (Monitor, Monitor with { B = Monitor.B - TaskbarHeight }, Scale);
    public string? ClipboardText() => Clipboard;
    public void FindRegions(AppWindow window, PointI p) => Asked = (window.Handle, p);
    public void Copy(RectI area) => Copied = area;
    public void Save(RectI area) => Saved = area;
    public void Pin(RectI area) => Pinned = area;
    public bool CopyText(string text) { Clipboard = text; return true; }
    public void SetupChanged(RecordingSetup setup) => Setup = setup;
    public void Record(RectI area) => Recorded = area;
    public void Close() => Closed = true;
}

internal sealed unsafe class Session : IDisposable
{
    public readonly FakeHost Host = new();
    public readonly Bitmap32 Image;
    public readonly DrawingStyle Style = new();
    public readonly OverlayController C;

    public Session(int width = 1280, int height = 800, float scale = 1, List<RectI>? windows = null, bool record = false, RectI last = default, Stamp? stamp = null)
    {
        Image = new Bitmap32(width, height);
        Host.Monitor = Image.Bounds;
        Host.Scale = scale;
        var s = Image.AsSurface();
        for (int y = 0; y < height; y++)
            for (int x = 0; x < width; x++) *s.At(x, y) = 0xE8ECF0;
        s.Fill(new RectI(0, 0, width, 48), 0x2B579A);
        for (int i = 0; i < 14; i++)
            TextPainter.Draw(s, $"Row {i + 1}: account jane.doe - balance 12,345,678 - sample note", 60, 80 + i * 46, 22, 0xFF202830);
        C = new OverlayController(Image, Style, Host, windows?.Select((w, i) => new AppWindow(i + 1, w)).ToList(),
            record ? RecordingSetup.Default : null, last, magnify: true, stamp);
    }

    public void Drag(int x1, int y1, int x2, int y2, bool shift = false)
    {
        C.MouseDown(new PointI(x1, y1));
        for (int i = 1; i <= 8; i++) C.MouseMove(new PointI(x1 + (x2 - x1) * i / 8, y1 + (y2 - y1) * i / 8), shift);
        C.MouseUp(new PointI(x2, y2), shift);
    }

    public void Click(ButtonId id)
    {
        var r = (C.Start?.Buttons ?? C.Toolbar?.Buttons ?? C.RecordBar!.Buttons).RectOf(id);
        var p = new PointI((r.L + r.R) / 2, (r.T + r.B) / 2);
        C.MouseMove(p);
        C.MouseDown(p);
        C.MouseUp(p);
    }

    public void Type(string text) { foreach (char ch in text) C.Char(ch); }

    public uint Pixel(int x, int y) => *Image.AsSurface().At(x, y) & 0xFFFFFF;

    public Bitmap32 Render()
    {
        var frame = new Bitmap32(Image.Width, Image.Height);
        C.Paint(frame.AsSurface());
        return frame;
    }

    public uint[] Snapshot() => new Span<uint>(Image.Bits, Image.Width * Image.Height).ToArray();

    /// <summary>Writes the current picture when SNAPLITE_SHOTS names a folder, for looking at it by eye.</summary>
    public void Shot(string name)
    {
        if (Environment.GetEnvironmentVariable("SNAPLITE_SHOTS") is not { Length: > 0 } folder) return;
        using var frame = Render();
        using var pixels = new PixelCopy(frame, frame.Bounds);
        ImageExport.Save(pixels, Path.Combine(folder, name + ".png"), ImageFormat.Png, 90);
    }

    public void Dispose() => C.Dispose();
}
