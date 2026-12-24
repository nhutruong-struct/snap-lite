using System.Runtime.InteropServices;
using SnapLite.App;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Recording;

namespace SnapLite.Tests;

public class SettingsTests
{
    [Fact]
    public void The_start_window_shows_unless_it_was_turned_off()
    {
        Assert.True(new Settings().ShowStartWindow);
        Assert.True(Settings.Parse(["Language=English"]).ShowStartWindow); // written before 1.5.0
        Assert.True(Settings.Parse(["ShowStartWindow=perhaps"]).ShowStartWindow);
        Assert.False(Settings.Parse(new Settings { ShowStartWindow = false }.ToLines()).ShowStartWindow);
    }

    /// <summary>Only a newer exe offers to replace the copy that runs, whose window title carries its version.</summary>
    [Theory]
    [InlineData("SnapLite", true)] // before 1.5.0
    [InlineData("SnapLite 1.5.0", true)]
    [InlineData("SnapLite 1.9.9", true)]
    [InlineData("SnapLite 1.10.0", false)]
    [InlineData("SnapLite 1.10.1", false)]
    [InlineData("SnapLite 2.0.0", false)]
    [InlineData("", true)]
    [InlineData("SnapLite something", true)]
    public void A_newer_exe_is_recognized(string titleOfRunningCopy, bool newer) =>
        Assert.Equal(newer, SingleInstance.IsNewer(new Version(1, 10, 0, 0), titleOfRunningCopy));

    [Fact]
    public void The_window_title_carries_the_version()
    {
        Assert.False(SingleInstance.IsNewer(typeof(Settings).Assembly.GetName().Version!, SingleInstance.Title));
        Assert.NotEqual(new Version(0, 0, 0), SingleInstance.VersionIn(SingleInstance.Title));
        Assert.NotEqual(SingleInstance.Closing, SingleInstance.Title);
    }

    [Fact]
    public void Settings_survive_a_round_trip()
    {
        var s = new Settings
        {
            RegionHotkey = new Hotkey(Modifiers.Ctrl | Modifiers.Shift, 'X'), ScreenHotkey = default, SaveFolder = @"D:\Screenshots\2026 = ảnh 画像",
            Format = ImageFormat.Jpg, JpegQuality = 75, AskWhereToSave = false, CaptureCursor = true, IncludeTaskbar = false, NotifyAfterSave = false, Magnifier = false, ImageStamp = StampPlace.BottomLeft, Language = Language.Japanese, Theme = ThemeChoice.Dark,
            RecordHotkey = new Hotkey(Modifiers.Alt, 'R'), PauseHotkey = new Hotkey(Modifiers.Alt, 'P'), VideoFolder = @"E:\Video = 動画", ShowVideoInFolder = false,
            Recording = new RecordingSetup(Fps: 60, Countdown: 10, SystemSound: false, Microphone: true, Pointer: false, ClickMark: true, ClickSound: true, Gif: true, Stamp: StampPlace.Top),
        };
        s.Style.Color = 0xFF0A84FF;
        s.Style.Width = 8;
        var back = Settings.Parse(s.ToLines());
        Assert.Equal(s.ToLines(), back.ToLines());
        Assert.Equal((s.RecordHotkey, s.PauseHotkey, s.Recording), (back.RecordHotkey, back.PauseHotkey, back.Recording));
        Assert.Equal((s.SaveFolder, s.VideoFolder, false), (back.SaveFolder, back.VideoFolder, back.ShowVideoInFolder));
        Assert.Equal((false, ThemeChoice.Dark, StampPlace.BottomLeft), (back.Magnifier, back.Theme, back.ImageStamp));
    }

    [Fact]
    public void Recording_defaults_keep_the_microphone_off()
    {
        var s = Settings.Parse(["RecordFps=45", "RecordMicrophone=maybe", "RecordCountdown=4", "VideoFolder=relative"]);
        Assert.Equal(new RecordingSetup(Fps: 30, Countdown: 3, SystemSound: true, Microphone: false, Pointer: true, ClickMark: false, ClickSound: false, Gif: false), s.Recording);
        Assert.Equal(new Hotkey(Modifiers.Ctrl, Win32.VK_SNAPSHOT), s.RecordHotkey);
        Assert.Equal(Settings.DefaultVideoFolder, s.VideoFolder);
        Assert.True(s.ShowVideoInFolder);
    }

