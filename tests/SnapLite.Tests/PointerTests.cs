using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Recording;

namespace SnapLite.Tests;

public class PointerPathTests
{
    private const long Ms = 10_000;

    [Fact]
    public void Irregular_places_become_even_steps_at_60_frames_a_second()
    {
        // To the right at 2 pixels a millisecond, heard of as over Remote Desktop on a busy computer.
        int[] gaps = [16, 31, 17, 45, 32, 30, 48, 15, 33];
        var path = new PointerPath();
        var newest = new List<(long Ms, int X)>();
        for ((long t, int i) = (1000, 0); t < 3000; t += gaps[i++ % gaps.Length])
        {
            path.Add(t * Ms, new PointI((int)t * 2, 500), cursor: 7);
            newest.Add((t, (int)t * 2));
        }
        var steps = new List<float>();
        var jerky = new List<int>();
        float x = 0;
        int seen = 0;
        for (int frame = 0; frame < 100; frame++)
        {
            long now = 1150 * Ms + frame * RecordingClock.Second / 60;
            var p = path.For(now)!.Value;
            Assert.Equal((500, 7), (p.Y, p.Cursor));
            int last = newest.FindLast(n => n.Ms * Ms <= now).X;
            if (frame > 0) (steps, jerky) = ([.. steps, p.X - x], [.. jerky, last - seen]);
            (x, seen) = (p.X, last);
        }
        Assert.Contains(0, jerky); // the newest place alone stands still in some frames
        Assert.All(steps, s => Assert.InRange(s, 33.3f * 0.85f, 33.3f * 1.15f));
    }

    /// <summary>
    /// A place is heard of some milliseconds after the hand was there, never the same number of them. In a recording
    /// over Remote Desktop, the steps of the pointer were 32 % off those around them.
    /// </summary>
    [Fact]
    public void Places_that_come_early_or_late_do_not_make_it_jerk()
    {
        int[] gaps = [16, 31, 17, 45, 32, 30, 48, 15, 33], late = [0, 9, 3, 14, 1, 11, 6, 0, 13, 4, 8];
        var path = new PointerPath();
        for ((int t, int i) = (1000, 0); t < 3000; t += gaps[i++ % gaps.Length])
            path.Add((t + late[i % late.Length]) * Ms, new PointI(t * 2, 500), cursor: 7);
        var steps = new List<float>();
        for (int frame = 0; frame < 100; frame++)
        {
            long now = 1150 * Ms + frame * RecordingClock.Second / 60;
            steps.Add(path.For(now + RecordingClock.Second / 60)!.Value.X - path.For(now)!.Value.X);
        }
        Assert.All(steps, s => Assert.InRange(s, 33.3f * 0.75f, 33.3f * 1.3f)); // 15 to 53 without the mean
        Assert.InRange(steps.Average(s => MathF.Abs(s - 33.3f)) / 33.3f, 0, 0.08f); // 0.2 without it
    }

    [Fact]
    public void After_a_rest_it_leaves_shortly_before_it_arrives_and_then_stays()
    {
        var path = new PointerPath();
        Assert.Null(path.For(0));
        path.Add(0, new PointI(10, 10), 7);
        path.Add(1000 * Ms, new PointI(110, 10), 7);
        float At(int ms) => path.For(ms * Ms + PointerPath.Delay)!.Value.X;
        int delay = (int)(PointerPath.Delay / Ms);
        Assert.Equal(10, At(500));
        Assert.Equal(10, At(1000 - delay - 1));
        Assert.Equal(60, At(983), 2f); // half of the 33 ms that the next place may take to be heard of
        Assert.Equal(110, At(1050));
        Assert.Equal(110, At(9000));
        // It starts and stops gently instead of all at once.
        float first = At(1000 - delay + 20) - At(1000 - delay), middle = At(993) - At(973);
        Assert.InRange(first, 1, middle / 2);
    }

    [Fact]
    public void It_is_gone_while_hidden_and_changes_its_look_where_it_did()
    {
        var path = new PointerPath();
        path.Add(100 * Ms, new PointI(10, 10), 7);
        path.Add(200 * Ms, new PointI(10, 10), 0);
        path.Add(300 * Ms, new PointI(50, 50), 8);
        nint? Look(int ms) => path.For(ms * Ms + PointerPath.Delay)?.Cursor;
        Assert.Equal(7, Look(150));
        Assert.Null(Look(250));
        Assert.Equal(8, Look(300));
    }

