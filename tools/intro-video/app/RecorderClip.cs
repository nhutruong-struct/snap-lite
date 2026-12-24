using SnapLite.App;
using SnapLite.Imaging;
using SnapLite.Overlay;
using SnapLite.Recording;

namespace SnapLite.IntroVideo;

/// <summary>A recording: only the app's bar, its tooltips, its countdown and its question, as the desktop goes on below and is up to the scene.</summary>
internal sealed class RecorderClip : Clip
{
    private readonly RecorderBarLayout _bar = new(null, OverlayClip.Scale);
    private PointI _place;
    private readonly List<int[]> _places = [];
    /// <summary>Where the bar is held while it is dragged, from its corner.</summary>
    private PointI? _held;
    private readonly Bitmap32 _frame;
    private readonly RectI _area;
    private readonly List<double> _elapsed = [];
    private readonly string _folder, _name;
    private int _countdown;
    private RecorderState _state = RecorderState.Preparing;
    private double _time;
    /// <summary>What is over the desktop besides the bar in each frame, a tooltip or the question: a picture and its place, or null.</summary>
    private readonly List<object[]?> _over = [];
    private readonly Dictionary<string, object[]> _saved = [];
    private DiscardLayout? _question;
    private RectI _questionAt;
    private static RectI Work => new(0, 0, OverlayClip.Width, OverlayClip.Height - OverlayClip.Taskbar);

    /// <param name="time">What the clock shows at first, in seconds; none to begin with the countdown.</param>
    public RecorderClip(string folder, string name, PointI mouse, RectI area, double? time = null) : base(folder, name, mouse.X, mouse.Y)
    {
        (_folder, _name, _area) = (folder, name, area);
        _place = RecorderBarLayout.Place(_bar.Panel, area, Work, OverlayClip.Scale);
        _frame = new Bitmap32(_bar.Panel.Width, _bar.Panel.Height);
        if (time is not { } t) return;
        (_state, _time) = (RecorderState.Recording, t);
    }

    protected override CursorKind Cursor => Answer != DiscardAnswer.None ? CursorKind.Hand
        : _held != null || Hover == RecorderButton.Move ? CursorKind.Move : Hover != RecorderButton.None ? CursorKind.Hand : CursorKind.Arrow;

    private RecorderButton Hover => _bar.ButtonAt(new PointI(Mouse.X - _place.X, Mouse.Y - _place.Y), _state);

    private DiscardAnswer Answer => _question?.ButtonAt(new PointI(Mouse.X - _questionAt.L, Mouse.Y - _questionAt.T)) ?? DiscardAnswer.None;

    protected override void Paint(Action<Bitmap32> save)
    {
        if (_state == RecorderState.Recording) _time += 1.0 / Fps;
        _elapsed.Add(Math.Round(_time, 3));
        _places.Add([_place.X, _place.Y]);
        var s = _frame.AsSurface();
        s.Fill(_bar.Panel, Bar.Fill);
        _bar.Paint(s, _state, TimeSpan.FromSeconds(_time), Hover);
        save(_frame);
        if (_question is { } question)
            _over.Add(Picture($"ask-{Answer}", _questionAt, p => question.Paint(p, DiscardAnswer.Keep, Answer)));
        else if (Hover != RecorderButton.None && _held == null)
        {
            var keys = new Settings();
            string tip = RecorderBarLayout.TipOf(Hover, _state, keys.RecordHotkey, keys.PauseHotkey);
            var bar = _bar.Panel.Offset(_place.X, _place.Y);
            var at = OverlayPainter.TipRect(tip, _bar.RectOf(Hover).Offset(_place.X, _place.Y), bar, new(0, 0, OverlayClip.Width, OverlayClip.Height), OverlayClip.Scale);
            _over.Add(Picture($"tip-{Hover}-{_state}-{at.L}", at, p => OverlayPainter.Label(p, tip, p.Area, OverlayClip.Scale)));
        }
        else _over.Add(null);
    }