    [Fact]
    public void Every_shortcut_is_different_by_default()
    {
        var s = new Settings();
        Hotkey[] keys = [s.RegionHotkey, s.ScreenHotkey, s.RecordHotkey, s.PauseHotkey];
        Assert.Equal(keys.Length, keys.Distinct().Count());
        Assert.All(keys, k => Assert.True(k.IsUsable));
    }

    [Fact]
    public void Damaged_settings_fall_back_to_defaults()
    {
        var s = Settings.Parse(["", "garbage", "=x", "RegionHotkey=A", "JpegQuality=abc", "SaveFolder=relative", "Color=zz", "LineWidth=999", "Language=Klingon", "Theme=7", "Magnifier=perhaps", "ImageStamp=Middle", "RecordStamp=9"]);
        Assert.Equal(new Hotkey(Modifiers.None, Win32.VK_SNAPSHOT), s.RegionHotkey);
        Assert.Equal(90, s.JpegQuality);
        Assert.Equal(Settings.DefaultSaveFolder, s.SaveFolder);
        Assert.Equal(20, s.Style.Width);
        Assert.Equal((ThemeChoice.System, true), (s.Theme, s.Magnifier));
        Assert.Equal((StampPlace.None, StampPlace.None), (s.ImageStamp, s.Recording.Stamp));
        Assert.Equal(Language.Vietnamese, s.Language);
    }

    [Theory]
    [InlineData("PrtSc", true)]
    [InlineData("Ctrl+Shift+PrtSc", true)]
    [InlineData("F9", true)]
    [InlineData("Ctrl+Alt+S", true)]
    [InlineData("", true)]
    [InlineData("S", false)]
    [InlineData("Shift+S", false)]
    [InlineData("Ctrl+Nope", false)]
    public void Hotkeys_parse_only_when_safe_to_register(string text, bool ok)
    {
        Assert.Equal(ok, Hotkey.TryParse(text, out var key));
        if (ok) Assert.Equal(text, key.ToString());
    }
}

public unsafe partial class ExportTests : IDisposable
{
    private readonly string _folder = Directory.CreateTempSubdirectory("snaplite-test").FullName;

    public void Dispose() => Directory.Delete(_folder, recursive: true);

    [Theory]
    [InlineData((int)ImageFormat.Png)]
    [InlineData((int)ImageFormat.Jpg)]
    public void Saved_files_have_the_right_format_and_size(int format)
    {
        using var s = new Session();
        using var pixels = new PixelCopy(s.Image, new RectI(10, 20, 331, 220));
        string path = ImageExport.NewFilePath(Path.Combine(_folder, "not there yet"), (ImageFormat)format, new DateTime(2026, 12, 22, 9, 5, 7));
        ImageExport.Save(pixels, path, (ImageFormat)format, 90);
        ImageExport.Save(pixels, path, (ImageFormat)format, 90); // overwriting works
        byte[] bytes = File.ReadAllBytes(path);
        if (format == (int)ImageFormat.Png)
        {
            Assert.Equal(new byte[] { 0x89, 0x50, 0x4E, 0x47 }, bytes[..4]);
            Assert.Equal((321, 200), (bytes[18] << 8 | bytes[19], bytes[22] << 8 | bytes[23]));
        }
        else Assert.Equal(new byte[] { 0xFF, 0xD8, 0xFF }, bytes[..3]);
        Assert.Single(Directory.GetFiles(Path.GetDirectoryName(path)!));
        Assert.EndsWith("_2" + ImageExport.Extension((ImageFormat)format), ImageExport.NewFilePath(Path.GetDirectoryName(path)!, (ImageFormat)format, new DateTime(2026, 12, 22, 9, 5, 7)));
    }

    [Fact]
    public void Captures_in_the_same_second_get_different_names_before_either_is_written()
    {
        var time = new DateTime(2026, 12, 22, 9, 0, 0);
        var names = Enumerable.Range(0, 3).Select(_ => ImageExport.NewFilePath(_folder, ImageFormat.Png, time)).ToList();
        Assert.Equal(3, names.Distinct().Count());
    }