    [Fact]
    public void Places_older_than_it_remembers_do_no_harm()
    {
        var path = new PointerPath();
        for (int i = 0; i < 5000; i++) path.Add(i * 4 * Ms, new PointI(i, 0), 7);
        Assert.Equal(4999, path.For(5020 * 4 * Ms + PointerPath.Delay)!.Value.X);
        Assert.Equal(5000 - 1024, path.For(0)!.Value.X, 1f);
    }
}

public sealed unsafe class FramePainterTests : IDisposable
{
    private const int Arrow = 32512, TextCursor = 32513, Busy = 32514;
    private static readonly RectI s_area = new(1000, 500, 1640, 860);

    private readonly nint _device, _context;
    public FramePainterTests() => (_device, _context) = Direct3D.CreateDevice(Win32.MonitorFromRect(new RectI(0, 0, 1, 1), 2)); // as the recorder does
    public void Dispose()
    {
        Com.Release(_context);
        Com.Release(_device);
    }

    private static uint Under(int x, int y) => 0xFF000000 | ((uint)(x * 3 + y * 5) & 255) * 0x010101 ^ ((x / 8 + y / 8) % 2 == 0 ? 0u : 0x00FF8000u);

    /// <summary>A frame of the video with the pointer in it.</summary>
    private uint[] Paint(VideoPlan plan, PointI at, nint cursor, long moment = 0, ClickRings? rings = null)
    {
        nint picture = 0, frame = 0;
        try
        {
            var pixels = new uint[plan.Width * plan.Height];
            for (int i = 0; i < pixels.Length; i++) pixels[i] = Under(i % plan.Width, i / plan.Width);
            fixed (uint* p = pixels) picture = Direct3D.CreateTexture(_device, TextureDesc.Bgra(plan.Width, plan.Height), p, plan.Width * 4);
            frame = Direct3D.CreateTexture(_device, TextureDesc.Bgra(plan.Width, plan.Height));
            var path = new PointerPath();
            path.Add(0, at, cursor);
            using var painter = new FramePainter(_device, plan, picture, path, rings);
            painter.Paint(_context, frame, 0, moment + PointerPath.Delay);
            return PictureScalerTests.Read(_device, _context, frame, plan.Width, plan.Height);
        }
        finally
        {
            Com.Release(frame);
            Com.Release(picture);
        }
    }

    /// <summary>
    /// The way the recorder does it, with the encoder reading its frames meanwhile. When frames were copies of the
    /// picture, those of the first 200 ms showed what had been drawn into it after the copy.
    /// </summary>
    [Theory]
    [InlineData(0)]
    [InlineData(10)]
    public void Every_frame_of_the_video_has_its_own_picture_and_pointer(int pause)
    {
        const int width = 1920, height = 1080, frames = 40;
        string path = Path.Combine(Path.GetTempPath(), $"snaplite-pointer-{Environment.ProcessId}.mp4");
        nint picture = 0, cursor = Win32.LoadCursorW(0, Arrow);
        var plan = new VideoPlan(s_area, width, height);
        Com.Check(Mf.MFStartup(Mf.Version, Mf.StartupNoSocket), "MFStartup");
        try
        {
            picture = Direct3D.CreateTexture(_device, TextureDesc.Bgra(width, height));
            var way = new PointerPath();
            // Places twice as many as frames, 3 pixels of the screen apart.
            for (int i = 0; i < frames * 2; i++) way.Add(i * RecordingClock.Second / 120, new PointI(s_area.L + 20 + i * 3, s_area.T + 100), cursor);
            using (var writer = new Mp4Writer(path, width, height, 60, audio: false, _device, allowHardware: true))
            using (var scaler = new PictureScaler(_device, plan, picture))
            using (var painter = new FramePainter(_device, plan, picture, way))
            {
                var area = new uint[640 * 360];
                for (int slot = 0; slot < frames; slot++)
                {
                    nint frame;
                    while ((frame = writer.NewFrame()) == 0) Thread.Sleep(1);
                    // Blue, with a green bar that moves on in every other frame.
                    if (slot % 2 == 0)
                    {
                        for (int i = 0; i < area.Length; i++) area[i] = i / 640 is >= 200 and < 240 && i % 640 / 10 == slot ? 0xFF30E030 : 0xFF3070B0;
                        fixed (uint* p = area)
                            ((delegate* unmanaged<nint, nint, uint, int*, void*, uint, uint, void>)Com.Slot(_context, 48))(_context, scaler.Picture, 0, null, p, 640 * 4, 0);
                        scaler.Run(_context);
                    }
                    nint texture = writer.TextureOf(frame, out uint subresource);
                    painter.Paint(_context, texture, subresource, slot * RecordingClock.Second / 60 + PointerPath.Delay);
                    Com.Release(texture);
                    writer.WriteFrame(frame, slot);
                    Thread.Sleep(pause);
                }
                Assert.Equal(0, writer.Finish());
            }
            var wrong = new List<string>();
            int count = Mp4WriterTests.Decode(path, (n, data) =>
            {
                int First(int y, Func<nint, bool> found)
                {
                    for (int x = 0; x < width; x++) if (found(data + (y * width + x) * 4)) return x;
                    return -1;
                }
                int pointer = First(320, p => ((byte*)p)[2] > 150), bar = First(660, p => ((byte*)p)[1] > 170);
                if (Math.Abs(pointer - (20 + n * 6) * 3) > 24 || Math.Abs(bar - n / 2 * 2 * 30) > 8) wrong.Add($"{n}: pointer {pointer}, bar {bar}");
                return true;
            });
            Assert.Equal(frames, count);
            Assert.True(wrong.Count == 0, string.Join("; ", wrong));
        }
        finally
        {
            Com.Release(picture);
            Mf.MFShutdown();
            File.Delete(path);
        }
    }

