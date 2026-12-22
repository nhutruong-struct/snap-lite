using System.Reflection;
using SnapLite.App;
using SnapLite.Imaging;

namespace SnapLite.Tests;

public sealed class StringsTests : IDisposable
{
    public void Dispose() => Strings.Language = Language.Vietnamese;

    private static Dictionary<string, string> All(Language language)
    {
        Strings.Language = language;
        const BindingFlags flags = BindingFlags.Public | BindingFlags.Static | BindingFlags.DeclaredOnly;
        var texts = typeof(Strings).GetProperties(flags).Where(p => p.PropertyType == typeof(string) && p.Name != nameof(Strings.LabelFace))
            .ToDictionary(p => p.Name, p => (string)p.GetValue(null)!);
        foreach (var m in typeof(Strings).GetMethods(flags).Where(m => !m.IsSpecialName && m.Name != nameof(Strings.NameOf)))
            texts[m.Name] = (string)m.Invoke(null, m.GetParameters().Select(p => p.ParameterType == typeof(int) ? (object)7 : "<arg>").ToArray())!;
        return texts;
    }

    [Fact]
    public void Vietnamese_is_the_default()
    {
        Assert.Equal(Language.Vietnamese, new Settings().Language);
        Assert.Equal(Language.Vietnamese, Settings.Parse([]).Language);
    }

    [Fact]
    public void Every_text_exists_and_differs_in_every_language()
    {
        var (en, vi, ja) = (All(Language.English), All(Language.Vietnamese), All(Language.Japanese));
        Assert.True(en.Count > 50, $"only {en.Count} texts found");
        foreach (var (name, text) in en)
        {
            Assert.All(new[] { text, vi[name], ja[name] }, s => Assert.False(string.IsNullOrWhiteSpace(s), name));
            Assert.True(text != ja[name] && vi[name] != ja[name], $"{name} has no Japanese translation");
            Assert.True(text != vi[name] || name == nameof(Strings.Copy), $"{name} has no Vietnamese translation");
            // An argument must not get lost in one of the translations.
            foreach (string arg in new[] { "<arg>", "7" })
                Assert.True(text.Contains(arg) == vi[name].Contains(arg) && text.Contains(arg) == ja[name].Contains(arg), $"{name} drops {arg}");
        }
    }

    [Theory]
    [InlineData("Tiếng Việt")]
    [InlineData("Ghi chú: sửa chỗ này, bỏ ệ ữ ợ ẵ")]
    [InlineData("日本語のテキスト")]
    [InlineData("Lỗi ở đây 日本語 ok")]
    public unsafe void Typed_text_is_complete_and_the_same_in_every_interface_language(string text)
    {
        const int size = 24;
        uint[] Pixels(string s, out int width)
        {
            width = TextPainter.MeasureWidth(s, size, typed: true);
            using var bitmap = new Bitmap32(600, 60);
            var surface = bitmap.AsSurface();
            surface.Fill(new RectI(0, 0, 600, 60), 0xFFFFFFFF);
            TextPainter.Draw(surface, s, 0, 0, size, 0xFF000000, typed: true);
            return new ReadOnlySpan<uint>(bitmap.Bits, 600 * 60).ToArray();
        }
        static int InkRight(uint[] pixels) => Enumerable.Range(0, pixels.Length).Where(i => (pixels[i] & 0xFFFFFF) != 0xFFFFFF).Max(i => i % 600) + 1;

        Strings.Language = Language.Vietnamese;
        var expected = Pixels(text, out int measured);
        Assert.InRange(InkRight(expected), measured - 6, measured + 2);
        Assert.True(InkRight(expected) > InkRight(Pixels(text[..^1], out _)), "the last character is missing");

        Strings.Language = Language.Japanese;
        Assert.Equal(expected, Pixels(text, out int width));
        Assert.Equal(measured, width);
    }

    /// <summary>Widths available in the settings window and in Windows notifications.</summary>
    [Theory]
    [InlineData((int)Language.English)]
    [InlineData((int)Language.Vietnamese)]
    [InlineData((int)Language.Japanese)]
    public void Texts_fit_where_they_are_shown(int language)
    {
        var texts = All((Language)language);
        void Fits(string name, int width, int size = 14, bool bold = false)
        {
            int actual = TextPainter.MeasureWidth(texts[name], size, bold);
            Assert.True(actual <= width, $"{name} \"{texts[name]}\" needs {actual} px of {width}");
        }
        Fits(nameof(Strings.CaptureRegion), 200);
        Fits(nameof(Strings.SaveScreen), 200);
        Fits(nameof(Strings.RecordScreen), 200);
        Fits(nameof(Strings.PauseOrResume), 200);
        foreach (string name in new[] { nameof(Strings.FrameRate), nameof(Strings.Countdown), nameof(Strings.Sound), nameof(Strings.Mouse) }) Fits(name, 106);
        foreach (string name in new[] { nameof(Strings.Off), nameof(Strings.Seconds) }) Fits(name, 46); // beside a radio button
        foreach (string name in new[] { nameof(Strings.ComputerSound), nameof(Strings.Microphone), nameof(Strings.Pointer), nameof(Strings.ClickSound) }) Fits(name, 120);
        Fits(nameof(Strings.RecordingHint), 408, size: 12);
        Fits(nameof(Strings.ShortcutHint), 408, size: 12);
        foreach (string name in new[] { nameof(Strings.Folder), nameof(Strings.Format), nameof(Strings.LanguageLabel) }) Fits(name, 78);
        Fits(nameof(Strings.JpegQuality), 108);
        Fits(nameof(Strings.Browse), 70);
        Fits(nameof(Strings.Cancel), 78);
        foreach (string name in new[] { nameof(Strings.AskWhereToSave), nameof(Strings.NotifyAfterSave), nameof(Strings.CaptureCursor), nameof(Strings.IncludeTaskbar), nameof(Strings.StartWithWindows),
            nameof(Strings.ShowVideoInFolder) }) Fits(name, 380);
        var small = new RectI(0, 0, 1024, 768);
        Assert.True(small.Contains(new Overlay.StartBar(small, 1).Panel.Inflate(8)), "start bar");

        Assert.True(small.Contains(new Overlay.StartBar(small, 1, record: true).Panel.Inflate(8)), "start bar when recording");

        foreach (string name in new[] { nameof(Strings.ReadyTitle), nameof(Strings.SavedTitle), nameof(Strings.ErrorTitle), nameof(Strings.SaveFailedTitle),
                     nameof(Strings.VideoSavedTitle), nameof(Strings.DisplayChangedTitle), nameof(Strings.DiskFullTitle), nameof(Strings.RecordingFailedTitle),
                     nameof(Strings.NoMediaFoundationTitle) })
            Assert.True(texts[name].Length < 64, name);
        Assert.True(Strings.ShortcutTakenTitle("Ctrl+Shift+Alt+PrtSc").Length < 64);
        foreach (string name in new[] { nameof(Strings.TrayTipRecording), nameof(Strings.TrayTipPaused) }) Assert.True(("SnapLite – " + texts[name]).Length < 128);
        foreach (string name in new[] { nameof(Strings.NoSpeakersText), nameof(Strings.NoMicrophoneText), nameof(Strings.MicrophoneBlockedText) })
            Assert.True(texts[name].Length < 128, name); // leaves room in a notification for the path
        Assert.True(texts[nameof(Strings.NoMediaFoundationText)].Length < 256); // a notification holds 255 characters
    }
}
