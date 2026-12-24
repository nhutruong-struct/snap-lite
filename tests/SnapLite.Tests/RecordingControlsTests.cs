using SnapLite.Imaging;
using SnapLite.Recording;

namespace SnapLite.Tests;

public class RecordingClockTests
{
    private const long Second = RecordingClock.Second;

    [Fact]
    public void Time_stands_still_during_pauses_and_goes_on_where_it_stopped()
    {
        var clock = new RecordingClock(start: 100 * Second);
        Assert.Equal(-Second, clock.TimeAt(99 * Second));
        Assert.Equal(5 * Second, clock.TimeAt(105 * Second));
        clock.Pause(110 * Second);
        Assert.True(clock.IsPaused);
        Assert.Equal(10 * Second, clock.TimeAt(130 * Second));
        clock.Resume(140 * Second);
        Assert.False(clock.IsPaused);
        Assert.Equal(12 * Second, clock.TimeAt(142 * Second));
        clock.Pause(150 * Second);
        clock.Resume(151 * Second);
        Assert.Equal(21 * Second, clock.TimeAt(152 * Second));
        // Sound that arrives late is still placed by the pauses there were when it was recorded.
        Assert.Equal(9 * Second, clock.TimeAt(109 * Second));
        Assert.Equal(11 * Second, clock.TimeAt(141 * Second));
        Assert.Equal([false, true, true, false, true, false], new[] { 109, 110, 139, 140, 150, 151 }.Select(t => clock.WasPausedAt(t * Second)));
    }

    [Fact]
    public void Pausing_twice_or_going_on_without_a_pause_changes_nothing()
    {
        var clock = new RecordingClock(start: 0);
        clock.Resume(Second);
        clock.Pause(2 * Second);
        clock.Pause(3 * Second);
        clock.Resume(5 * Second);
        Assert.Equal(3 * Second, clock.TimeAt(6 * Second));
    }

    [Fact]
    public void No_frame_is_skipped_or_repeated_across_a_pause()
    {
        var clock = new RecordingClock(start: 0);
        var slots = new FrameClock(30);
        var filled = new List<long>();
        // Asked every millisecond: 1 s of video, a pause of 7 s, 1 s of video.
        for (long ms = 0; ms < 9000; ms++)
        {
            if (ms == 1000) clock.Pause(ms * 10_000);
            if (ms == 8000) clock.Resume(ms * 10_000);
            long time = clock.TimeAt(ms * 10_000);
            if (slots.Wait(time) == 0) filled.Add(slots.Take(time).Slot);
        }
        Assert.Equal(Enumerable.Range(0, 60).Select(i => (long)i), filled);
        Assert.Equal(0, slots.Skipped);
    }

    [Fact]
    public void Sound_goes_on_right_where_it_was_cut()
    {
        var clock = new RecordingClock(start: 0);
        var mixer = new AudioMixer(1);
        clock.Pause(Second);
        clock.Resume(11 * Second);
        // Packets of 10 ms with a constant level, louder after the pause.
        for (long at = 0; at < 12 * Second; at += Second / 100)
            if (!clock.WasPausedAt(at)) mixer.Add(0, AudioMixer.FrameAt(clock.TimeAt(at)), Enumerable.Repeat(at < 5 * Second ? 0.25f : 0.5f, 960).ToArray());
        var output = new short[2 * AudioMixer.Rate * AudioMixer.Channels];
        Assert.Equal(2 * AudioMixer.Rate, mixer.Take(AudioMixer.FrameAt(clock.TimeAt(12 * Second)), output));
        Assert.Equal(8192, output[(AudioMixer.Rate - 1) * 2]);
        Assert.Equal(16384, output[AudioMixer.Rate * 2]);
        Assert.DoesNotContain((short)0, output);
        Assert.Equal(0, mixer.Dropped);
    }
}

public class MouseClickTests
{
    [Fact]
    public void The_click_is_short_audible_and_fades_to_nothing()
    {
        float[] sound = MouseClicks.Sound();
        Assert.InRange(sound.Length / AudioMixer.Channels, AudioMixer.Rate / 100, AudioMixer.Rate / 20); // 10 to 50 ms
        float peak = sound.Max(Math.Abs);
        Assert.InRange(peak, 0.2f, 0.6f); // leaves room for the other sound in the mix
        Assert.Equal(0, sound[0], 3);
        Assert.All(sound[^200..], s => Assert.True(Math.Abs(s) < 0.005f)); // no second click where it ends
    }
}

