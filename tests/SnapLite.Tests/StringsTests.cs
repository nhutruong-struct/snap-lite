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
            Assert.True(text != vi[name] || name is nameof(Strings.Copy) or nameof(Strings.CopyShort), $"{name} has no Vietnamese translation");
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
        void Fits(string name, int width, int size = 14)
        {
            int actual = TextPainter.MeasureWidth(texts[name], size);
            Assert.True(actual <= width, $"{name} \"{texts[name]}\" needs {actual} px of {width}");
        }
        // The pages on the left, beside their icons.
        foreach (string name in new[] { nameof(Strings.SavingImages), nameof(Strings.Recording), nameof(Strings.Shortcuts), nameof(Strings.General), nameof(Strings.About) }) Fits(name, 118);
        // Beside a box for a shortcut, a folder or choices.
        foreach (string name in new[] { nameof(Strings.CaptureRegion), nameof(Strings.CaptureScreen), nameof(Strings.RecordScreen), nameof(Strings.PauseOrResume) }) Fits(name, 268);
        foreach (string name in new[] { nameof(Strings.LanguageLabel), nameof(Strings.Theme) }) Fits(name, 120);
        foreach (string name in new[] { nameof(Strings.Format), nameof(Strings.JpegQuality), nameof(Strings.FrameRate), nameof(Strings.Countdown) }) Fits(name, 200);
        Fits(nameof(Strings.Folder), 96);
        Fits(nameof(Strings.AddDateAndTime), 176);
        foreach (string name in new[] { nameof(Strings.Off), nameof(Strings.Seconds) }) Fits(name, 58);
        foreach (string name in new[] { nameof(Strings.ThemeSystem), nameof(Strings.ThemeLight), nameof(Strings.ThemeDark) }) Fits(name, 108);
        // Beside a switch.
        foreach (string name in new[] { nameof(Strings.AskWhereToSave), nameof(Strings.NotifyAfterSave), nameof(Strings.CaptureCursor), nameof(Strings.IncludeTaskbar), nameof(Strings.ShowMagnifier),
            nameof(Strings.StartWithWindows), nameof(Strings.ShowVideoInFolder), nameof(Strings.SystemSoundTip), nameof(Strings.MicrophoneTip), nameof(Strings.PointerTip),
            nameof(Strings.ClickMarkTip), nameof(Strings.ClickSoundTip) }) Fits(name, 420);
        Fits(nameof(Strings.ShortcutHint), 500, size: 12);
        Fits(nameof(Strings.AboutText), 296, size: 12);
        foreach (string name in new[] { nameof(Strings.Browse), nameof(Strings.SaveShort), nameof(Strings.Cancel) }) Fits(name, 72);
        foreach (string name in new[] { nameof(Strings.Website), nameof(Strings.LatestVersion) }) Fits(name, 116);
        // The start window: beside the logo, beside an icon and a button, beside a switch, on a button.
        Fits(nameof(Strings.StartTitle), 440, size: 22);
        Fits(nameof(Strings.StartKeepsRunning), 440, size: 12);
        Fits(nameof(Strings.NothingInstalled), 318);
        Fits(nameof(Strings.WhereIcon), 438);
        Fits(nameof(Strings.WhereIconHint), 438, size: 12);
        Fits(nameof(Strings.ShowThisWindow), 420);
        foreach (string name in new[] { nameof(Strings.ShowFile), nameof(Strings.ChangeShortcut), nameof(Strings.Customize), nameof(Strings.TryCapture) }) Fits(name, 96);
        Assert.InRange(TextPainter.MeasureWidth(Strings.TakenByOther("Shift+PrtSc, Ctrl+PrtSc"), 14), 1, 318); // both defaults that others like to take
        Assert.True(Strings.ReadyText("Ctrl+Shift+Alt+PrtSc").Length < 256 && Strings.ReadyText("").Length < 256);
        var small = new RectI(0, 0, 1024, 768);
        foreach (bool record in new[] { false, true })
            Assert.True(small.Contains(new Overlay.StartBar(small, 1, record, last: true).Panel.Inflate(8)), $"start bar, record {record}: {new Overlay.StartBar(small, 1, record, last: true).Panel}");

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