    private static PointI Hotspot(nint cursor)
    {
        Assert.NotEqual(0, Win32.GetIconInfo(cursor, out var icon));
        Win32.DeleteObject(icon.Mask);
        Win32.DeleteObject(icon.Color);
        return new PointI(icon.XHotspot, icon.YHotspot);
    }

    [Theory]
    [InlineData(Arrow, 1300, 700)]
    [InlineData(TextCursor, 1300, 700)] // inverts what is under it, with the classic pointers
    [InlineData(Arrow, 1000, 500)]
    [InlineData(TextCursor, 1000, 500)] // partly outside, at the top left
    [InlineData(Arrow, 1630, 850)] // and at the bottom right
    [InlineData(Arrow, 900, 700)] // not in the area at all
    public void The_pointer_looks_as_Windows_draws_it(int id, int x, int y)
    {
        var plan = new VideoPlan(s_area, s_area.Width, s_area.Height);
        nint cursor = Win32.LoadCursorW(0, id);
        using var expected = new Bitmap32(plan.Width, plan.Height);
        for (int i = 0; i < plan.Width * plan.Height; i++) expected.Bits[i] = Under(i % plan.Width, i / plan.Width);
        var original = new ReadOnlySpan<uint>(expected.Bits, plan.Width * plan.Height).ToArray();
        var hotspot = Hotspot(cursor);
        Win32.DrawIconEx(expected.Hdc, x - s_area.L - hotspot.X, y - s_area.T - hotspot.Y, cursor, 0, 0, 0, 0, 3);
        Win32.GdiFlush();

        var shown = Paint(plan, new PointI(x, y), cursor);
        int drawn = 0;
        for (int i = 0; i < shown.Length; i++)
        {
            for (int shift = 0; shift < 24; shift += 8)
                Assert.InRange((int)(shown[i] >> shift & 255) - (int)(expected.Bits[i] >> shift & 255), -2, 2);
            if ((shown[i] & 0xFFFFFF) != (original[i] & 0xFFFFFF)) drawn++;
        }
        Assert.Equal(x >= s_area.L, drawn > 0);
    }

    [Fact]
    public void It_is_enlarged_with_the_picture()
    {
        nint cursor = Win32.LoadCursorW(0, Arrow);
        var small = Paint(new VideoPlan(s_area, 640, 360), new PointI(1300, 700), cursor);
        var large = Paint(new VideoPlan(s_area, 1920, 1080), new PointI(1300, 700), cursor);
        static int Changed(uint[] picture, int width) => Enumerable.Range(0, picture.Length).Count(i => (picture[i] & 0xFFFFFF) != (Under(i % width, i / width) & 0xFFFFFF));
        Assert.InRange(Changed(large, 1920) / (float)Changed(small, 640), 8, 10);
        // Its tip is at the same place of the picture.
        Assert.NotEqual(Under(302 * 3, 203 * 3), large[203 * 3 * 1920 + 302 * 3]);
    }