public class ClickRingTests
{
    private const long Ms = 10_000;

    [Fact]
    public void A_ring_starts_with_the_click_grows_and_is_gone_soon()
    {
        var rings = new ClickRings();
        Span<(PointI At, int Step)> found = new (PointI, int)[8];
        Assert.Equal(0, rings.For(1000 * Ms, found));
        rings.Add(1000 * Ms, new PointI(10, 20));
        rings.Add(1200 * Ms, new PointI(30, 40));
        Assert.Equal(0, rings.For(1000 * Ms + PointerPath.Delay - 1, found)); // as late as the pointer
        Assert.Equal(1, rings.For(1000 * Ms + PointerPath.Delay, found));
        Assert.Equal((new PointI(10, 20), 0), found[0]);
        Assert.Equal(2, rings.For(1200 * Ms + PointerPath.Delay, found));
        Assert.Equal(new PointI(30, 40), found[1].At);
        Assert.InRange(found[0].Step, 8, 14);
        Assert.Equal(0, rings.For(1200 * Ms + PointerPath.Delay + ClickRings.Duration, found));
        // More clicks than it remembers.
        for (int i = 0; i < 50; i++) rings.Add((3000 + i) * Ms, new PointI(i, 0));
        Assert.Equal(8, rings.For(3050 * Ms + PointerPath.Delay, found));
    }

    [Theory]
    [InlineData(1f)]
    [InlineData(3f)]
    public void Every_step_is_inside_its_picture_and_the_last_is_almost_gone(float scale)
    {
        int size = ClickRings.SizeOf(scale);
        var pixels = new uint[size * size];
        uint most = 256;
        for (int step = 0; step < ClickRings.Steps; step++)
        {
            ClickRings.Draw(pixels, size, step, scale);
            Assert.All(Enumerable.Range(0, size), i => Assert.Equal(0u, pixels[i] | pixels[i * size] | pixels[i * size + size - 1] | pixels[(size - 1) * size + i]));
            Assert.All(pixels, p => Assert.True((p >> 16 & 255) <= p >> 24 && (p >> 8 & 255) <= p >> 24 && (p & 255) <= p >> 24)); // premultiplied
            uint strongest = pixels.Max(p => p >> 24);
            Assert.True(strongest <= most);
            most = strongest;
        }
        Assert.InRange(most, 1u, 40u);
    }
}

public class RecordingPauseTests
{
    private sealed class FakeRecorder : IRecorderProcess
    {
        public int Pauses;
        public RecordingSetup? Setup;
        public bool Launch() => true;
        public void Start(RecordingRequest request) => Setup = request.Setup;
        public void TogglePause() => Pauses++;
        public void Stop() { }
    }

    [Fact]
    public void Only_a_running_recording_can_be_paused_and_a_new_one_starts_unpaused()
    {
        var rec = new FakeRecorder();
        var flow = new RecordingFlow(rec);
        var setup = RecordingSetup.Default with { Fps = 60, ClickSound = true };
        Assert.False(flow.TogglePause());
        flow.Choose();
        flow.Launch();
        flow.Ready();
        flow.Chosen(new RecordingRequest(new RectI(0, 0, 100, 100), setup, "a.mp4"));
        Assert.Equal(setup, rec.Setup);
        Assert.False(flow.TogglePause()); // still counting down
        flow.Started();
        Assert.True(flow.TogglePause());
        Assert.False(flow.Paused); // the recorder has not said so yet
        flow.PauseChanged(true);
        Assert.True(flow.Paused);
        Assert.True(flow.RequestStop());
        Assert.False(flow.Paused);
        Assert.False(flow.TogglePause());
        flow.PauseChanged(true); // came too late
        Assert.False(flow.Paused);
        flow.Finished();
        Assert.Equal(1, rec.Pauses);
    }
}

public class RecorderControlsTests
{
    private static PointI Middle(RectI r) => new((r.L + r.R) / 2, (r.T + r.B) / 2);

