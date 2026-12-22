namespace SnapLite.Recording;

/// <summary>
/// Mixes sound sources onto one timeline of 48 kHz stereo frames whose frame 0 is the first video frame. Each
/// source says where its samples belong; small jitter is absorbed so that the sound has no clicks, gaps become
/// silence (Windows sends nothing at all while nothing plays), and what comes too late is dropped instead of
/// pushing the rest out of step with the picture. No Windows calls, so it can be tested with made-up sound.
/// </summary>
internal sealed class AudioMixer
{
    public const int Rate = 48000, Channels = 2;
    /// <summary>Samples this close to where the previous ones ended are taken as following on: 20 ms.</summary>
    public const int Tolerance = Rate / 50;
    /// <summary>How far ahead of what was taken a source may be: 4 s.</summary>
    private const int Capacity = Rate * 4;

    private readonly float[][] _rings;
    private readonly long[] _cursors;

    public AudioMixer(int sources)
    {
        _rings = new float[sources][];
        for (int i = 0; i < sources; i++) _rings[i] = new float[Capacity * Channels];
        _cursors = new long[sources];
    }

    /// <summary>Frames before this one have been taken.</summary>
    public long Taken { get; private set; }
    /// <summary>Frames dropped because they came after their place had been taken, or overlapped earlier ones.</summary>
    public long Dropped { get; private set; }

    /// <summary>Adds interleaved stereo samples that belong at <paramref name="frame"/> (negative: before the video began).</summary>
    public void Add(int source, long frame, ReadOnlySpan<float> samples)
    {
        long count = samples.Length / Channels, cursor = _cursors[source];
        // Close to where the last ones ended: they follow on, whatever the clock says.
        if (Math.Abs(frame - cursor) <= Tolerance && cursor > 0) frame = cursor;
        long skip = Math.Max(0, Math.Max(cursor, Taken) - frame);
        // Frames before 0 came before the video and are not missed.
        Dropped += Math.Max(0, frame + Math.Min(skip, count) - Math.Max(frame, 0));
        if (skip >= count) return;
        frame += skip;
        samples = samples[(int)(skip * Channels)..];
        count -= skip;
        // Too far ahead to hold: keep the newest, the start comes too early to matter.
        long room = Taken + Capacity - frame;
        if (room <= 0) return;
        if (count > room) count = room;
        var ring = _rings[source];
        for (long f = 0; f < count; f++)
        {
            long at = (frame + f) % Capacity * Channels;
            ring[at] = samples[(int)(f * Channels)];
            ring[at + 1] = samples[(int)(f * Channels + 1)];
        }
        _cursors[source] = frame + count;
    }

    /// <summary>
    /// Mixes the frames from <see cref="Taken"/> up to <paramref name="upTo"/> into 16-bit samples; silence where no
    /// source has any. Returns how many frames were written into <paramref name="output"/>.
    /// </summary>
    public int Take(long upTo, Span<short> output)
    {
        long count = Math.Min(upTo - Taken, output.Length / Channels);
        if (count <= 0) return 0;
        for (long f = 0; f < count; f++)
        {
            long at = (Taken + f) % Capacity * Channels;
            for (int c = 0; c < Channels; c++)
            {
                float sum = 0;
                foreach (var ring in _rings)
                {
                    sum += ring[at + c];
                    ring[at + c] = 0;
                }
                output[(int)(f * Channels + c)] = (short)Math.Clamp(MathF.Round(sum * 32767), -32768, 32767);
            }
        }
        Taken += count;
        return (int)count;
    }

    /// <summary>The frame of the timeline at <paramref name="time"/> in 100 ns units.</summary>
    public static long FrameAt(long time) => time >= 0 ? time * 3 / 625 : -((-time * 3 + 624) / 625); // 48000 / 10^7 = 3 / 625

    /// <summary>The time in 100 ns units at which <paramref name="frame"/> starts.</summary>
    public static long TimeOf(long frame) => frame * 625 / 3;
}
