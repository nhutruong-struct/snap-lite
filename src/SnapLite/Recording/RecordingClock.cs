using System.Diagnostics;

namespace SnapLite.Recording;

/// <summary>
/// The time of the video: starts with the first frame and stands still during pauses. Picture and sound both ask it
/// where something belongs, so a pause takes the same piece out of both. It remembers every pause, because sound
/// arrives a little after it was recorded. All times are in 100 ns units; moments are those of <see cref="Now"/>.
/// </summary>
internal sealed class RecordingClock(long start)
{
    public const long Second = 10_000_000;

    private readonly Lock _lock = new();
    /// <summary>In order; the last one ends at <see cref="long.MaxValue"/> while the recording is paused.</summary>
    private readonly List<(long From, long To)> _pauses = [];

    /// <summary>The performance counter in 100 ns units, as Windows stamps sound packets.</summary>
    public static long Now
    {
        get
        {
            long t = Stopwatch.GetTimestamp(), f = Stopwatch.Frequency;
            return t / f * Second + t % f * Second / f;
        }
    }

    public bool IsPaused
    {
        get { lock (_lock) return Paused; }
    }

    private bool Paused => _pauses.Count > 0 && _pauses[^1].To == long.MaxValue;

    public void Pause(long moment)
    {
        lock (_lock) if (!Paused) _pauses.Add((moment, long.MaxValue));
    }

    public void Resume(long moment)
    {
        lock (_lock) if (Paused) _pauses[^1] = (_pauses[^1].From, moment);
    }

    /// <summary>The time of the video at a moment; negative before the first frame.</summary>
    public long TimeAt(long moment)
    {
        long time = moment - start;
        lock (_lock)
        {
            foreach (var (from, to) in _pauses)
            {
                if (moment <= from) break;
                time -= Math.Min(moment, to) - from;
            }
        }
        return time;
    }

    /// <summary>Whether a moment lies in a pause, so that what happened then is not part of the video.</summary>
    public bool WasPausedAt(long moment)
    {
        lock (_lock)
        {
            foreach (var (from, to) in _pauses) if (moment >= from && moment < to) return true;
            return false;
        }
    }
}