    [Fact]
    public void Buttons_of_the_bar_work_only_when_they_mean_something()
    {
        var bar = new RecorderBarLayout(null, 1);
        RecorderButton At(RectI r, RecorderState state) => bar.ButtonAt(Middle(r), state);
        Assert.Equal(RecorderButton.None, At(bar.Pause, RecorderState.Preparing));
        Assert.Equal(RecorderButton.Pause, At(bar.Pause, RecorderState.Recording));
        Assert.Equal(RecorderButton.Pause, At(bar.Pause, RecorderState.Paused));
        Assert.Equal(RecorderButton.None, At(bar.Pause, RecorderState.Saving));
        Assert.Equal(RecorderButton.Stop, At(bar.Stop, RecorderState.Preparing)); // cancels
        Assert.Equal(RecorderButton.None, At(bar.Stop, RecorderState.Saving));
        Assert.Equal(RecorderButton.None, At(bar.Time, RecorderState.Recording));
        Assert.Equal(RecorderButton.None, At(bar.Discard, RecorderState.Preparing)); // there is no video yet
        Assert.Equal(RecorderButton.Discard, At(bar.Discard, RecorderState.Recording));
        Assert.Equal(RecorderButton.Discard, At(bar.Discard, RecorderState.Paused));
        Assert.Equal(RecorderButton.None, At(bar.Discard, RecorderState.Saving));
        Assert.All([bar.Pause, bar.Stop, bar.Discard], r => Assert.Equal(RecorderButton.None, At(r, RecorderState.Asking))); // the question comes first
        // The bar can be moved whatever it is doing.
        Assert.All(Enum.GetValues<RecorderState>(), state => Assert.Equal(RecorderButton.Move, At(bar.Grip, state)));
        Assert.False(bar.Grip.Intersects(bar.Dot) || bar.Dot.Intersects(bar.Time));
        Assert.False(bar.Pause.Intersects(bar.Stop) || bar.Time.Intersects(bar.Pause) || bar.Stop.Intersects(bar.Discard));
        Assert.True(bar.Panel.Contains(bar.Discard));
    }

    [Theory]
    [InlineData(1f)]
    [InlineData(1.5f)]
    public void The_bar_is_painted_in_every_state(float scale)
    {
        foreach (var language in Enum.GetValues<Language>())
        {
            Strings.Language = language;
            try
            {
                var bar = new RecorderBarLayout(Strings.NoMicrophone, scale);
                var states = Enum.GetValues<RecorderState>();
                RecorderButton[] over = [RecorderButton.Move, RecorderButton.Pause, RecorderButton.Stop, RecorderButton.Discard];
                using var all = new Bitmap32(bar.Panel.Width, bar.Panel.Height * (states.Length + over.Length));
                var seen = new HashSet<string>();
                foreach (var (state, hover) in states.Select(st => (st, RecorderButton.None)).Concat(over.Select(b => (RecorderState.Recording, b))))
                {
                    using var one = new Bitmap32(bar.Panel.Width, bar.Panel.Height);
                    var s = one.AsSurface();
                    s.Fill(bar.Panel, Bar.Fill);
                    bar.Paint(s, state, TimeSpan.FromSeconds(65), hover);
                    seen.Add(Shots.Hash(one));
                    Shots.Copy(one, all, 0, (seen.Count - 1) * bar.Panel.Height);
                }
                Assert.Equal(states.Length + over.Length, seen.Count);
                Shots.Write(all, $"recorder-bar-{language}-{scale * 100:0}");
            }
            finally { Strings.Language = Language.Vietnamese; }
        }
    }
}

public class DiscardDialogTests
{
    [Theory]
    [InlineData(1f)]
    [InlineData(1.5f)]
    [InlineData(2f)]
    public void The_question_and_its_buttons_fit_in_every_language(float scale)
    {
        foreach (var language in Enum.GetValues<Language>())
        {
            Strings.Language = language;
            try
            {
                foreach (bool wasPaused in new[] { false, true })
                {
                    var d = new DiscardLayout("01:23:45", wasPaused, scale);
                    Assert.True(d.Panel.Contains(d.Badge) && d.Panel.Contains(d.Discard) && d.Panel.Contains(d.Keep));
                    Assert.False(d.Discard.Intersects(d.Keep) || d.Badge.Intersects(d.Discard));
                    Assert.Contains("01:23:45", d.DetailText);
                    Assert.True(d.Text.X + TextPainter.Measure(d.DetailText, d.TextSize).Width <= d.Panel.R - (int)(16 * scale));
                    Assert.True(d.Panel.Width <= 640 * scale, $"{language}: {d.Panel.Width} wide");
                    foreach (var (r, text) in new[] { (d.Discard, Strings.DiscardVideo), (d.Keep, d.KeepText) })
                        Assert.True(TextPainter.MeasureWidth(text, d.ButtonSize, typed: DiscardLayout.Bold) + (int)(40 * scale) <= r.Width);

                    using var picture = new Bitmap32(d.Panel.Width, d.Panel.Height);
                    var s = picture.AsSurface();
                    s.Fill(d.Panel, Bar.Fill);
                    d.Paint(s, wasPaused ? DiscardAnswer.Discard : DiscardAnswer.Keep, wasPaused ? DiscardAnswer.Discard : DiscardAnswer.None);
                    Shots.Write(picture, $"discard-{language}-{scale * 100:0}{(wasPaused ? "-paused" : "")}");
                }
            }
            finally { Strings.Language = Language.Vietnamese; }
        }
    }