    [Fact]
    public void A_failed_save_reports_an_error()
    {
        using var s = new Session();
        using var pixels = new PixelCopy(s.Image, new RectI(0, 0, 10, 10));
        string blocked = Path.Combine(_folder, "file");
        File.WriteAllText(blocked, "");
        Assert.ThrowsAny<IOException>(() => ImageExport.Save(pixels, Path.Combine(blocked, "a.png"), ImageFormat.Png, 90));
    }

    [LibraryImport("user32", SetLastError = true)] private static partial nint CreateWindowStationW(nint name, uint flags, uint access, nint security);
    [LibraryImport("user32")] private static partial nint GetProcessWindowStation();
    [LibraryImport("user32", SetLastError = true)] private static partial int SetProcessWindowStation(nint station);
    [LibraryImport("user32")] private static partial int CloseWindowStation(nint station);
    [LibraryImport("user32", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)] private static partial nint CreateDesktopW(string name, nint device, nint mode, uint flags, uint access, nint security);
    [LibraryImport("user32", SetLastError = true)] private static partial int SetThreadDesktop(nint desktop);

    [Fact]
    public void Removing_taskbars_crops_one_monitor_and_blanks_between_several()
    {
        static Bitmap32 White(int w, int h) { var b = new Bitmap32(w, h); b.AsSurface().Fill(b.Bounds, 0xFFFFFFFF); return b; }

        using var one = White(400, 300);
        Assert.Equal(new RectI(0, 0, 400, 280), ScreenCapture.KeepWorkAreas(one, [(one.Bounds, new RectI(0, 0, 400, 280))]));

        // The taskbar of the lower-resolution monitor on the left ends above the bottom of the one on the right.
        using var two = White(700, 300);
        var area = ScreenCapture.KeepWorkAreas(two, [(new(0, 0, 300, 200), new(0, 0, 300, 180)), (new(300, 0, 700, 300), new(300, 0, 700, 280))]);
        Assert.Equal(new RectI(0, 0, 700, 280), area);
        Assert.Equal(0u, *two.AsSurface().At(100, 190) & 0xFFFFFF);
        Assert.Equal(0xFFFFFFu, *two.AsSurface().At(100, 170) & 0xFFFFFF);
        Assert.Equal(0xFFFFFFu, *two.AsSurface().At(500, 190) & 0xFFFFFF);
    }

    /// <summary>Runs in its own window station, which has its own clipboard, so the user's clipboard is untouched.</summary>
    [Fact]
    public void Clipboard_receives_an_opaque_bitmap_with_the_selected_pixels()
    {
        using var s = new Session();
        var area = new RectI(100, 30, 303, 131);
        uint topLeft = s.Pixel(100, 30), bottomRight = s.Pixel(302, 130);
        Exception? failure = null;
        var thread = new Thread(() =>
        {
            nint original = GetProcessWindowStation(), station = CreateWindowStationW(0, 0, 0x37F, 0);
            try
            {
                Assert.True(station != 0 && SetProcessWindowStation(station) != 0, $"window station: {Marshal.GetLastPInvokeError()}");
                nint desktop = CreateDesktopW("test", 0, 0, 0, 0x1FF, 0);
                Assert.True(desktop != 0 && SetThreadDesktop(desktop) != 0, $"desktop: {Marshal.GetLastPInvokeError()}");
                nint owner = Win32.CreateWindowExW(0, "STATIC", null, 0, 0, 0, 0, 0, 0, 0, 0, 0);
                Assert.True(ImageExport.CopyToClipboard(owner, s.Image, area));

                Assert.NotEqual(0, Win32.OpenClipboard(owner));
                nint memory = Win32.GetClipboardData(8);
                Assert.NotEqual(0, memory);
                byte* p = (byte*)Win32.GlobalLock(memory);
                var header = *(BitmapInfoHeader*)p;
                uint* bits = (uint*)(p + header.Size);
                Assert.Equal((203, 101, 32), (header.Width, header.Height, header.BitCount));
                Assert.Equal(topLeft | 0xFF000000, bits[100 * 203]);
                Assert.Equal(bottomRight | 0xFF000000, bits[202]);
                Win32.GlobalUnlock(memory);
                Win32.CloseClipboard();
                Win32.DestroyWindow(owner);
            }
            catch (Exception ex) { failure = ex; }
            finally { SetProcessWindowStation(original); }
        });
        thread.Start();
        thread.Join();
        if (failure != null) throw new Xunit.Sdk.XunitException(failure.ToString());
    }
}
