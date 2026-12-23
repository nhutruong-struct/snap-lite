using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Recording;

namespace SnapLite.Tests;

/// <summary>Reads a GIF with the decoder of Windows, which knows nothing of how it was written.</summary>
internal sealed unsafe partial class GifReader : IDisposable
{
    [LibraryImport("gdiplus", StringMarshalling = StringMarshalling.Utf16)] private static partial int GdipLoadImageFromFile(string file, out nint image);
    [LibraryImport("gdiplus")] private static partial int GdipImageGetFrameCount(nint image, in Guid dimension, out uint count);
    [LibraryImport("gdiplus")] private static partial int GdipImageSelectActiveFrame(nint image, in Guid dimension, uint index);
    [LibraryImport("gdiplus")] private static partial int GdipGetPropertyItemSize(nint image, uint id, out uint size);
    [LibraryImport("gdiplus")] private static partial int GdipGetPropertyItem(nint image, uint id, uint size, byte* item);
    [LibraryImport("gdiplus")] private static partial int GdipGetImageWidth(nint image, out uint width);
    [LibraryImport("gdiplus")] private static partial int GdipGetImageHeight(nint image, out uint height);
    [LibraryImport("gdiplus")] private static partial int GdipCreateFromHDC(nint dc, out nint graphics);
    [LibraryImport("gdiplus")] private static partial int GdipDrawImageRectI(nint graphics, nint image, int x, int y, int w, int h);

    private static readonly Guid s_time = new("6aedbd6d-3fb5-418a-83a6-7f45229dc872");
    private readonly nint _image;

    public int Width { get; }
    public int Height { get; }
    /// <summary>How long each picture stays, in hundredths of a second.</summary>
    public int[] Delays { get; }
    public List<uint[]> Frames { get; } = [];

    public GifReader(string path)
    {
        GdiPlus.EnsureStarted();
        Assert.Equal(0, GdipLoadImageFromFile(path, out _image));
        GdipGetImageWidth(_image, out uint w);
        GdipGetImageHeight(_image, out uint h);
        (Width, Height) = ((int)w, (int)h);
        GdipImageGetFrameCount(_image, s_time, out uint count);
        const uint frameDelay = 0x5100;
        Delays = [];
        if (GdipGetPropertyItemSize(_image, frameDelay, out uint size) == 0)
        {
            byte* item = stackalloc byte[(int)size]; // PropertyItem: id, length, type, value
            Assert.Equal(0, GdipGetPropertyItem(_image, frameDelay, size, item));
            Delays = new Span<int>(*(void**)(item + 16), (int)count).ToArray();
        }
        using var b = new Bitmap32(Width, Height);
        for (uint i = 0; i < count; i++)
        {
            Assert.Equal(0, GdipImageSelectActiveFrame(_image, s_time, i));
            GdipCreateFromHDC(b.Hdc, out nint graphics);
            Assert.Equal(0, GdipDrawImageRectI(graphics, _image, 0, 0, Width, Height));
            GdiPlus.GdipDeleteGraphics(graphics);
            var pixels = new Span<uint>(b.Bits, Width * Height).ToArray();
            for (int p = 0; p < pixels.Length; p++) pixels[p] &= 0xFFFFFF;
            Frames.Add(pixels);
        }
    }

    public void Dispose() => GdiPlus.GdipDisposeImage(_image);
}

public sealed unsafe class GifTests : IDisposable
{
    private const long Hundredth = RecordingClock.Second / 100;
    private readonly string _path = Path.Combine(Path.GetTempPath(), $"snaplite-{Environment.ProcessId}.gif");
    public void Dispose() => File.Delete(_path);

    private static Mp4Writer.FillPixels Picture(uint[] pixels, int width) => (rows, pitch) =>
    {
        for (int i = 0; i < pixels.Length; i++) ((uint*)(rows + (long)(i / width) * pitch))[i % width] = 0xFF000000 | pixels[i];
    };

    [Fact]
    public void Pictures_with_few_colours_come_back_exactly_and_stay_as_long_as_they_were_shown()
    {
        const int width = 200, height = 120;
        var frames = new List<uint[]>();
        for (int f = 0; f < 4; f++)
        {
            var p = new uint[width * height];
            // Up to 250 colours, and a box that moves in one corner only.
            for (int i = 0; i < p.Length; i++)
            {
                int x = i % width, y = i / width;
                p[i] = x >= 20 + f * 5 && x < 40 + f * 5 && y is >= 30 and < 50 ? 0xFF2020u + (uint)f : (uint)(x / 2 % 50 * 5) << 16 | (uint)(y / 24 * 50) << 8 | 0x33;
            }
            frames.Add(p);
        }
        using (var writer = new GifWriter(_path, width, height))
        {
            // The same picture again and again must not take space, only time.
            foreach (var (at, f) in new[] { (0, 0), (7, 0), (13, 1), (20, 2), (27, 2), (33, 2), (100, 3) }) writer.Write(Picture(frames[f], width), at * Hundredth);
            writer.Finish(150 * Hundredth);
            writer.Finish(990 * Hundredth); // changes nothing
        }
        using var gif = new GifReader(_path);
        Assert.Equal((width, height), (gif.Width, gif.Height));
        Assert.Equal([13, 7, 80, 50], gif.Delays);
        for (int f = 0; f < 4; f++) Assert.Equal(frames[f], gif.Frames[f]);
    }

