using SnapLite.Imaging;
using Xunit;

namespace SnapLite.Tests;

public unsafe class TextPainterTests
{
    /// <summary>The rows above and below the letters of a line that is centred in a height.</summary>
    private static (int Above, int Below) Room(string text, int height, int px, bool typed)
    {
        using var picture = new Bitmap32(TextPainter.MeasureWidth(text, px, typed) + 8, height);
        var s = picture.AsSurface();
        s.Fill(picture.Bounds, 0xFF000000);
        TextPainter.Draw(s, text, 4, TextPainter.Centre(0, height, px, typed), px, 0xFFFFFFFF, typed);
        int first = height, last = -1;
        for (int y = 0; y < height; y++)
            for (int x = 0; x < picture.Width; x++)
                if ((picture.Bits[y * picture.Width + x] & 0xFF) > 0x80) (first, last) = (Math.Min(first, y), y);
        return (first, height - 1 - last);
    }

    [Theory]
    [InlineData(26, 14)] // a choice in the settings at 100, 150 and 200 %
    [InlineData(39, 21)]
    [InlineData(52, 28)]
    [InlineData(112, 60)]
    public void Letters_look_centred(int height, int px)
    {
        foreach (bool typed in new[] { false, true })
        {
            var (above, below) = Room("PNG", height, px, typed);
            Assert.True(Math.Abs(above - below) <= 2, $"capitals: {above} above, {below} below");
            // A g reaches below the line, but the word does not stand at the bottom.
            (above, below) = Room("Sáng", height, px, typed);
            Assert.True(below > 0 && above >= below && above <= 2 * below, $"with a g: {above} above, {below} below");
        }
    }
}
