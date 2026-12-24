using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// The way of the mouse pointer over the last moments. New places come in irregularly, over Remote Desktop only some
/// thirty times a second, which looks jerky when each frame of the video takes the newest one. So the pointer is shown
/// as it was <see cref="Delay"/> ago: by then the next place is known, and it can move there evenly. The delay is
/// little more than the age of the picture under it, which has been through the compositor and the capture.
/// The moments are when a place was heard of, not when the hand was there, and the two differ by a few milliseconds
/// each time. Straight lines between the places therefore change their speed at every one of them; the mean over
/// <see cref="Smoothing"/> does not.
/// </summary>
internal sealed class PointerPath
{
    /// <summary>How long the next place may take to be heard of. Few take longer, and the mean covers for those.</summary>
    private const long Lead = RecordingClock.Second / 30;
    private const long Smoothing = RecordingClock.Second / 10;
    private const int Samples = 16;
    public const long Delay = Lead + Smoothing / 2;

    private readonly record struct Place(long Moment, PointI At, nint Cursor);

    private readonly Lock _lock = new();
    /// <summary>More than two seconds of a mouse that never rests: frames may be made up for that late (<see cref="FrameClock"/>).</summary>
    private readonly Place[] _places = new Place[1024];
    private long _count;

    /// <param name="moment">On the clock of <see cref="RecordingClock.Now"/>; never earlier than the last one.</param>
    /// <param name="cursor">What it looks like, or 0 when it is hidden.</param>
    public void Add(long moment, PointI at, nint cursor)
    {
        lock (_lock)
        {
            if (_count > 0 && Last(0) is var last && last.At == at && last.Cursor == cursor) return;
            _places[_count++ % _places.Length] = new Place(moment, at, cursor);
        }
    }

    private Place Last(long back) => _places[(_count - 1 - back) % _places.Length];

    /// <summary>The pointer to show in the picture of a moment, or null when it was hidden.</summary>
    public (float X, float Y, nint Cursor)? For(long moment)
    {
        moment -= Delay;
        lock (_lock)
        {
            if (_count == 0) return null;
            nint cursor = Last(Before(moment)).Cursor;
            if (cursor == 0) return null;
            float x = 0, y = 0;
            for (int i = 0; i < Samples; i++)
            {
                var (atX, atY) = Between(moment - Smoothing / 2 + Smoothing * i / (Samples - 1));
                x += atX;
                y += atY;
            }
            return (x / Samples, y / Samples, cursor);
        }
    }

    /// <summary>How many places are newer than the one it was at; the oldest one stands for all before it.</summary>
    private long Before(long moment)
    {
        long kept = Math.Min(_count, _places.Length), back = 0;
        while (back < kept - 1 && Last(back).Moment > moment) back++;
        return back;
    }

    /// <summary>On the straight line from one place to the next.</summary>
    private (float X, float Y) Between(long moment)
    {
        long back = Before(moment);
        var from = Last(back);
        if (back == 0) return (from.At.X, from.At.Y);
        // After a rest it did not take all that time to the next place: it left shortly before it.
        var to = Last(back - 1);
        long left = Math.Max(from.Moment, to.Moment - Lead);
        float way = Math.Clamp((float)(moment - left) / Math.Max(1, to.Moment - left), 0, 1);
        return (from.At.X + (to.At.X - from.At.X) * way, from.At.Y + (to.At.Y - from.At.Y) * way);
    }
}

/// <summary>Follows the mouse pointer and its clicks on a thread of its own, which a busy processor does not hold up.</summary>
internal sealed unsafe class PointerWatch : IDisposable
{
    private const int Interval = 4; // ms
    private const nint CurrentUser = unchecked((int)0x80000001);

    private readonly nint _stop = Win32.CreateEventW(0, 1, 0, 0);
    private readonly Thread _thread;
    private readonly MouseClicks? _clicks;

    public PointerPath Path { get; } = new();
    public ClickRings? Rings { get; }

    /// <param name="clicks">Set to mark clicks in the video.</param>
    public PointerWatch(MouseClicks? clicks = null)
    {
        _clicks = clicks;
        if (clicks != null) Rings = new ClickRings();
        clicks?.Poll(); // a button that is down already is not a click in the video
        Look();
        _thread = new Thread(Run, 64 * 1024) { Name = "Pointer", IsBackground = true, Priority = ThreadPriority.Highest };
        _thread.Start();
    }

    /// <summary>
    /// Whether the pointer that an app can read is the one on the screen. Windows shows it at another size on monitors
    /// with another scale than the main one, and when the user has made it larger; then the capture has to draw it.
    /// </summary>
    public static bool CanRead(IEnumerable<(nint Handle, RectI Bounds)> monitors)
    {
        int size, bytes = 4;
        const uint dword = 0x10;
        bool standard = Win32.RegGetValueW(CurrentUser, @"Control Panel\Cursors", "CursorBaseSize", dword, 0, (char*)&size, ref bytes) != 0 || size == 32;
        uint system = Win32.GetDpiForSystem();
        return standard && monitors.All(m => Win32.GetDpiForMonitor(m.Handle, 0, out uint dpi, out _) == 0 && dpi == system);
    }

    private void Run()
    {
        nint timer = Win32.CreateWaitableTimerExW(0, 0, 2, 0x1F0003);
        if (timer == 0) timer = Win32.CreateWaitableTimerExW(0, 0, 0, 0x1F0003);
        Win32.SetWaitableTimer(timer, -Interval * 10_000, Interval, 0, 0, 0);
        nint* events = stackalloc nint[] { _stop, timer };
        while (Win32.WaitForMultipleObjects(2, events, 0, 0xFFFFFFFF) != 0) Look();
        Win32.CloseHandle(timer);
    }

    private void Look()
    {
        var info = new CursorInfo { Size = sizeof(CursorInfo) };
        bool shown = Win32.GetCursorInfo(ref info) != 0 && info.Flags == 1;
        Path.Add(RecordingClock.Now, info.Pos, shown ? info.Cursor : 0);
        if (_clicks?.Poll() is { } click) Rings!.Add(RecordingClock.Now, click);
    }

    public void Dispose()
    {
        Win32.SetEvent(_stop);
        _thread.Join();
        Win32.CloseHandle(_stop);
    }
}