    [Fact]
    public void Many_colours_are_replaced_by_close_ones_and_a_long_run_of_codes_is_read_back()
    {
        const int width = 640, height = 360;
        var random = new Random(5);
        var first = new uint[width * height];
        for (int i = 0; i < first.Length; i++)
        {
            int x = i % width, y = i / width;
            // A photo-like half: a smooth field with noise, which fills the table of codes over and over.
            first[i] = x < 320 ? (uint)(x * 255 / 320) << 16 | (uint)(y * 255 / height) << 8 | (uint)(120 + random.Next(16)) : x < 480 ? 0xFFFFFFu : 0x1B1E24u;
        }
        var second = (uint[])first.Clone();
        for (int i = 0; i < second.Length; i++) if (i % width is > 100 and < 500 && i / width is > 90 and < 200) second[i] = (uint)random.Next(1 << 24) & 0x3F3FFF;
        using (var writer = new GifWriter(_path, width, height))
        {
            writer.Write(Picture(first, width), 0);
            writer.Write(Picture(second, width), 10 * Hundredth);
            writer.Finish(20 * Hundredth);
        }
        using var gif = new GifReader(_path);
        Assert.Equal(2, gif.Frames.Count);
        foreach (var (expected, actual, limit) in new[] { (first, gif.Frames[0], 9.0), (second, gif.Frames[1], 14.0) })
        {
            double sum = 0;
            for (int i = 0; i < expected.Length; i++)
                for (int shift = 0; shift < 24; shift += 8) sum += Math.Pow((int)(expected[i] >> shift & 255) - (int)(actual[i] >> shift & 255), 2);
            double error = Math.Sqrt(sum / expected.Length / 3);
            Assert.True(error < limit, $"off by {error:0.0} on average");
        }
        // Large plain areas keep their colour although a photo beside them needs most of the palette.
        Assert.Equal((0xFFFFFFu, 0x1B1E24u), (gif.Frames[0][10 * width + 400], gif.Frames[0][10 * width + 600]));
        // What did not change is still there.
        Assert.Equal(gif.Frames[0][10 * width + 10], gif.Frames[1][10 * width + 10]);
    }

    [Fact]
    public void A_picture_that_stays_for_longer_than_the_format_allows_is_continued()
    {
        using (var writer = new GifWriter(_path, 16, 16))
        {
            writer.Write(Picture(new uint[256], 16), 0);
            writer.Finish(150_000 * Hundredth); // 25 minutes
        }
        using var gif = new GifReader(_path);
        Assert.Equal([65_000, 65_000, 20_000], gif.Delays);
        Assert.All(gif.Frames, f => Assert.All(f, p => Assert.Equal(0u, p)));
    }

    [Fact]
    public void A_file_whose_end_is_missing_still_plays()
    {
        var pixels = new uint[64 * 64];
        var writer = new GifWriter(_path, 64, 64);
        for (int f = 0; f < 5; f++)
        {
            Array.Fill(pixels, 0x101010u * (uint)f, 0, 64 * 10 * (f + 1));
            writer.Write(Picture(pixels, 64), f * 7 * Hundredth);
        }
        writer.Dispose(); // as when the process ends without finishing
        using var gif = new GifReader(_path);
        Assert.Equal(4, gif.Frames.Count); // all but the last, whose time was not known yet
    }

    [Fact]
    public void Large_areas_are_reduced_to_full_hd_and_small_ones_stay_as_they_are()
    {
        var bounds = new RectI(0, 0, 3840, 2160);
        Assert.Equal((1920, 1080), Size(bounds));
        Assert.Equal((640, 360), Size(new RectI(0, 0, 640, 360)));
        Assert.Equal((1080, 1080), Size(new RectI(0, 0, 2000, 2000)));
        var strip = VideoPlan.For(new RectI(0, 0, 20, 1300), bounds).ForGif();
        Assert.Equal((32, 1080, true), (strip.Width, strip.Height, strip.IsReduced));
        (int, int) Size(RectI area) => VideoPlan.For(area, bounds).ForGif() is var plan ? (plan.Width, plan.Height) : default;
    }
}
