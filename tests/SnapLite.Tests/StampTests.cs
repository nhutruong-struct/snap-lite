using SnapLite.Imaging;

namespace SnapLite.Tests;

public unsafe class StampTests
{
    private static readonly DateTime s_time = new(2026, 12, 24, 9, 5, 7);
    private static readonly StampPlace[] s_places = Enum.GetValues<StampPlace>()[1..];

    [Fact]
    public void Date_and_time_are_written_as_the_language_does()
    {
        try
        {
            foreach (var (language, expected) in new[] { (Language.Vietnamese, "24/12/2026  09:05:07"), (Language.English, "2026-12-24  09:05:07"), (Language.Japanese, "2026/12/24  09:05:07") })
            {
                Strings.Language = language;
                Assert.Equal(expected, Stamp.TextOf(s_time));
            }
        }
        finally { Strings.Language = Language.Vietnamese; }
    }

    [Theory]
    [InlineData(1f)]
    [InlineData(1.5f)]
    [InlineData(2.25f)]
    public void There_are_three_places_at_the_top_and_three_at_the_bottom(float scale)
    {
        var area = new RectI(100, 50, 1380, 770);
        var middles = new List<(int X, int Y)>();
        foreach (var place in s_places)
        {
            var stamp = new Stamp(place) { Time = s_time };
            Assert.True(stamp.Fit(area, scale));
            Assert.True(area.Inflate(-(int)(8 * scale)).Contains(stamp.Rect), $"{place}: {stamp.Rect}");
            Assert.Equal(stamp.Rect.Width * stamp.Rect.Height, stamp.Pixels.Length);
            middles.Add(((stamp.Rect.L + stamp.Rect.R) / 2, (stamp.Rect.T + stamp.Rect.B) / 2));
        }
        for (int row = 0; row < 2; row++)
        {
            var three = middles.GetRange(row * 3, 3);
            Assert.All(three, m => Assert.Equal(row == 0, m.Y < 400));
            Assert.True(three[0].X < 420 && Math.Abs(three[1].X - 740) <= 1 && three[2].X > 1060);
        }
    }

    [Fact]
    public void It_gets_smaller_in_a_small_area_and_is_left_out_where_nobody_could_read_it()
    {
        var stamp = new Stamp(StampPlace.TopLeft) { Time = s_time };
        stamp.Fit(new RectI(0, 0, 600, 400), 1.5f);
        var usual = stamp.Rect;
        stamp.Fit(new RectI(0, 0, 160, 60), 1.5f);
        Assert.False(stamp.Rect.IsEmpty);
        Assert.True(stamp.Rect.Width < usual.Width && stamp.Rect.Height < usual.Height);
        stamp.Fit(new RectI(0, 0, 60, 60), 1.5f);
        Assert.True(stamp.Rect.IsEmpty);
        stamp.Fit(new RectI(0, 0, 600, 12), 1.5f);
        Assert.True(stamp.Rect.IsEmpty);
        var none = new Stamp(StampPlace.None) { Time = s_time };
        Assert.False(none.Fit(new RectI(0, 0, 600, 400), 1));
        Assert.True(none.Rect.IsEmpty);
    }

    [Fact]
    public void Its_pixels_are_made_anew_only_when_they_look_different()
    {
        var stamp = new Stamp(StampPlace.TopLeft) { Time = s_time };
        Assert.True(stamp.Fit(new RectI(0, 0, 600, 400), 1));
        Assert.False(stamp.Fit(new RectI(50, 50, 900, 400), 1)); // elsewhere
        stamp.Time = s_time.AddMilliseconds(400);
        Assert.False(stamp.Fit(new RectI(0, 0, 600, 400), 1));
        stamp.Time = s_time.AddSeconds(1);
        Assert.True(stamp.Fit(new RectI(0, 0, 600, 400), 1));
        Assert.True(stamp.Fit(new RectI(0, 0, 600, 400), 2));
    }

    /// <summary>The overlay stays open when the clipboard is busy or no file is chosen, so its picture must not keep the time.</summary>
    [Fact]
    public void It_is_in_a_picture_only_while_that_is_copied()
    {
        using var picture = new Bitmap32(640, 360);
        for (int i = 0; i < 640 * 360; i++) picture.Bits[i] = 0xFF000000 | (uint)i * 2654435761 >> 8;
        uint[] Copy() => new Span<uint>(picture.Bits, 640 * 360).ToArray();
        var before = Copy();
        foreach (var place in s_places)
        {
            var stamp = new Stamp(place) { Time = s_time };
            stamp.Fit(new RectI(100, 60, 500, 300), 1);
            using (stamp.On(picture))
            {
                var with = Copy();
                int changed = 0;
                for (int i = 0; i < with.Length; i++)
                {
                    if (with[i] == before[i]) continue;
                    changed++;
                    Assert.True(stamp.Rect.Contains(new PointI(i % 640, i / 640)));
                }
                Assert.True(changed > stamp.Pixels.Length * 9 / 10);
            }
            Assert.Equal(before, Copy());
        }
        using (new Stamp(StampPlace.None).On(picture)) Assert.Equal(before, Copy());
    }

    [Fact]
    public void It_can_be_read_on_light_and_on_dark()
    {
        foreach (var (name, below) in new[] { ("white", 0xFFFFFFFF), ("black", 0xFF000000) })
        {
            using var picture = new Bitmap32(420, 120);
            var s = picture.AsSurface();
            s.Fill(picture.Bounds, below);
            var stamp = new Stamp(StampPlace.BottomRight) { Time = s_time };
            stamp.Fit(picture.Bounds, 1.5f);
            stamp.Draw(s);
            uint darkest = 255, lightest = 0;
            for (int y = stamp.Rect.T + 3; y < stamp.Rect.B - 3; y++)
                for (int x = stamp.Rect.L + 8; x < stamp.Rect.R - 8; x++)
                {
                    uint grey = Shots.Pixel(picture, x, y) & 255;
                    (darkest, lightest) = (Math.Min(darkest, grey), Math.Max(lightest, grey));
                }
            Assert.True(lightest > 240 && darkest < 110, $"{name}: {darkest} to {lightest}");
            Shots.Write(picture, $"stamp-{name}");
        }
    }

    [Fact]
    public void The_selection_shows_it_already()
    {
        using var s = new Session(scale: 1.25f, stamp: new Stamp(StampPlace.TopRight) { Time = s_time });
        s.Drag(200, 150, 900, 600);
        using (var plain = new Session(scale: 1.25f))
        {
            plain.Drag(200, 150, 900, 600);
            using Bitmap32 with = s.Render(), without = plain.Render();
            var expected = new Stamp(StampPlace.TopRight) { Time = s_time };
            expected.Fit(s.C.Selection, 1.25f);
            var at = new PointI((expected.Rect.L + expected.Rect.R) / 2, expected.Rect.T + 2);
            Assert.NotEqual(Shots.Pixel(without, at.X, at.Y), Shots.Pixel(with, at.X, at.Y));
        }
        s.Shot("stamp-selection");
        Assert.Equal(0xE8ECF0u, s.Pixel(880, 170)); // not in the picture itself
    }
}
