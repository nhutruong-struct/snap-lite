using SnapLite.App;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Overlay;
using SnapLite.Recording;

namespace SnapLite.Tests;

public class VideoPlanTests
{
    private static readonly RectI Monitor = new(0, 0, 5120, 2880);

    [Fact]
    public void An_area_across_two_monitors_is_put_together_from_both()
    {
        // A 1920×1080 monitor left of the primary 2560×1440 one, and an area across the edge between them.
        RectI left = new(-1920, 0, 0, 1080), primary = new(0, 0, 2560, 1440);
        var plan = VideoPlan.For(new RectI(-1000, 200, 1000, 1400), left.Union(primary));
        Assert.Equal((2000, 1200), (plan.Width, plan.Height));
        Assert.False(plan.IsEnlarged || plan.IsReduced);

        Assert.Equal((new RectI(920, 200, 1920, 1080), new PointI(0, 0)), ScreenSource.Part(plan.Source, left));
        Assert.Equal((new RectI(0, 200, 1000, 1400), new PointI(1000, 0)), ScreenSource.Part(plan.Source, primary));
        Assert.Null(ScreenSource.Part(plan.Source, new RectI(2560, 0, 4480, 1080)));
    }

    [Fact]
    public void All_monitors_together_are_reduced_when_too_large_and_the_user_is_told()
    {
        var plan = VideoPlan.For(new RectI(-1920, 0, 5120, 2880), new RectI(-1920, 0, 5120, 2880));
        Assert.Equal((4096, 1674, 0), (plan.Width, plan.Height, plan.Halvings));
        Assert.True(plan.IsReduced);
        Assert.Contains(Strings.Reduced, IssueText.Short(RecordingIssues.Reduced));
    }

    [Fact]
    public void Odd_sizes_lose_their_last_column_and_row()
    {
        var plan = VideoPlan.For(new RectI(101, 50, 101 + 641, 50 + 361), Monitor);
        Assert.Equal(RectI.FromSize(101, 50, 640, 360), plan.Source);
    }

    [Fact]
    public void Areas_too_large_for_H264_are_reduced_no_more_than_needed()
    {
        var plan = VideoPlan.For(new RectI(0, 0, 5120, 2626), Monitor);
        Assert.Equal((4096, 2100, 0), (plan.Width, plan.Height, plan.Halvings));
        Assert.Equal(new RectI(0, 0, 5120, 2626), plan.Source);
        var tall = VideoPlan.For(new RectI(0, 0, 1440, 2560), new RectI(0, 0, 1440, 2560));
        Assert.Equal((1296, 2304), (tall.Width, tall.Height));
        // Three 4K monitors side by side: blending 2×2 pixels is not enough, so the area is halved first.
        var row = new RectI(0, 0, 11520, 2160);
        Assert.Equal((4096, 768, 1), (VideoPlan.For(row, row).Width, VideoPlan.For(row, row).Height, VideoPlan.For(row, row).Halvings));
        var largest = VideoPlan.For(new RectI(0, 0, 4096, 2304), Monitor);
        Assert.Equal((4096, 2304, false), (largest.Width, largest.Height, largest.IsReduced));
    }

    [Theory]
    [InlineData(640, 360, 1920, 1080)]
    [InlineData(1280, 720, 2560, 1440)]
    [InlineData(800, 600, 1600, 1200)]
    [InlineData(1920, 1080, 1920, 1080)]
    [InlineData(2444, 1398, 2444, 1398)]
    [InlineData(300, 1100, 300, 1100)] // tall enough already
    [InlineData(1900, 100, 3800, 200)]
    [InlineData(100, 1000, 200, 2000)]
    public void Small_areas_are_enlarged_to_Full_HD_by_whole_numbers(int width, int height, int videoWidth, int videoHeight)
    {
        var plan = VideoPlan.For(new RectI(0, 0, width, height), Monitor);
        Assert.Equal((videoWidth, videoHeight), (plan.Width, plan.Height));
        Assert.Equal((width, height), (plan.NotEnlarged().Width, plan.NotEnlarged().Height));
    }

    [Fact]
    public void Tiny_areas_grow_inside_the_monitor()
    {
        var plan = VideoPlan.For(new RectI(5110, 10, 5115, 13), Monitor);
        Assert.Equal((32, 32), (plan.Source.Width, plan.Source.Height));
        Assert.True(Monitor.Contains(plan.Source));
        Assert.Equal(new RectI(0, 10, 50, 50), VideoPlan.For(new RectI(-100, 10, 50, 50), Monitor).Source);
    }

    [Fact]
    public void Bitrate_grows_with_size_and_frame_rate()
    {
        var hd = VideoPlan.For(new RectI(0, 0, 1920, 1080), Monitor);
        Assert.Equal(12_441_600u, VideoPlan.Bitrate(hd.Width, hd.Height, 30));
        Assert.Equal(24_883_200u, VideoPlan.Bitrate(hd.Width, hd.Height, 60));
        Assert.Equal(2_000_000u, VideoPlan.Bitrate(64, 64, 30));
        Assert.Equal(80_000_000u, VideoPlan.Bitrate(4096, 2304, 60));
    }
}

public class FrameClockTests
{
    [Fact]
    public void Slots_follow_the_clock_without_drifting()
    {
        var clock = new FrameClock(30);
        Assert.Equal(0, clock.Wait(0));
        Assert.Equal((0, 1), clock.Take(0));
        Assert.Equal(333_333 - 100_000, clock.Wait(100_000));
        Assert.Equal(0, clock.Wait(333_334));
        Assert.Equal((1, 1), clock.Take(333_334));
        // After an hour the slots still line up with real time: no rounding error adds up.
        Assert.Equal(10_000_000L * 3600, clock.TimeOf(30 * 3600));
        long total = 0;
        for (long slot = 0; slot < 30 * 3600; slot++) total += clock.DurationOf(slot);
        Assert.Equal(10_000_000L * 3600, total);
    }

    [Fact]
    public void A_short_hiccup_is_made_up_for_with_every_frame()
    {
        var clock = new FrameClock(60);
        clock.Take(0);
        long late = 5 * 10_000_000L / 60 + 10;
        for (int slot = 1; slot <= 5; slot++) Assert.Equal((slot, 1), clock.Take(late));
        Assert.True(clock.Wait(late) > 0);
        Assert.Equal(0, clock.Skipped);
    }