    [Fact]
    public void Only_its_buttons_answer()
    {
        var d = new DiscardLayout("00:00:05", wasPaused: false, 1);
        static PointI Middle(RectI r) => new((r.L + r.R) / 2, (r.T + r.B) / 2);
        Assert.Equal(DiscardAnswer.Discard, d.ButtonAt(Middle(d.Discard)));
        Assert.Equal(DiscardAnswer.Keep, d.ButtonAt(Middle(d.Keep)));
        Assert.Equal(DiscardAnswer.None, d.ButtonAt(Middle(d.Badge)));
        Assert.Equal(DiscardAnswer.None, d.ButtonAt(new PointI(1, 1)));
    }
}

public class CountdownTests
{
    [Fact]
    public void Each_number_is_shown_for_a_whole_second()
    {
        const long second = RecordingClock.Second;
        Assert.Equal([3, 3, 2, 2, 1, 1], new[] { 3 * second, 2 * second + 1, 2 * second, second + 1, second, 1 }.Select(CountdownFace.NumberFor));
    }

    [Fact]
    public void The_countdown_is_in_the_middle_of_the_area_but_never_leaves_the_monitor()
    {
        var monitor = new RectI(0, 0, 1920, 1080);
        var middle = CountdownFace.Place(new RectI(400, 200, 1400, 800), monitor, 1);
        Assert.Equal((900, 500), ((middle.L + middle.R) / 2, (middle.T + middle.B) / 2));
        foreach (var area in new[] { new RectI(0, 0, 20, 20), new RectI(1900, 1060, 1920, 1080) })
            Assert.True(monitor.Contains(CountdownFace.Place(area, monitor, 1.5f)));
    }

    [Fact]
    public void The_ring_empties_as_the_time_runs_out()
    {
        int Lit(float part, int number)
        {
            int size = CountdownFace.SizeOf(1.5f), lit = 0;
            using var face = new Bitmap32(size, size);
            CountdownFace.Paint(face.AsSurface(), number, part, 1.5f);
            for (int y = 0; y < size; y++)
                for (int x = 0; x < size; x++) if (Shots.Pixel(face, x, y) == (Bar.Accent & 0xFFFFFF)) lit++;
            Shots.Write(face, $"countdown-{number}");
            return lit;
        }
        int full = Lit(1, 10), some = Lit(0.6f, 3), little = Lit(0.1f, 1);
        Assert.True(full > some && some > little && little > 0, $"{full}, {some}, {little}");
    }
}

/// <summary>Pictures of what the recorder draws, for tests and for looking at them by eye.</summary>
internal static unsafe class Shots
{
    public static uint Pixel(Bitmap32 b, int x, int y) => *b.AsSurface().At(x, y) & 0xFFFFFF;

    public static string Hash(Bitmap32 b) =>
        Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(new ReadOnlySpan<byte>(b.Bits, b.Width * b.Height * 4)));

    public static void Copy(Bitmap32 from, Bitmap32 to, int x, int y)
    {
        for (int row = 0; row < from.Height; row++)
            new ReadOnlySpan<uint>(from.Bits + row * from.Width, from.Width).CopyTo(new Span<uint>(to.Bits + (y + row) * to.Width + x, from.Width));
    }

    public static void Write(uint[] pixels, int width, string name)
    {
        using var b = new Bitmap32(width, pixels.Length / width);
        pixels.CopyTo(new Span<uint>(b.Bits, pixels.Length));
        Write(b, name);
    }

    /// <summary>Only when SNAPLITE_SHOTS names a folder.</summary>
    public static void Write(Bitmap32 b, string name)
    {
        if (Environment.GetEnvironmentVariable("SNAPLITE_SHOTS") is not { Length: > 0 } folder) return;
        using var pixels = new PixelCopy(b, b.Bounds);
        ImageExport.Save(pixels, Path.Combine(folder, name + ".png"), ImageFormat.Png, 90);
    }
}
