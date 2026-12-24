using System.Globalization;
using SnapLite.Interop;

namespace SnapLite.Imaging;

/// <summary>Where the date and time go in a picture or a video. In the order of the settings: from left to right, first at the top.</summary>
internal enum StampPlace { None, TopLeft, Top, TopRight, BottomLeft, Bottom, BottomRight }

/// <summary>
/// The date and time in a picture or a video: white on a dark plate that lets a little of what is below through, so
/// that it can be read on anything. It is drawn into pixels of its own with premultiplied alpha, because a picture
/// takes it on the processor and a video on the GPU.
/// </summary>
internal sealed unsafe class Stamp(StampPlace place)
{
    private const int Smallest = 8; // pixels; below that nobody could read it
    private const float Plate = 0.6f;

    private string _text = "";
    private int _font;

    public DateTime Time { get; set; }
    /// <summary>Where it is, or empty: there is to be none, or the area has no room for it.</summary>
    public RectI Rect { get; private set; }
    public uint[] Pixels { get; private set; } = [];

    public static string TextOf(DateTime time) => time.ToString(Strings.DateAndTime, CultureInfo.InvariantCulture);

    /// <summary>Moves it to its place in an area, smaller than usual where there is little room. Returns whether its pixels changed.</summary>
    /// <param name="scale">Of the monitor: 1.5 for 150 %.</param>
    public bool Fit(RectI area, float scale)
    {
        Rect = default;
        if (place == StampPlace.None || area.IsEmpty) return false;
        string text = TextOf(Time);
        for (int font = Math.Max(Smallest, (int)(14 * scale)); font >= Smallest; font--)
        {
            int margin = font * 3 / 4, w = TextPainter.MeasureWidth(text, font, typed: true) + font * 5 / 4, h = TextPainter.LineHeight(font, typed: true) + font / 2;
            if (w + 2 * margin > area.Width || h + 2 * margin > area.Height) continue;
            int x = ((int)place % 3) switch { 1 => area.L + margin, 2 => area.L + (area.Width - w) / 2, _ => area.R - margin - w };
            Rect = RectI.FromSize(x, place <= StampPlace.TopRight ? area.T + margin : area.B - margin - h, w, h);
            if (text == _text && font == _font) return false;
            (_text, _font, Pixels) = (text, font, Render(text, font, w, h));
            return true;
        }
        return false;
    }

    private static uint[] Render(string text, int font, int w, int h)
    {
        using var drawn = new Bitmap32(w, h);
        var s = drawn.AsSurface();
        s.Fill(drawn.Bounds, 0xFF000000);
        TextPainter.Draw(s, text, font * 5 / 8, TextPainter.Centre(0, h, font, typed: true), font, 0xFFFFFFFF, typed: true);
        var pixels = new uint[w * h];
        float radius = h / 4f;
        for (int y = 0; y < h; y++)
            for (int x = 0; x < w; x++)
            {
                // How far beyond the straight part of the edge, in the corners.
                float dx = Math.Max(0, Math.Abs(x + 0.5f - w / 2f) - w / 2f + radius), dy = Math.Max(0, Math.Abs(y + 0.5f - h / 2f) - h / 2f + radius);
                float inside = Math.Clamp(radius - MathF.Sqrt(dx * dx + dy * dy) + 0.5f, 0, 1);
                uint white = *s.At(x, y) & 255;
                pixels[y * w + x] = white * 0x010101 | (uint)(white + (255 - white) * inside * Plate + 0.5f) << 24;
            }
        return pixels;
    }

    public void Draw(Surface s)
    {
        var r = Rect.Intersect(s.Area);
        for (int y = r.T; y < r.B; y++)
        {
            uint* to = s.At(r.L, y);
            var from = Pixels.AsSpan((y - Rect.T) * Rect.Width + r.L - Rect.L, r.Width);
            for (int x = 0; x < from.Length; x++)
            {
                uint over = from[x], below = to[x], left = 255 - (over >> 24);
                uint Mix(int shift) => (over >> shift & 255) + ((below >> shift & 255) * left + 127) / 255 << shift;
                to[x] = Mix(16) | Mix(8) | Mix(0);
            }
        }
    }

    /// <summary>Draws it into a picture that is about to be copied or saved. Disposing the result puts back what was there.</summary>
    public Drawn On(Bitmap32 picture)
    {
        Win32.GdiFlush();
        var under = picture.AsSurface().Clip(Rect);
        var before = new uint[under.Area.Width * under.Area.Height];
        for (int y = 0; y < under.Area.Height; y++)
            new ReadOnlySpan<uint>(under.At(under.Area.L, under.Area.T + y), under.Area.Width).CopyTo(before.AsSpan(y * under.Area.Width));
        Draw(under);
        return new Drawn(under, before);
    }

    public readonly struct Drawn(Surface under, uint[] before) : IDisposable
    {
        public void Dispose()
        {
            for (int y = 0; y < under.Area.Height; y++)
                before.AsSpan(y * under.Area.Width, under.Area.Width).CopyTo(new Span<uint>(under.At(under.Area.L, under.Area.T + y), under.Area.Width));
        }
    }
}