    /// <summary>What the encoder did in a recording of a whole 4K screen: 43 frames were missing, and the rest came too early.</summary>
    [Fact]
    public void A_pause_of_the_encoder_leaves_no_hole()
    {
        var clock = new FrameClock(60);
        clock.Take(0);
        long now = 48 * 10_000_000L / 60 + 10, end = clock.Next;
        int frames = 0;
        for (; clock.Wait(now) == 0; now += 5_0000, frames++) // it takes a frame every 5 ms again
        {
            var (slot, slots) = clock.Take(now);
            Assert.Equal(end, slot); // each starts where the one before it ends
            Assert.InRange(slots, 1, 2);
            end = slot + slots;
        }
        Assert.InRange(frames, 24, 45);
        Assert.Equal(end, frames + 1 + clock.Skipped);
        Assert.InRange(now, 0, 11_000_000); // caught up within 0.3 s
        // Seconds without a frame: one stays for all of them, and the next is on time.
        now += 5 * 10_000_000L;
        Assert.InRange(clock.Take(now).Slots, 290, 310);
        Assert.Equal(1, clock.Take(now).Slots);
        Assert.True(clock.Wait(now) > 0);
    }

    [Theory]
    [InlineData(45)]
    [InlineData(22)]
    [InlineData(9)]
    public void An_encoder_that_is_too_slow_gets_fewer_frames_and_stays_close(int speed)
    {
        var clock = new FrameClock(60);
        long worst = 0;
        for (long now = 0; now < 20 * 10_000_000L; now += 10_000_000 / speed) // a frame whenever it can take one
        {
            if (clock.Wait(now) > 0) continue;
            worst = Math.Max(worst, now - clock.TimeOf(clock.Next));
            clock.Take(now);
        }
        Assert.InRange(worst, 0, 25_000_000L);
        Assert.InRange(clock.Next, 20 * 60 - 150, 20 * 60 + 1);
    }
}

/// <summary>Encodes made-up frames and reads the file back with Media Foundation.</summary>
public sealed unsafe class Mp4WriterTests : IDisposable
{
    private readonly string _folder = Directory.CreateTempSubdirectory("snaplite-video").FullName;

    public Mp4WriterTests() => Com.Check(Mf.MFStartup(Mf.Version, Mf.StartupNoSocket), "MFStartup");

