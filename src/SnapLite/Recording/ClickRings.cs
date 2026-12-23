namespace SnapLite.Recording;

/// <summary>Where the mouse was clicked over the last moments, for the ring that marks a click in the video.</summary>
internal sealed class ClickRings
{
    /// <summary>How long a ring grows and fades.</summary>
    public const long Duration = RecordingClock.Second * 45 / 100;
    /// <summary>Pictures of one ring: a new one in almost every frame at 60 frames per second.</summary>
    public const int Steps = 24;

    private readonly Lock _lock = new();
    private readonly (long Moment, PointI At)[] _clicks = new (long, PointI)[8];
    private long _count;

    public void Add(long moment, PointI at)
    {
        lock (_lock) _clicks[_count++ % _clicks.Length] = (moment, at);
    }

    /// <summary>The rings in the picture of a moment, as late as the pointer (<see cref="PointerPath.Delay"/>).</summary>
    /// <returns>How many; the step of each says how far it has faded.</returns>
    public int For(long moment, Span<(PointI At, int Step)> rings)
    {
        moment -= PointerPath.Delay;
        int n = 0;
        lock (_lock)
        {
            for (long i = Math.Max(0, _count - _clicks.Length); i < _count && n < rings.Length; i++)
            {
                var (at, age) = (_clicks[i % _clicks.Length].At, moment - _clicks[i % _clicks.Length].Moment);
                if (age is >= 0 and < Duration) rings[n++] = (at, (int)(age * Steps / Duration));
            }
        }
        return n;
    }

    /// <param name="scale">Pixels of the video per 96-dpi pixel of the screen.</param>
    public static int SizeOf(float scale) => 2 * (int)MathF.Ceiling(27 * scale) + 1;

    /// <summary>Draws one step of the ring: yellow, as highlighters are, with premultiplied alpha.</summary>
    public static void Draw(Span<uint> pixels, int size, int step, float scale)
    {
        float t = (float)step / Steps, eased = 1 - (1 - t) * (1 - t), fade = 1 - t * t;
        float radius = (12 + 13 * eased) * scale, width = 2.5f * scale, c = size / 2f;
        for (int y = 0; y < size; y++)
            for (int x = 0; x < size; x++)
            {
                float d = MathF.Sqrt((x + 0.5f - c) * (x + 0.5f - c) + (y + 0.5f - c) * (y + 0.5f - c));
                float inside = Math.Clamp(radius - d + 0.5f, 0, 1), ring = Math.Clamp(width / 2 - MathF.Abs(d - radius) + 0.5f, 0, 1);
                float alpha = fade * (1 - (1 - 0.30f * inside) * (1 - 0.95f * ring));
                uint Part(uint value) => (uint)(value * alpha + 0.5f);
                pixels[y * size + x] = Part(255) << 24 | Part(0xFF) << 16 | Part(0xC8) << 8 | Part(0x0A);
            }
    }
}
