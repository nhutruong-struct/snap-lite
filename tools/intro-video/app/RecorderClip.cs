using SnapLite.Imaging;
using SnapLite.Overlay;
using SnapLite.Recording;

namespace SnapLite.IntroVideo;

/// <summary>A recording: only the app's bar and its countdown, as the desktop goes on below and is up to the scene.</summary>
internal sealed class RecorderClip : Clip
{
    private readonly RecorderBarLayout _bar = new(null, OverlayClip.Scale);
    private readonly PointI _place;
    private readonly Bitmap32 _frame;
    private readonly RectI _area;
    private readonly List<double> _elapsed = [];
    private readonly string _folder, _name;
    private int _countdown;
    private RecorderState _state = RecorderState.Preparing;
    private double _time;
    private bool _sure;

    /// <param name="time">What the clock shows at first, in seconds; none to begin with the countdown.</param>
    public RecorderClip(string folder, string name, PointI mouse, RectI area, double? time = null) : base(folder, name, mouse.X, mouse.Y)
    {
        (_folder, _name, _area) = (folder, name, area);
        _place = RecorderBarLayout.Place(_bar.Panel, area, new(0, 0, OverlayClip.Width, OverlayClip.Height), OverlayClip.Scale);
        _frame = new Bitmap32(_bar.Panel.Width, _bar.Panel.Height);
        if (time is not { } t) return;
        (_state, _time) = (RecorderState.Recording, t);
    }

    protected override CursorKind Cursor => CursorKind.Arrow;

    private RecorderButton Hover => _bar.ButtonAt(new PointI(Mouse.X - _place.X, Mouse.Y - _place.Y), _state);

    protected override void Paint(Action<Bitmap32> save)
    {
        if (_state == RecorderState.Recording) _time += 1.0 / Fps;
        _elapsed.Add(Math.Round(_time, 3));
        var s = _frame.AsSurface();
        s.Fill(_bar.Panel, Bar.Fill);
        _bar.Paint(s, _state, TimeSpan.FromSeconds(_time), Hover, _sure);
        save(_frame);
    }

    protected override void MouseUp(bool shift)
    {
        switch (Hover)
        {
            case RecorderButton.Pause: _state = _state == RecorderState.Paused ? RecorderState.Recording : RecorderState.Paused; break;
            case RecorderButton.Stop: _state = RecorderState.Saving; break;
            case RecorderButton.Discard when _sure: _state = RecorderState.Saving; _sure = false; break;
            case RecorderButton.Discard: _sure = true; break;
        }
    }

    // ---- what the script calls

    public void CountDown(int from)
    {
        _countdown = SaveCountdown(_folder, _name, from);
        for (int i = 0; i < _countdown; i++) Tick();
        _state = RecorderState.Recording;
    }

    /// <summary>Pictures of the number in its ring, one for each frame.</summary>
    /// <returns>How many.</returns>
    public static int SaveCountdown(string folder, string name, int from)
    {
        int size = CountdownFace.SizeOf(OverlayClip.Scale), n = from * Fps;
        using var face = new Bitmap32(size, size);
        for (int i = 0; i < n; i++)
        {
            float left = from - (float)i / Fps;
            CountdownFace.Paint(face.AsSurface(), (int)MathF.Ceiling(left), left / from, OverlayClip.Scale);
            Interop.Win32.GdiFlush();
            Save(face, face.Bounds, Path.Combine(folder, $"{name}-count-{i:0000}.png"));
        }
        return n;
    }

    public void Click(RecorderButton button, double seconds)
    {
        var r = button switch { RecorderButton.Pause => _bar.Pause, RecorderButton.Stop => _bar.Stop, _ => _bar.Discard };
        Move(_place.X + (r.L + r.R) / 2, _place.Y + (r.T + r.B) / 2, seconds);
        Wait(.1);
        Click();
    }

    public override object Describe()
    {
        var count = CountdownFace.Place(_area, new(0, 0, OverlayClip.Width, OverlayClip.Height), OverlayClip.Scale);
        return new
        {
            clip = base.Describe(),
            at = new[] { _place.X, _place.Y, _bar.Panel.Width, _bar.Panel.Height },
            countdownAt = new[] { count.L, count.T, count.Width, count.Height },
            countdown = _countdown,
            elapsed = _elapsed,
        };
    }
}
