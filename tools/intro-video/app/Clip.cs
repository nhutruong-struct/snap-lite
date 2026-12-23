using SnapLite.Imaging;
using SnapLite.Overlay;

namespace SnapLite.IntroVideo;

/// <summary>
/// One shot of the video: a picture for every frame, and what the scene adds to it by itself, which is the mouse
/// pointer, the captions, the keys and the camera.
/// </summary>
internal abstract unsafe class Clip(string folder, string name, int x, int y)
{
    public const int Fps = 30;

    private static readonly SemaphoreSlim s_slots = new(8);
    private static readonly List<Task> s_saving = [];

    private readonly List<int> _frames = [];
    private readonly List<object[]> _mouse = [], _keys = [], _says = [], _looks = [];
    private readonly List<int> _clicks = [];
    private uint[] _last = [];
    private int _pictures;

    protected (float X, float Y) At = (x, y);
    protected PointI Mouse => new((int)MathF.Round(At.X), (int)MathF.Round(At.Y));
    protected string PathOf(string file) => Path.Combine(folder, $"{name}-{file}.png");
    protected int Now => _frames.Count;

    /// <summary>What is on the screen now.</summary>
    protected abstract void Paint(Action<Bitmap32> save);
    protected abstract CursorKind Cursor { get; }
    protected virtual void MouseMoved(bool shift) { }
    protected virtual void MouseDown() { }
    protected virtual void MouseUp(bool shift) { }

    // ---- what the script calls

    public void Wait(double seconds) { for (int i = (int)Math.Round(seconds * Fps); i > 0; i--) Tick(); }

    /// <summary>Changes the caption to one of the texts in scene.html.</summary>
    public void Say(string id) => _says.Add([Now, id]);

    /// <summary>Moves the camera towards a point of the screen.</summary>
    public void Look(double zoom, int x = 960, int y = 540) => _looks.Add([Now, zoom, x, y]);

    public void Move(int x, int y, double seconds, bool shift = false)
    {
        var from = At;
        int n = Math.Max(1, (int)Math.Round(seconds * Fps));
        // A hand moves in a slight arc.
        float bend = MathF.Min(40, MathF.Sqrt((x - from.X) * (x - from.X) + (y - from.Y) * (y - from.Y)) * .06f);
        for (int i = 1; i <= n; i++)
        {
            float t = Ease((float)i / n), arc = IsDragging ? 0 : bend * MathF.Sin(t * MathF.PI);
            At = (from.X + (x - from.X) * t, from.Y + (y - from.Y) * t - arc);
            MouseMoved(shift);
            Tick();
        }
    }

    protected bool IsDragging { get; private set; }

    public void Click()
    {
        _clicks.Add(Now);
        MouseDown();
        Wait(.07);
        MouseUp(false);
        Tick();
    }

    public void Drag(int x, int y, double seconds, bool shift = false) => Draw([(x, y)], seconds, shift);

    /// <summary>With the button down along some points, which a smooth line joins.</summary>
    public void Draw((int X, int Y)[] points, double seconds, bool shift = false)
    {
        IsDragging = true;
        MouseDown();
        if (points.Length == 1) Move(points[0].X, points[0].Y, seconds, shift);
        else
        {
            (float X, float Y)[] all = [At, .. points.Select(p => ((float)p.X, (float)p.Y))];
            int n = (int)Math.Round(seconds * Fps);
            for (int i = 1; i <= n; i++)
            {
                float t = Ease((float)i / n) * (all.Length - 1);
                int k = Math.Min((int)t, all.Length - 2);
                float u = t - k;
                float Smooth(Func<(float X, float Y), float> of)
                {
                    float a = of(all[Math.Max(0, k - 1)]), b = of(all[k]), c = of(all[k + 1]), d = of(all[Math.Min(all.Length - 1, k + 2)]);
                    return .5f * (2 * b + (c - a) * u + (2 * a - 5 * b + 4 * c - d) * u * u + (3 * b - a - 3 * c + d) * u * u * u);
                }
                At = (Smooth(p => p.X), Smooth(p => p.Y));
                MouseMoved(shift);
                Tick();
            }
        }
        MouseUp(shift);
        IsDragging = false;
        Tick();
    }

    protected void Pressed(string key) => _keys.Add([Now, key]);

    private static float Ease(float v) => v < .5f ? 4 * v * v * v : 1 - MathF.Pow(-2 * v + 2, 3) / 2;

    // ---- frames

    protected void Tick()
    {
        Paint(Keep);
        _frames.Add(_pictures - 1);
        _mouse.Add([MathF.Round(At.X, 1), MathF.Round(At.Y, 1), Cursor.ToString()]);
    }

    /// <summary>Saves the picture unless it looks like the one before.</summary>
    private void Keep(Bitmap32 frame)
    {
        Interop.Win32.GdiFlush();
        var pixels = new ReadOnlySpan<uint>(frame.Bits, frame.Width * frame.Height);
        if (pixels.SequenceEqual(_last)) return;
        _last = pixels.ToArray();
        Save(frame, frame.Bounds, PathOf($"{_pictures++:0000}"));
    }

    public static void Save(Bitmap32 picture, RectI area, string path)
    {
        s_slots.Wait();
        var copy = new PixelCopy(picture, area);
        s_saving.Add(Task.Run(() =>
        {
            try { using (copy) ImageExport.Save(copy, path, ImageFormat.Png, 100); }
            finally { s_slots.Release(); }
        }));
    }

    public static void Finish() => Task.WaitAll([.. s_saving]);

    public virtual object Describe() => new { frames = _frames, mouse = _mouse, clicks = _clicks, keys = _keys, says = _says, looks = _looks };
}