    [Theory]
    [InlineData(640, 1)]
    [InlineData(1920, 3)]
    public void A_click_is_marked_around_the_pointer_and_lets_the_picture_through(int width, int times)
    {
        var plan = new VideoPlan(s_area, width, width * 9 / 16);
        nint cursor = Win32.LoadCursorW(0, Arrow);
        var at = new PointI(1300, 700);
        var plain = Paint(plan, at, cursor);
        var rings = new ClickRings();
        rings.Add(0, at);
        rings.Add(0, new PointI(1001, 501)); // partly outside
        var marked = Paint(plan, at, cursor, rings: rings);
        int X(int i) => i % width / times + s_area.L;
        int Y(int i) => i / width / times + s_area.T;
        var changed = Enumerable.Range(0, plain.Length).Where(i => plain[i] != marked[i]).ToArray();
        Assert.InRange(changed.Length / (times * times), 300, 1000);
        Assert.All(changed, i => Assert.True(Math.Abs(X(i) - 1300) <= 16 && Math.Abs(Y(i) - 700) <= 16 || X(i) <= 1016 && Y(i) <= 516, $"{X(i)},{Y(i)}"));
        // In the middle of both sides alike.
        var around = changed.Where(i => X(i) > 1200).ToArray();
        Assert.Equal(1300.5, around.Average(i => i % width + 0.5) / times + s_area.L, 0.6);
        Assert.Equal(700.5, around.Average(i => i / width + 0.5) / times + s_area.T, 0.6);
        // Yellow over the picture: less blue, and what was darker is still darker.
        Assert.True(around.Average(i => (double)(marked[i] & 255)) < around.Average(i => (double)(plain[i] & 255)));
        Assert.Equal(plain, Paint(plan, at, cursor, ClickRings.Duration, rings));
        if (times == 3) Shots.Write(marked, width, "click-ring");
    }

    /// <summary>The GPU draws the same as the processor does into a picture, anew every second, and nothing around it changes.</summary>
    [Theory]
    [InlineData((int)StampPlace.TopRight, 640, 360)]
    [InlineData((int)StampPlace.Bottom, 1280, 720)]
    public void The_time_runs_along_in_the_video(int at, int width, int height)
    {
        nint picture = 0, frame = 0;
        var plan = new VideoPlan(s_area, width, height);
        using var expected = new Bitmap32(width, height);
        void Reset() { for (int i = 0; i < width * height; i++) expected.Bits[i] = Under(i % width, i / width); }
        try
        {
            Reset();
            picture = Direct3D.CreateTexture(_device, TextureDesc.Bgra(width, height), expected.Bits, width * 4);
            frame = Direct3D.CreateTexture(_device, TextureDesc.Bgra(width, height));
            using var painter = new FramePainter(_device, plan, picture, null, null, 1, (StampPlace)at);
            long now = RecordingClock.Now;
            var texts = new HashSet<string>();
            for (int second = 0; second < 3; second++)
            {
                painter.Paint(_context, frame, 0, now + second * RecordingClock.Second);
                var pixels = PictureScalerTests.Read(_device, _context, frame, width, height);
                // The clock of the test may be a second further than that of the painter.
                bool same = false;
                for (int late = -1; late <= 1 && !same; late++)
                {
                    var stamp = new Stamp((StampPlace)at) { Time = DateTime.Now.AddTicks(now - RecordingClock.Now + (second + late) * RecordingClock.Second) };
                    Assert.True(stamp.Fit(expected.Bounds, width / 640f));
                    Reset();
                    stamp.Draw(expected.AsSurface());
                    same = true;
                    for (int i = 0; i < pixels.Length && same; i++)
                        for (int shift = 0; shift < 24; shift += 8) same &= Math.Abs((int)(pixels[i] >> shift & 255) - (int)(expected.Bits[i] >> shift & 255)) <= 1;
                    if (same) texts.Add(Stamp.TextOf(stamp.Time));
                }
                Assert.True(same, $"second {second} looks different");
            }
            Assert.Equal(3, texts.Count);
            Shots.Write(expected, $"stamp-video-{(StampPlace)at}");
        }
        finally
        {
            Com.Release(frame);
            Com.Release(picture);
        }
    }

    [Fact]
    public void An_animated_pointer_moves_and_a_plain_one_does_not()
    {
        var plan = new VideoPlan(s_area, s_area.Width, s_area.Height);
        uint[] At(int id, int step) => Paint(plan, new PointI(1300, 700), Win32.LoadCursorW(0, id), step * RecordingClock.Second / 20);
        Assert.NotEqual(At(Busy, 0), At(Busy, 5));
        Assert.Equal(At(Busy, 0), At(Busy, 18));
        Assert.Equal(At(Arrow, 0), At(Arrow, 5));
    }

    [Fact]
    public void A_pointer_that_no_longer_exists_is_left_out()
    {
        var plan = new VideoPlan(s_area, s_area.Width, s_area.Height);
        var frame = Paint(plan, new PointI(1300, 700), cursor: 0x7FFF0001);
        Assert.All(Enumerable.Range(0, frame.Length), i => Assert.Equal(Under(i % plan.Width, i / plan.Width), frame[i]));
    }
}