    public void Dispose()
    {
        Mf.MFShutdown();
        Directory.Delete(_folder, recursive: true);
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Sound_plays_at_the_time_it_was_written(bool hardware)
    {
        string path = Path.Combine(_folder, $"sync-{hardware}.mp4");
        using (var writer = new Mp4Writer(path, 320, 240, 30, audio: true, device: 0, allowHardware: hardware))
        {
            // Silence, then a tone from exactly 1 s, written as the sound thread does: 100 ms at a time.
            var chunk = new short[4800 * 2];
            for (int i = 0; i < 20; i++)
            {
                for (int f = 0; f < 4800; f++)
                    chunk[f * 2] = chunk[f * 2 + 1] = i < 10 ? (short)0 : (short)(Math.Sin((i * 4800 + f) * 2 * Math.PI * 440 / 48000) * 12000);
                writer.WriteAudio(chunk, i * 1_000_000L);
            }
            for (int slot = 0; slot < 60; slot++)
            {
                nint frame = writer.NewFrame();
                writer.Fill(frame, (rows, pitch) => Pattern(rows, pitch, 320, 240, 0));
                writer.WriteFrame(frame, slot);
            }
            Assert.Equal(0, writer.Finish());
        }
        long onset = SoundOnset(path);
        // Within 20 ms: AAC starts a little early, which the decoder takes away again.
        Assert.True(Math.Abs(onset - 10_000_000) <= 200_000, $"tone heard at {onset}"); // measured: 0.1 ms
    }

    /// <summary>When the decoded sound first gets loud, in 100 ns units.</summary>
    private static long SoundOnset(string path)
    {
        const uint firstAudio = 0xFFFFFFFD;
        nint reader = 0, type = Mf.CreateMediaType();
        try
        {
            reader = SourceReader.Open(path);
            Mf.SetGuid(type, Mf.MajorType, Mf.MediaTypeAudio);
            Mf.SetGuid(type, Mf.Subtype, Mf.FormatPcm);
            Com.Check(Com.Call(reader, 7, unchecked((nint)firstAudio), 0, type), "SetCurrentMediaType");
            while (true)
            {
                uint actual, flags;
                long time;
                nint sample;
                Com.Check(((delegate* unmanaged<nint, uint, uint, uint*, uint*, long*, nint*, int>)Com.Slot(reader, 9))(reader, firstAudio, 0, &actual, &flags, &time, &sample), "ReadSample");
                if ((flags & 2) != 0 || sample == 0) return -1;
                nint buffer = Com.Get(sample, 41, "ConvertToContiguousBuffer");
                byte* data;
                uint max, length;
                Com.Check(Com.Call(buffer, 3, (nint)(&data), (nint)(&max), (nint)(&length)), "Lock");
                long found = -1;
                for (int i = 0; i < length / 4 && found < 0; i++)
                    if (Math.Abs((int)((short*)data)[i * 2]) > 3000) found = time + i * 10_000_000L / 48000;
                Com.Call(buffer, 4);
                Com.Release(buffer);
                Com.Release(sample);
                if (found >= 0) return found;
            }
        }
        finally
        {
            Com.Release(type);
            Com.Release(reader);
        }
    }

    /// <summary>Decodes one frame and gives the green value, near enough the brightness, in the middle of two rows.</summary>
    private static (int, int) BrightnessAt(string path, int frame, int row1, int row2)
    {
        byte[] pixels = Decode(path, frame, 640 * 360 * 4);
        return (pixels[(row1 * 640 + 320) * 4 + 1], pixels[(row2 * 640 + 320) * 4 + 1]);
    }

    /// <summary>One frame as rows of BGRX.</summary>
    private static byte[] Decode(string path, int frame, int bytes)
    {
        byte[]? pixels = null;
        Decode(path, (n, data) =>
        {
            if (n == frame) pixels = new ReadOnlySpan<byte>((void*)data, bytes).ToArray();
            return n < frame;
        });
        Assert.NotNull(pixels);
        return pixels;
    }

    /// <summary>Gives every frame, as rows of BGRX, to a function until it returns false. Returns how many there were.</summary>
    internal static int Decode(string path, Func<int, nint, bool> next)
    {
        const uint firstVideo = 0xFFFFFFFC;
        nint attributes = Mf.CreateAttributes(1), reader = 0, type = Mf.CreateMediaType(), sample = 0;
        try
        {
            Mf.SetUInt32(attributes, new Guid("fb394f3d-ccf1-42ee-bbb3-f9b845d5681d"), 1); // MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING
            reader = SourceReader.Open(path, attributes);
            Mf.SetGuid(type, Mf.MajorType, Mf.MediaTypeVideo);
            Mf.SetGuid(type, Mf.Subtype, Mf.FormatRgb32);
            Com.Check(Com.Call(reader, 7, unchecked((nint)firstVideo), 0, type), "SetCurrentMediaType");
            for (int i = 0; ; i++)
            {
                Com.Release(ref sample);
                uint actual, flags;
                long time;
                nint s;
                Com.Check(((delegate* unmanaged<nint, uint, uint, uint*, uint*, long*, nint*, int>)Com.Slot(reader, 9))(reader, firstVideo, 0, &actual, &flags, &time, &s), "ReadSample");
                sample = s;
                if (sample == 0) return i;
                nint buffer = Com.Get(sample, 41, "ConvertToContiguousBuffer");
                byte* data;
                Com.Check(Com.Call(buffer, 3, (nint)(&data), 0, 0), "Lock");
                bool more = next(i, (nint)data);
                Com.Call(buffer, 4);
                Com.Release(buffer);
                if (!more) return i + 1;
            }
        }
        finally
        {
            Com.Release(sample);
            Com.Release(type);
            Com.Release(reader);
            Com.Release(attributes);
        }
    }

    private static void Pattern(byte* rows, int pitch, int width, int height, int frame)
    {
        for (int y = 0; y < height; y++)
        {
            uint* row = (uint*)(rows + (long)y * pitch);
            for (int x = 0; x < width; x++) row[x] = (uint)((x + frame * 4) & 255 | (y & 255) << 8 | (frame * 8 & 255) << 16);
        }
    }

    /// <summary>
    /// With a bit rate to keep, the first pictures after a change of the screen were blurry (36 dB with one hardware
    /// encoder, 28 dB with another) and stayed so for a second or more.
    /// </summary>
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Text_is_sharp_in_the_first_picture_after_the_screen_changed(bool hardware)
    {
        const int width = 1280, height = 720, change = 15;
        string path = Path.Combine(_folder, $"sharp-{hardware}.mp4");
        using Bitmap32 before = TextPage(width, height, 0xFFFFFFFF, 0xFF202020, "before"), after = TextPage(width, height, 0xFF1E1E1E, 0xFFE0E0E0, "after");
        using (var writer = new Mp4Writer(path, width, height, 30, audio: false, device: 0, allowHardware: hardware))
        {
            for (int slot = 0; slot < change * 2; slot++)
            {
                nint frame;
                while ((frame = writer.NewFrame()) == 0) Thread.Sleep(1);
                uint* page = (slot < change ? before : after).Bits;
                writer.Fill(frame, (rows, pitch) => { for (int y = 0; y < height; y++) Buffer.MemoryCopy(page + y * width, rows + (long)y * pitch, pitch, width * 4); });
                writer.WriteFrame(frame, slot);
            }
            Assert.Equal(0, writer.Finish());
        }
        double first = Sharpness(before, Decode(path, 0, width * height * 4)), changed = Sharpness(after, Decode(path, change, width * height * 4));
        Assert.True(first > 38 && changed > 38, $"first picture {first:F1} dB, first one after the change {changed:F1} dB");
    }

    private static Bitmap32 TextPage(int width, int height, uint paper, uint ink, string word)
    {
        var page = new Bitmap32(width, height);
        var s = page.AsSurface();
        s.Fill(page.Bounds, paper);
        for (int y = 8, i = 0; y < height - 30; y += 26, i++)
            TextPainter.Draw(s, string.Join(' ', Enumerable.Range(i, 14).Select(n => $"{word} {n * 37}")), 12 + i % 5, y, 15, ink, typed: true);
        Win32.GdiFlush();
        return page;
    }

    /// <summary>How close the brightness of a decoded picture is to the original: the signal-to-noise ratio in dB.</summary>
    private static double Sharpness(Bitmap32 original, byte[] decoded)
    {
        double sum = 0;
        int count = original.Width * original.Height;
        for (int i = 0; i < count; i++)
        {
            uint o = original.Bits[i];
            double d = 0.0722 * (decoded[i * 4] - (int)(o & 255)) + 0.7152 * (decoded[i * 4 + 1] - (int)(o >> 8 & 255)) + 0.2126 * (decoded[i * 4 + 2] - (int)(o >> 16 & 255));
            sum += d * d;
        }
        return 10 * Math.Log10(255 * 255 / Math.Max(sum / count, 1e-6));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Colours_come_back_as_they_were(bool hardware)
    {
        const int width = 1280, height = 720;
        uint[] colors = [0xD02020, 0x20A040, 0x2050D0, 0xE0B020, 0x808080, 0xF5F5F5, 0x101010, 0x9040C0];
        string path = Path.Combine(_folder, $"colours-{hardware}.mp4");
        using (var writer = new Mp4Writer(path, width, height, 30, audio: false, device: 0, allowHardware: hardware))
        {
            for (int slot = 0; slot < 5; slot++)
            {
                nint frame = writer.NewFrame();
                writer.Fill(frame, (rows, pitch) =>
                {
                    for (int y = 0; y < height; y++) for (int x = 0; x < width; x++) ((uint*)(rows + (long)y * pitch))[x] = colors[x / 160];
                });
                writer.WriteFrame(frame, slot);
            }
            Assert.Equal(0, writer.Finish());
        }
        byte[] decoded = Decode(path, 4, width * height * 4);
        for (int c = 0; c < colors.Length; c++)
            for (int channel = 0; channel < 3; channel++)
            {
                int was = (int)(colors[c] >> (channel * 8) & 255), now = decoded[(360 * width + c * 160 + 80) * 4 + channel];
                Assert.True(Math.Abs(was - now) <= 6, $"colour {colors[c]:X6}, channel {channel}: {was} became {now}");
            }
    }

    [Fact]
    public void Frames_on_the_GPU_become_an_H264_file()
    {
        string path = Path.Combine(_folder, "gpu.mp4");
        var (device, context) = Direct3D.CreateDevice();
        nint picture = 0;
        try
        {
            using (var writer = new Mp4Writer(path, 640, 360, 30, audio: false, device, allowHardware: true))
            {
                Assert.True(writer.OnGpu);
                picture = Direct3D.CreateTexture(device, TextureDesc.Bgra(640, 360));
                uint* pixels = stackalloc uint[640 * 360];
                for (int slot = 0; slot < 30; slot++)
                {
                    nint frame = writer.NewFrame();
                    Assert.NotEqual(0, frame);
                    nint texture = writer.TextureOf(frame, out uint subresource);
                    // Dark, with a white band that moves down 8 rows a frame, drawn where the capture puts its
                    // pictures and copied from there as the recording does.
                    for (int i = 0; i < 640 * 360; i++) pixels[i] = i / 640 / 8 == slot ? 0xFFF0F0F0 : 0xFF101010;
                    ((delegate* unmanaged<nint, nint, uint, int*, void*, uint, uint, void>)Com.Slot(context, 48))(context, picture, 0, null, pixels, 640 * 4, 0);
                    Direct3D.CopyRegion(context, texture, subresource, picture, 0, null);
                    Com.Release(texture);
                    writer.WriteFrame(frame, slot);
                }
                Assert.Equal(0, writer.Finish());
            }
            var info = Mp4Info.Read(path);
            Assert.Equal(Mf.FormatH264, info.VideoFormat);
            Assert.Equal((640, 360, 30), (info.Width, info.Height, info.Frames));
            Assert.InRange(info.LastFrameEnd, 9_900_000, 10_100_000);
            // The picture is what was copied into the texture, not an empty one.
            var (band, dark) = BrightnessAt(path, frame: 10, 10 * 8 + 4, 200);
            Assert.True(band > 180 && dark < 60, $"band {band}, elsewhere {dark}");
        }
        finally
        {
            Com.Release(picture);
            Com.Release(context);
            Com.Release(device);
        }
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void Frames_in_memory_become_an_H264_file_with_the_right_frames_and_duration(bool hardware)
    {
        string path = Path.Combine(_folder, $"memory-{hardware}.mp4");
        var plan = VideoPlan.For(new RectI(0, 0, 321, 241), new RectI(0, 0, 1000, 1000)).NotEnlarged();
        using (var writer = new Mp4Writer(path, plan.Width, plan.Height, 30, audio: true, device: 0, allowHardware: hardware))
        {
            var tone = Tone(Mp4Writer.AudioRate * 2);
            const int chunk = 960; // 20 ms, as the audio thread sends it
            int written = 0;
            void AudioUntil(long time)
            {
                for (; written * chunk < tone.Length / 2 && written * 200_000L <= time; written++)
                    writer.WriteAudio(tone.AsSpan(written * chunk * 2, chunk * 2), written * 200_000L);
            }
            for (int slot = 0; slot < 60; slot++)
            {
                nint frame = writer.NewFrame();
                Assert.NotEqual(0, frame);
                int f = slot;
                writer.Fill(frame, (rows, pitch) => Pattern(rows, pitch, plan.Width, plan.Height, f));
                writer.WriteFrame(frame, slot);
                AudioUntil(slot * 10_000_000L / 30);
            }
            AudioUntil(long.MaxValue);
            Assert.Equal(100, written);
            Assert.Equal(0, writer.Finish());
        }
        var info = Mp4Info.Read(path);
        Assert.Equal(Mf.FormatH264, info.VideoFormat);
        Assert.Equal((320, 240), (info.Width, info.Height));
        Assert.Equal(60, info.Frames);
        // Picture and sound both start at zero: nothing shifts one against the other.
        Assert.Equal(0, info.FirstFrame);
        Assert.InRange(info.LastFrameEnd, 19_900_000, 20_100_000);
        Assert.True(info.HasAudio);
        Assert.Equal(Mf.FormatAac, info.AudioFormat);
        Assert.InRange(info.AudioStart, 0, 300_000);
        Assert.InRange(info.AudioEnd, 19_000_000, 20_500_000);
    }

    /// <summary>The file keeps only how long each frame is, so one before a hole has to say that it stays.</summary>
    [Theory]
    [InlineData(true, true)]
    [InlineData(false, true)]
    [InlineData(false, false)]
    public void A_frame_that_stays_keeps_what_follows_in_its_place(bool onGpu, bool hardware)
    {
        // A long hole; then short ones, as an encoder that is too slow for a while leaves them.
        static int Slots(int slot) => slot == 40 ? 43 : slot is >= 90 and < 240 && slot % 2 == 1 ? 2 : 1;
        string path = Path.Combine(_folder, $"stays-{onGpu}-{hardware}.mp4");
        var starts = new List<int>();
        var (device, context) = onGpu ? Direct3D.CreateDevice() : default;
        try
        {
            using var writer = new Mp4Writer(path, 640, 360, 60, audio: true, device, hardware);
            writer.WriteAudio(Tone(Mp4Writer.AudioRate * 5), 0);
            for (int slot = 0; slot < 300; slot += Slots(slot))
            {
                starts.Add(slot);
                nint frame;
                while ((frame = writer.NewFrame()) == 0) Thread.Sleep(1);
                if (!writer.OnGpu) writer.Fill(frame, (rows, pitch) => Pattern(rows, pitch, 640, 360, slot));
                else Com.Release(writer.TextureOf(frame, out _));
                writer.WriteFrame(frame, slot, Slots(slot));
            }
            Assert.Equal(0, writer.Finish());
        }
        finally
        {
            Com.Release(context);
            Com.Release(device);
        }
        var info = Mp4Info.Read(path);
        Assert.Equal(onGpu ? starts.Count : 300, info.Frames);
        Assert.Equal(0, info.FirstFrame);
        Assert.InRange(info.LastFrameEnd, 49_990_000, 50_010_000);
        Assert.InRange(info.AudioEnd, 49_800_000, 50_500_000);
        if (!onGpu) return;
        var times = Mp4Info.FrameTimes(path);
        Assert.Equal(starts, times.Select(t => (int)Math.Round(t * 60 / 1e7)));
        // Seeking goes by the index: it lands on the last frame that stands for itself, not one from somewhere else.
        long found = Mp4Info.FrameTimes(path, from: 40_000_000)[0];
        Assert.Contains(found, times);
        Assert.InRange(found, 0, 40_000_000);
    }

    private static short[] Tone(int frames)
    {
        var samples = new short[frames * 2];
        for (int i = 0; i < frames; i++) samples[2 * i] = samples[2 * i + 1] = (short)(8000 * Math.Sin(i * 2 * Math.PI * 440 / Mp4Writer.AudioRate));
        return samples;
    }

    [Fact]
    public void The_pool_runs_dry_instead_of_growing()
    {
        string path = Path.Combine(_folder, "pool.mp4");
        using var writer = new Mp4Writer(path, 64, 64, 30, audio: false, device: 0, allowHardware: false);
        var frames = new List<nint>();
        for (int i = 0; i < Mp4Writer.PoolSize + 2; i++) if (writer.NewFrame() is var f && f != 0) frames.Add(f);
        Assert.Equal(Mp4Writer.PoolSize, frames.Count);
        foreach (nint f in frames) Com.Release(f);
        nint again = writer.NewFrame();
        Assert.NotEqual(0, again);
        Com.Release(again);
    }
}

public unsafe class PictureScalerTests
{
    /// <summary>Puts a made-up area through the scaler and reads the video's picture back.</summary>
    private static uint[] Scale(VideoPlan plan, Func<int, int, uint> area)
    {
        var (device, context) = Direct3D.CreateDevice();
        nint target = 0;
        try
        {
            target = Direct3D.CreateTexture(device, TextureDesc.Bgra(plan.Width, plan.Height));
            using var scaler = new PictureScaler(device, plan, target);
            var pixels = new uint[plan.Source.Width * plan.Source.Height];
            for (int i = 0; i < pixels.Length; i++) pixels[i] = 0xFF000000 | area(i % plan.Source.Width, i / plan.Source.Width);
            fixed (uint* p = pixels)
                ((delegate* unmanaged<nint, nint, uint, int*, void*, uint, uint, void>)Com.Slot(context, 48))(context, scaler.Picture, 0, null, p, (uint)plan.Source.Width * 4, 0);
            scaler.Run(context);
            return Read(device, context, target, plan.Width, plan.Height);
        }
        finally
        {
            Com.Release(target);
            Com.Release(context);
            Com.Release(device);
        }
    }

    /// <summary>The pixels of a texture.</summary>
    internal static uint[] Read(nint device, nint context, nint texture, int width, int height)
    {
        var desc = TextureDesc.Bgra(width, height);
        (desc.Usage, desc.BindFlags, desc.CpuAccess) = (Direct3D.UsageStaging, 0, Direct3D.CpuRead);
        nint staging = Direct3D.CreateTexture(device, desc);
        Direct3D.Copy(context, staging, texture);
        byte* rows = Direct3D.Map(context, staging, out int pitch);
        var result = new uint[width * height];
        for (int i = 0; i < result.Length; i++) result[i] = ((uint*)(rows + (long)(i / width) * pitch))[i % width];
        Direct3D.Unmap(context, staging);
        Com.Release(staging);
        return result;
    }

    [Fact]
    public void Enlarging_repeats_every_pixel_exactly()
    {
        var plan = VideoPlan.For(new RectI(0, 0, 640, 360), new RectI(0, 0, 1920, 1080));
        static uint Area(int x, int y) => (uint)(x * 7919 + y * 104729) & 0xFFFFFF;
        var video = Scale(plan, Area);
        for (int y = 0; y < 1080; y++)
            for (int x = 0; x < 1920; x++)
                if (video[y * 1920 + x] != (0xFF000000 | Area(x / 3, y / 3))) Assert.Fail($"pixel {x},{y} is {video[y * 1920 + x]:X8}");
    }

    [Theory]
    [InlineData(5120, 2880)]
    [InlineData(11520, 2160)] // halved before it is drawn
    public void Reducing_keeps_the_picture_in_place_and_blends_thin_lines(int width, int height)
    {
        var bounds = new RectI(0, 0, width, height);
        var plan = VideoPlan.For(bounds, bounds);
        // Left half: a ramp. Right half: lines one pixel wide, which must become grey rather than drop out.
        var video = Scale(plan, (x, y) => x < width / 2 ? (uint)(x * 255 / width) * 0x010101 : y % 2 == 0 ? 0xFFFFFFu : 0);
        for (int x = 100; x < plan.Width / 2 - 100; x += 97)
            Assert.InRange((int)(video[plan.Width * (plan.Height / 2) + x] & 255) - x * 255 / plan.Width, -2, 2);
        double sum = 0;
        for (int y = 0; y < plan.Height; y++) sum += video[y * plan.Width + plan.Width * 3 / 4] & 255;
        Assert.InRange(sum / plan.Height, 120, 135);
    }
}

public class RecordingFlowTests
{
    private sealed class FakeRecorder : IRecorderProcess
    {
        public bool CanLaunch = true;
        public readonly List<string> Calls = [];
        public bool Launch() { Calls.Add("launch"); return CanLaunch; }
        public void Start(RecordingRequest r) => Calls.Add($"start {r.Area.L},{r.Area.T},{r.Area.R},{r.Area.B} {r.Path}");
        public void TogglePause() => Calls.Add("pause");
        public void Stop() => Calls.Add("stop");
    }

    private static RecordingRequest Request(string path) => new(new RectI(10, 20, 330, 260), RecordingSetup.Default, path);

    [Fact]
    public void Area_chosen_before_the_recorder_is_ready_is_sent_when_it_is()
    {
        var rec = new FakeRecorder();
        var flow = new RecordingFlow(rec);
        Assert.True(flow.Choose());
        Assert.True(flow.Launch());
        flow.Chosen(Request("a.mp4"));
        Assert.Equal(RecordingStage.Starting, flow.Stage);
        Assert.Equal(["launch"], rec.Calls);
        flow.Ready();
        Assert.Equal(["launch", "start 10,20,330,260 a.mp4"], rec.Calls);
        flow.Started();
        Assert.Equal(RecordingStage.Recording, flow.Stage);
        Assert.True(flow.RequestStop());
        Assert.False(flow.RequestStop());
        Assert.Equal("stop", rec.Calls[^1]);
        flow.Finished();
        Assert.Equal(RecordingStage.Idle, flow.Stage);
        Assert.False(flow.Exited());
    }

    [Fact]
    public void Area_chosen_after_the_recorder_is_ready_is_sent_at_once()
    {
        var rec = new FakeRecorder();
        var flow = new RecordingFlow(rec);
        flow.Choose();
        flow.Launch();
        flow.Ready();
        flow.Chosen(Request("b.mp4"));
        Assert.Equal("start 10,20,330,260 b.mp4", rec.Calls[^1]);
        Assert.Equal("b.mp4", flow.Path);
    }

    [Fact]
    public void Cancelling_closes_the_recorder_once_it_can_hear_it()
    {
        var rec = new FakeRecorder();
        var flow = new RecordingFlow(rec);
        flow.Choose();
        flow.Launch();
        flow.Chosen(null);
        Assert.Equal(RecordingStage.Stopping, flow.Stage);
        flow.Ready();
        Assert.Equal(["launch", "stop"], rec.Calls);
        Assert.False(flow.Exited()); // nothing was being recorded
        Assert.True(flow.Choose());
    }

    [Fact]
    public void An_overlay_that_could_not_open_leaves_nothing_to_wait_for()
    {
        var rec = new FakeRecorder();
        var flow = new RecordingFlow(rec);
        Assert.True(flow.Choose());
        flow.Chosen(null); // opening the overlay threw, before any recorder was started
        Assert.Equal(RecordingStage.Idle, flow.Stage);
        Assert.False(flow.TakeQueued());
        Assert.True(flow.Choose());
        Assert.True(flow.Launch());
        Assert.Equal(["launch"], rec.Calls);
    }

    [Fact]
    public void A_recorder_that_fails_while_the_user_chooses_is_reported_and_the_shortcut_works_again()
    {
        var rec = new FakeRecorder();
        var flow = new RecordingFlow(rec);
        flow.Choose();
        flow.Launch();
        Assert.True(flow.Finished()); // for example no Media Foundation: it ends before it is even ready
        Assert.Equal(RecordingStage.Idle, flow.Stage);
        flow.Chosen(Request("i.mp4")); // the overlay closes afterwards
        Assert.Equal(RecordingStage.Idle, flow.Stage);
        Assert.True(flow.Choose());
        Assert.True(flow.Launch());
        Assert.Equal(["launch", "launch"], rec.Calls);
    }

    [Fact]
    public void A_recorder_that_disappears_while_the_user_chooses_is_reported_and_the_shortcut_works_again()
    {
        var flow = new RecordingFlow(new FakeRecorder());
        flow.Choose();
        flow.Launch();
        flow.Ready();
        Assert.True(flow.Exited()); // exited with code 3 or 4, or was killed
        Assert.Equal(RecordingStage.Idle, flow.Stage);
        Assert.True(flow.Choose());
    }

    [Fact]
    public void Cancelling_stays_silent_when_the_recorder_then_ends()
    {
        var flow = new RecordingFlow(new FakeRecorder());
        flow.Choose();
        flow.Launch();
        flow.Ready();
        flow.Chosen(null);
        Assert.False(flow.Finished());
        flow.Choose();
        flow.Launch();
        flow.Chosen(null);
        Assert.False(flow.Exited());
    }

    [Fact]
    public void Recording_again_right_after_cancelling_uses_the_recorder_still_getting_ready()
    {
        var rec = new FakeRecorder();
        var flow = new RecordingFlow(rec);
        flow.Choose();
        flow.Launch();
        flow.Chosen(null); // Esc before the recorder is ready
        Assert.True(flow.Choose());
        Assert.Equal(RecordingStage.Choosing, flow.Stage);
        Assert.True(flow.Launch());
        flow.Ready();
        flow.Chosen(Request("f.mp4"));
        Assert.Equal(["launch", "start 10,20,330,260 f.mp4"], rec.Calls); // one process, never stopped
    }

    [Fact]
    public void Recording_again_while_the_last_recorder_closes_opens_the_overlay_once_it_is_gone()
    {
        var rec = new FakeRecorder();
        var flow = new RecordingFlow(rec);
        flow.Choose();
        flow.Launch();
        flow.Ready();
        flow.Chosen(null); // Esc: the ready recorder is told to close
        Assert.False(flow.Choose());
        Assert.False(flow.TakeQueued()); // not gone yet
        Assert.False(flow.Exited());
        Assert.True(flow.TakeQueued());
        Assert.False(flow.TakeQueued()); // only once
        Assert.True(flow.Choose());
        Assert.True(flow.Launch());
        Assert.Equal(["launch", "stop", "launch"], rec.Calls);
    }

    [Fact]
    public void Recording_again_while_a_video_is_being_saved_waits_for_it()
    {
        var flow = new RecordingFlow(new FakeRecorder());
        flow.Choose();
        flow.Launch();
        flow.Ready();
        flow.Chosen(Request("g.mp4"));
        flow.Started();
        Assert.True(flow.RequestStop());
        Assert.False(flow.Choose());
        flow.Finished();
        Assert.True(flow.TakeQueued());
    }

    [Fact]
    public void The_tray_shows_the_recording_from_the_moment_the_area_is_chosen()
    {
        var flow = new RecordingFlow(new FakeRecorder());
        flow.Choose();
        flow.Launch();
        flow.Chosen(Request("h.mp4"));
        Assert.Equal(RecordingStage.Starting, flow.Stage); // RecordingControl.IsRecording covers Starting
        Assert.True(flow.RequestStop()); // and stopping then is possible
    }

    [Fact]
    public void Stopping_before_the_first_frame_tells_the_recorder_nothing_more()
    {
        var rec = new FakeRecorder();
        var flow = new RecordingFlow(rec);
        flow.Choose();
        flow.Launch();
        flow.Chosen(Request("c.mp4"));
        Assert.True(flow.RequestStop());
        flow.Ready();
        Assert.Equal(["launch", "stop"], rec.Calls);
    }

    [Fact]
    public void A_recorder_that_dies_while_recording_is_reported()
    {
        var flow = new RecordingFlow(new FakeRecorder());
        flow.Choose();
        flow.Launch();
        flow.Ready();
        flow.Chosen(Request("d.mp4"));
        flow.Started();
        Assert.True(flow.Exited());
        Assert.Equal(RecordingStage.Idle, flow.Stage);
    }

    [Fact]
    public void A_recorder_that_cannot_start_leaves_nothing_behind()
    {
        var flow = new RecordingFlow(new FakeRecorder { CanLaunch = false });
        flow.Choose();
        Assert.False(flow.Launch());
        Assert.Equal(RecordingStage.Idle, flow.Stage);
        flow.Chosen(Request("e.mp4")); // the overlay closes later: ignored
        Assert.Equal(RecordingStage.Idle, flow.Stage);
        Assert.False(flow.RequestStop());
    }
}

public class RecordingReportTests
{
    [Fact]
    public void An_error_after_frames_were_written_says_where_the_video_is()
    {
        var r = RecordingReport.For(RecordingEnd.CutShort, RecordingIssues.None, @"C:\v\a.mp4", exists: true)!.Value;
        Assert.Equal(@"C:\v\a.mp4", r.File);
        Assert.Contains(@"C:\v\a.mp4", r.Text);
        Assert.True(r.Warning);
    }

    [Fact]
    public void Without_Media_Foundation_the_user_is_told_to_add_the_Media_Feature_Pack()
    {
        var r = RecordingReport.For(RecordingEnd.NoMediaFoundation, RecordingIssues.None, "", exists: false)!.Value;
        Assert.Contains("Media Feature Pack", r.Title);
        Assert.Contains("Media Feature Pack", r.Text);
        Assert.Null(r.File);
    }

    [Fact]
    public void An_error_before_any_frame_offers_no_file()
    {
        Assert.Null(RecordingReport.For(RecordingEnd.Failed, RecordingIssues.None, "a.mp4", exists: true)!.Value.File);
        Assert.Null(RecordingReport.For(RecordingEnd.CutShort, RecordingIssues.None, "a.mp4", exists: false)!.Value.File);
    }

    [Fact]
    public void A_saved_video_lists_what_was_missing_and_a_cancelled_one_says_nothing()
    {
        var r = RecordingReport.For(RecordingEnd.Saved, RecordingIssues.Reduced, "a.mp4", exists: true)!.Value;
        Assert.Contains(Strings.ReducedText, r.Text);
        Assert.True(r.Warning);
        Assert.False(RecordingReport.For(RecordingEnd.Saved, RecordingIssues.None, "a.mp4", true)!.Value.Warning);
        Assert.Null(RecordingReport.For(RecordingEnd.NothingRecorded, RecordingIssues.None, "a.mp4", true));
    }
}

public class RecorderBarTests
{
    [Fact]
    public void The_bar_says_preparing_until_the_first_frame_then_shows_the_time()
    {
        var five = TimeSpan.FromSeconds(5);
        Assert.Equal(Strings.PreparingVideo, RecorderBarLayout.TimeText(RecorderState.Preparing, default));
        Assert.Equal("00:00:05", RecorderBarLayout.TimeText(RecorderState.Recording, five));
        Assert.Equal("00:00:05", RecorderBarLayout.TimeText(RecorderState.Paused, five));
        Assert.Equal("00:00:05", RecorderBarLayout.TimeText(RecorderState.Asking, five));
        Assert.Equal(Strings.SavingVideo, RecorderBarLayout.TimeText(RecorderState.Saving, five));
    }

    [Theory]
    [InlineData(0, "00:00:00")]
    [InlineData(61, "00:01:01")]
    [InlineData(3 * 3600 + 25 * 60 + 7, "03:25:07")]
    public void Elapsed_time_reads_as_hours_minutes_seconds(int seconds, string expected) =>
        Assert.Equal(expected, RecorderBarLayout.Elapsed(TimeSpan.FromSeconds(seconds)));

    [Fact]
    public void The_bar_takes_the_place_of_the_one_before_and_leaves_the_taskbar_free()
    {
        var monitor = new RectI(0, 0, 1920, 1080);
        var work = monitor with { B = 1032 };
        var panel = new RecorderBarLayout(null, 1).Panel;
        RectI At(RectI area) => panel.Offset(RecorderBarLayout.Place(panel, area, work, 1).X, RecorderBarLayout.Place(panel, area, work, 1).Y);
        foreach (var area in new[] { new RectI(400, 300, 1000, 800), new RectI(400, 300, 1000, 1000), monitor })
        {
            var before = new RecordBar(area, work, 1).Panel;
            Assert.Equal((before.T, before.B), (At(area).T, At(area).B));
            Assert.InRange(before.L + before.R - At(area).L - At(area).R, -2, 2); // both in the middle
        }
        Assert.True(At(new RectI(400, 300, 1000, 800)).T >= 800);
        Assert.True(At(new RectI(400, 300, 1000, 1000)).B <= 300);
        Assert.True(work.Contains(At(monitor)));
        Assert.True(work.Contains(At(new RectI(0, 960, 200, 1020))));
    }

    [Fact]
    public void Its_buttons_are_as_large_as_those_of_the_bar_before()
    {
        foreach (float scale in new[] { 1, 1.25f, 1.5f, 2 })
        {
            var before = new RecordBar(new RectI(400, 300, 1000, 800), new RectI(0, 0, 3840, 2160), scale);
            var bar = new RecorderBarLayout(null, scale);
            Assert.Equal(before.Panel.Height, bar.Panel.Height);
            foreach (var r in new[] { bar.Pause, bar.Stop, bar.Discard })
                Assert.Equal((before.Buttons[0].Rect.Width, before.Buttons[0].Rect.Height), (r.Width, r.Height));
        }
    }

    [Fact]
    public void Tooltips_say_what_a_button_does_now_and_which_keys_do_the_same()
    {
        Hotkey stop = new(Modifiers.Ctrl, Win32.VK_SNAPSHOT), pause = new(Modifiers.Alt, 'P');
        string Tip(RecorderButton button, RecorderState state) => RecorderBarLayout.TipOf(button, state, stop, pause);
        Assert.Equal($"{Strings.Pause} (Alt+P)", Tip(RecorderButton.Pause, RecorderState.Recording));
        Assert.Equal($"{Strings.Resume} (Alt+P)", Tip(RecorderButton.Pause, RecorderState.Paused));
        Assert.Equal($"{Strings.StopAndSave} (Ctrl+PrtSc)", Tip(RecorderButton.Stop, RecorderState.Recording));
        Assert.Equal($"{Strings.CancelRecording} (Ctrl+PrtSc)", Tip(RecorderButton.Stop, RecorderState.Preparing));
        Assert.Equal(Strings.DiscardVideo, Tip(RecorderButton.Discard, RecorderState.Recording));
        Assert.Equal(Strings.MoveBar, Tip(RecorderButton.Move, RecorderState.Recording));
        Assert.Equal(Strings.Pause, RecorderBarLayout.TipOf(RecorderButton.Pause, RecorderState.Recording, stop, default));
    }

    [Fact]
    public void Tray_dot_is_red_in_the_middle_and_clear_in_the_corners()
    {
        uint[] pixels = new uint[16 * 16];
        RecordingDot.Draw(pixels, 16);
        Assert.Equal(0u, pixels[0] >> 24);
        uint middle = pixels[8 * 16 + 8];
        Assert.Equal(0xFFu, middle >> 24);
        Assert.Equal(0xFFu, (middle >> 16) & 0xFF);
        Assert.True(((middle >> 8) & 0xFF) < 0x80);
    }

    [Fact]
    public void Audio_problems_are_named_once_each()
    {
        Assert.Null(IssueText.Short(RecordingIssues.None));
        string both = IssueText.Short(RecordingIssues.NoSpeakers | RecordingIssues.MicrophoneBlocked)!;
        Assert.Contains(Strings.NoSpeakers, both);
        Assert.Contains(Strings.MicrophoneBlocked, both);
        Assert.Equal(2, IssueText.Long(RecordingIssues.NoSpeakers | RecordingIssues.NoMicrophone).Split('\n').Length);
    }

    [Fact]
    public void A_failing_sound_device_is_not_called_missing_computer_sound()
    {
        // The microphone may be the one that failed.
        Assert.Equal(Strings.AudioFailed, IssueText.Short(RecordingIssues.AudioFailed));
        Assert.DoesNotContain(Strings.NoSpeakers, IssueText.Short(RecordingIssues.AudioFailed)!);
        Assert.Equal(2, IssueText.Short(RecordingIssues.AudioFailed | RecordingIssues.NoSpeakers)!.Split(", ").Length);
    }
}

/// <summary>The mixer with made-up sound: the computer's and a microphone's, as WASAPI hands them over.</summary>
public class AudioMixerTests
{
    private static float[] Constant(int frames, float value) => Enumerable.Repeat(value, frames * AudioMixer.Channels).ToArray();

    private static short[] TakeAll(AudioMixer mixer, long upTo)
    {
        var output = new short[(upTo - mixer.Taken) * AudioMixer.Channels];
        Assert.Equal((int)(upTo - mixer.Taken), mixer.Take(upTo, output));
        return output;
    }

    [Fact]
    public void Two_sources_add_up_and_gaps_are_silence()
    {
        var mixer = new AudioMixer(2);
        mixer.Add(0, 0, Constant(4800, 0.25f));      // computer sound, the first 100 ms
        mixer.Add(1, 2400, Constant(4800, 0.5f));    // microphone, from 50 ms to 150 ms
        var mixed = TakeAll(mixer, 9600);
        short Frame(int f) => mixed[f * 2];
        Assert.Equal(8192, Frame(100));              // 0.25
        Assert.Equal(24575, Frame(3000));            // 0.25 + 0.5
        Assert.Equal(16384, Frame(6000));            // 0.5
        Assert.Equal(0, Frame(8000));                // nothing: silence
        Assert.Equal(0, mixer.Dropped);
    }

    [Fact]
    public void Loud_sound_is_clipped_not_wrapped()
    {
        var mixer = new AudioMixer(2);
        mixer.Add(0, 0, Constant(10, 0.9f));
        mixer.Add(1, 0, Constant(10, 0.9f));
        Assert.All(TakeAll(mixer, 10), s => Assert.Equal(short.MaxValue, s));
    }

    [Fact]
    public void Jitter_is_absorbed_so_packets_follow_on()
    {
        var mixer = new AudioMixer(1);
        mixer.Add(0, 0, Constant(480, 0.5f));
        // The next packet says it starts 5 ms late, then one 5 ms early: both are taken as following on.
        mixer.Add(0, 480 + 240, Constant(480, 0.5f));
        mixer.Add(0, 960 - 240, Constant(480, 0.5f));
        var mixed = TakeAll(mixer, 1440);
        Assert.All(mixed, s => Assert.Equal(16384, s));
        Assert.Equal(0, mixer.Dropped);
    }

    [Fact]
    public void A_long_gap_stays_a_gap_and_late_sound_is_dropped()
    {
        var mixer = new AudioMixer(1);
        mixer.Add(0, 0, Constant(480, 0.5f));
        mixer.Add(0, 48000, Constant(480, 0.5f));    // a second later: nothing played in between
        var first = TakeAll(mixer, 48000 + 480);
        Assert.Equal(0, first[24000 * 2]);
        Assert.Equal(16384, first[(48000 + 10) * 2]);
        // Sound for a time already written is dropped rather than shifting what follows.
        mixer.Add(0, 40000, Constant(480, 0.5f));
        Assert.Equal(480, mixer.Dropped);
    }

    [Fact]
    public void Sound_from_before_the_first_frame_is_cut_off()
    {
        var mixer = new AudioMixer(1);
        mixer.Add(0, -1000, Constant(2000, 0.5f));
        var mixed = TakeAll(mixer, 1500);
        Assert.Equal(16384, mixed[0]);
        Assert.Equal(16384, mixed[999 * 2]);
        Assert.Equal(0, mixed[1000 * 2]);
        Assert.Equal(0, mixer.Dropped);
    }

    [Fact]
    public void Frames_and_times_convert_both_ways_without_drift()
    {
        Assert.Equal(48000, AudioMixer.FrameAt(10_000_000));
        Assert.Equal(10_000_000, AudioMixer.TimeOf(48000));
        Assert.Equal(48000L * 3600, AudioMixer.FrameAt(10_000_000L * 3600));
        Assert.Equal(-1, AudioMixer.FrameAt(-1));
        Assert.Equal(0, AudioMixer.FrameAt(208));
    }
}