    /// <summary>Saves what it looks like the first time it is there.</summary>
    private object[] Picture(string name, RectI at, Action<Surface> paint)
    {
        if (_saved.TryGetValue(name, out var known)) return known;
        using var picture = new Bitmap32(at.Width, at.Height);
        var s = picture.AsSurface();
        s.Fill(picture.Bounds, Bar.Fill);
        paint(s);
        Interop.Win32.GdiFlush();
        string file = name.ToLowerInvariant();
        Save(picture, picture.Bounds, PathOf(file));
        return _saved[name] = [$"{_name}-{file}", at.L, at.T];
    }

    protected override void MouseDown()
    {
        if (Hover == RecorderButton.Move) _held = new(Mouse.X - _place.X, Mouse.Y - _place.Y);
    }

    protected override void MouseMoved(bool shift)
    {
        if (_held is { } held) _place = new(Mouse.X - held.X, Mouse.Y - held.Y);
    }

    protected override void MouseUp(bool shift)
    {
        _held = null;
        if (Answer is var answer and not DiscardAnswer.None)
        {
            _question = null;
            _state = answer == DiscardAnswer.Discard ? RecorderState.Saving : RecorderState.Recording;
            return;
        }
        switch (Hover)
        {
            case RecorderButton.Pause: _state = _state == RecorderState.Paused ? RecorderState.Recording : RecorderState.Paused; break;
            case RecorderButton.Stop: _state = RecorderState.Saving; break;
            case RecorderButton.Discard:
                _question = new DiscardLayout(RecorderBarLayout.Elapsed(TimeSpan.FromSeconds(_time)), wasPaused: false, OverlayClip.Scale);
                _questionAt = RectI.InMiddle(_area, Work, _question.Panel.Width, _question.Panel.Height);
                _state = RecorderState.Asking;
                break;
        }
    }

    // ---- what the script calls

    /// <param name="to">Where the mouse goes meanwhile, away from the button that cancels.</param>
    public void CountDown(int from, PointI to)
    {
        _countdown = SaveCountdown(_folder, _name, from);
        Move(to.X, to.Y, 1);
        for (int i = Fps; i < _countdown; i++) Tick();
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

    /// <summary>Pictures of the date and time in the corner of a recorded area, one for each second.</summary>
    /// <param name="desktop">What is below them, as rows of BGRA pixels.</param>
    /// <returns>Where they are.</returns>
    public static int[] SaveClock(string folder, string desktop, RectI area, DateTime from, int seconds)
    {
        var stamp = new Stamp(StampPlace.TopRight);
        using var image = OverlayClip.Load(desktop);
        for (int i = 0; i < seconds; i++)
        {
            stamp.Time = from.AddSeconds(i);
            stamp.Fit(area, OverlayClip.Scale);
            using (stamp.On(image)) Save(image, stamp.Rect, Path.Combine(folder, $"clock-{i:0000}.png"));
        }
        return [stamp.Rect.L, stamp.Rect.T];
    }

    public void Click(RecorderButton button, double seconds)
    {
        Click(_bar.RectOf(button).Offset(_place.X, _place.Y), seconds);
        Wait(.1);
    }

    /// <summary>Drags the bar by its handle.</summary>
    public void MoveBar(int dx, int dy, double seconds)
    {
        var r = _bar.Grip.Offset(_place.X, _place.Y);
        Move((r.L + r.R) / 2, (r.T + r.B) / 2, .6);
        Wait(.5); // to see the tooltip
        Drag(Mouse.X + dx, Mouse.Y + dy, seconds);
    }

    /// <summary>Answers the question whether to discard the video.</summary>
    public void Click(DiscardAnswer answer, double seconds) =>
        Click((answer == DiscardAnswer.Discard ? _question!.Discard : _question!.Keep).Offset(_questionAt.L, _questionAt.T), seconds);

    private void Click(RectI r, double seconds)
    {
        Move((r.L + r.R) / 2, (r.T + r.B) / 2, seconds);
        Wait(.25); // to see the tooltip
        Click();
    }

    public override object Describe()
    {
        var count = CountdownFace.Place(_area, new(0, 0, OverlayClip.Width, OverlayClip.Height), OverlayClip.Scale);
        return new
        {
            clip = base.Describe(),
            at = _places,
            countdownAt = new[] { count.L, count.T, count.Width, count.Height },
            countdown = _countdown,
            elapsed = _elapsed,
            over = _over,
        };
    }
}
