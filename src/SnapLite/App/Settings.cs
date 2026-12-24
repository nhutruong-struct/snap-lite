using System.Globalization;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Overlay;
using SnapLite.Recording;

namespace SnapLite.App;

/// <summary>
/// User settings, stored as key=value lines. A settings.ini next to the exe wins over the one
/// in %APPDATA%, which makes the app portable.
/// </summary>
internal sealed class Settings
{
    private const string FileName = "settings.ini";

    public static string Folder { get; } = File.Exists(Path.Combine(AppContext.BaseDirectory, FileName))
        ? AppContext.BaseDirectory
        : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "SnapLite");

    public static string FilePath => Path.Combine(Folder, FileName);

    public static string DefaultSaveFolder =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyPictures), "SnapLite");

    public static string DefaultVideoFolder =>
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyVideos), "SnapLite");

    public Hotkey RegionHotkey { get; set; } = new(Modifiers.None, Win32.VK_SNAPSHOT);
    public Hotkey ScreenHotkey { get; set; } = new(Modifiers.Shift, Win32.VK_SNAPSHOT);
    /// <summary>Starts a screen recording, and stops it while one is running.</summary>
    public Hotkey RecordHotkey { get; set; } = new(Modifiers.Ctrl, Win32.VK_SNAPSHOT);
    /// <summary>Pauses a recording and goes on with it; taken from other apps only while one is running.</summary>
    public Hotkey PauseHotkey { get; set; } = new(Modifiers.Ctrl | Modifiers.Shift, Win32.VK_SNAPSHOT);
    public string SaveFolder { get; set; } = DefaultSaveFolder;
    public string VideoFolder { get; set; } = DefaultVideoFolder;
    public ImageFormat Format { get; set; } = ImageFormat.Png;
    public int JpegQuality { get; set; } = 90;
    public bool AskWhereToSave { get; set; } = true;
    public bool CaptureCursor { get; set; }
    /// <summary>Where the date and time go in a picture that is copied, saved or pinned. For videos see <see cref="RecordingSetup.Stamp"/>.</summary>
    public StampPlace ImageStamp { get; set; }
    /// <summary>Whether the full-screen shortcut keeps the taskbar in the picture.</summary>
    public bool IncludeTaskbar { get; set; } = true;
    public bool NotifyAfterSave { get; set; } = true;
    /// <summary>Whether the pixels at the mouse are shown enlarged while choosing an area.</summary>
    public bool Magnifier { get; set; } = true;
    public ThemeChoice Theme { get; set; } = ThemeChoice.System;
    public Language Language { get; set; } = Language.Vietnamese;
    public RecordingSetup Recording { get; set; } = RecordingSetup.Default;
    /// <summary>Whether Explorer shows a finished video in its folder.</summary>
    public bool ShowVideoInFolder { get; set; } = true;
    /// <summary>Whether opening the exe shows the start window. Opening it while SnapLite runs always does.</summary>
    public bool ShowStartWindow { get; set; } = true;
    public DrawingStyle Style { get; } = new();

    public static Settings Load() => File.Exists(FilePath) ? Parse(File.ReadAllLines(FilePath)) : new Settings();

    public void Save()
    {
        Directory.CreateDirectory(Folder);
        File.WriteAllLines(FilePath, ToLines());
    }

    /// <summary>For a choice made in passing: where the settings cannot be written, it holds until SnapLite exits.</summary>
    public void TrySave()
    {
        try { Save(); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { ErrorLog.Write(ex); }
    }

    /// <summary>Unknown keys and invalid values are skipped, leaving the default.</summary>
    public static Settings Parse(IEnumerable<string> lines)
    {
        var s = new Settings();
        foreach (string line in lines)
        {
            int eq = line.IndexOf('=');
            if (eq <= 0) continue;
            string value = line[(eq + 1)..].Trim();
            switch (line[..eq].Trim())
            {
                case nameof(RegionHotkey): if (Hotkey.TryParse(value, out var region)) s.RegionHotkey = region; break;
                case nameof(ScreenHotkey): if (Hotkey.TryParse(value, out var screen)) s.ScreenHotkey = screen; break;
                case nameof(RecordHotkey): if (Hotkey.TryParse(value, out var record)) s.RecordHotkey = record; break;
                case nameof(PauseHotkey): if (Hotkey.TryParse(value, out var pause)) s.PauseHotkey = pause; break;
                case "RecordFps": if (value is "30" or "60") s.Recording = s.Recording with { Fps = int.Parse(value) }; break;
                case "RecordCountdown": if (int.TryParse(value, out int wait) && RecordingSetup.Countdowns.Contains(wait)) s.Recording = s.Recording with { Countdown = wait }; break;
                case "RecordSystemAudio": if (bool.TryParse(value, out bool system)) s.Recording = s.Recording with { SystemSound = system }; break;
                case "RecordMicrophone": if (bool.TryParse(value, out bool mic)) s.Recording = s.Recording with { Microphone = mic }; break;
                case "RecordPointer": if (bool.TryParse(value, out bool pointer)) s.Recording = s.Recording with { Pointer = pointer }; break;
                case "RecordClickMark": if (bool.TryParse(value, out bool marks)) s.Recording = s.Recording with { ClickMark = marks }; break;
                case "RecordStamp": if (Enum.TryParse(value, out StampPlace video) && Enum.IsDefined(video)) s.Recording = s.Recording with { Stamp = video }; break;
                case nameof(ImageStamp): if (Enum.TryParse(value, out StampPlace image) && Enum.IsDefined(image)) s.ImageStamp = image; break;
                case "RecordGif": if (bool.TryParse(value, out bool gif)) s.Recording = s.Recording with { Gif = gif }; break;
                case nameof(Magnifier): if (bool.TryParse(value, out bool magnifier)) s.Magnifier = magnifier; break;
                case nameof(Theme): if (Enum.TryParse(value, out ThemeChoice theme) && Enum.IsDefined(theme)) s.Theme = theme; break;
                case "RecordClickSound": if (bool.TryParse(value, out bool clicks)) s.Recording = s.Recording with { ClickSound = clicks }; break;
                case nameof(VideoFolder): if (Path.IsPathFullyQualified(value)) s.VideoFolder = value; break;
                case nameof(ShowVideoInFolder): if (bool.TryParse(value, out bool show)) s.ShowVideoInFolder = show; break;
                case nameof(ShowStartWindow): if (bool.TryParse(value, out bool start)) s.ShowStartWindow = start; break;
                case nameof(SaveFolder): if (Path.IsPathFullyQualified(value)) s.SaveFolder = value; break;
                case nameof(Format): if (value is "Png" or "Jpg") s.Format = value == "Jpg" ? ImageFormat.Jpg : ImageFormat.Png; break;
                case nameof(JpegQuality): if (int.TryParse(value, out int quality)) s.JpegQuality = Math.Clamp(quality, 10, 100); break;
                case nameof(AskWhereToSave): if (bool.TryParse(value, out bool ask)) s.AskWhereToSave = ask; break;
                case nameof(IncludeTaskbar): if (bool.TryParse(value, out bool taskbar)) s.IncludeTaskbar = taskbar; break;
                case nameof(CaptureCursor): if (bool.TryParse(value, out bool cursor)) s.CaptureCursor = cursor; break;
                case nameof(NotifyAfterSave): if (bool.TryParse(value, out bool notify)) s.NotifyAfterSave = notify; break;
                case nameof(Language): if (Enum.TryParse(value, out Language language) && Enum.IsDefined(language)) s.Language = language; break;
                case "Color": if (TryColor(value, out uint color)) s.Style.Color = color; break;
                case "MarkerColor": if (TryColor(value, out uint marker)) s.Style.MarkerColor = marker; break;
                case "LineWidth": if (int.TryParse(value, out int width)) s.Style.Width = Math.Clamp(width, 1, 20); break;
            }
        }
        return s;
    }

    public IEnumerable<string> ToLines() =>
    [
        $"{nameof(RegionHotkey)}={RegionHotkey}",
        $"{nameof(ScreenHotkey)}={ScreenHotkey}",
        $"{nameof(RecordHotkey)}={RecordHotkey}",
        $"{nameof(PauseHotkey)}={PauseHotkey}",
        $"{nameof(SaveFolder)}={SaveFolder}",
        $"{nameof(VideoFolder)}={VideoFolder}",
        $"{nameof(Format)}={(Format == ImageFormat.Jpg ? "Jpg" : "Png")}",
        $"{nameof(JpegQuality)}={JpegQuality}",
        $"{nameof(AskWhereToSave)}={AskWhereToSave}",
        $"{nameof(CaptureCursor)}={CaptureCursor}",
        $"{nameof(ImageStamp)}={ImageStamp}",
        $"{nameof(IncludeTaskbar)}={IncludeTaskbar}",
        $"{nameof(NotifyAfterSave)}={NotifyAfterSave}",
        $"{nameof(Magnifier)}={Magnifier}",
        $"{nameof(Language)}={Language}",
        $"{nameof(Theme)}={Theme}",
        $"RecordFps={Recording.Fps}",
        $"RecordCountdown={Recording.Countdown}",
        $"RecordSystemAudio={Recording.SystemSound}",
        $"RecordMicrophone={Recording.Microphone}",
        $"RecordPointer={Recording.Pointer}",
        $"RecordClickMark={Recording.ClickMark}",
        $"RecordClickSound={Recording.ClickSound}",
        $"RecordGif={Recording.Gif}",
        $"RecordStamp={Recording.Stamp}",
        $"{nameof(ShowVideoInFolder)}={ShowVideoInFolder}",
        $"{nameof(ShowStartWindow)}={ShowStartWindow}",
        $"Color={Style.Color & 0xFFFFFF:X6}",
        $"MarkerColor={Style.MarkerColor & 0xFFFFFF:X6}",
        $"LineWidth={Style.Width}",
    ];

    private static bool TryColor(string text, out uint color)
    {
        bool ok = uint.TryParse(text, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out color) && text.Length == 6;
        color |= 0xFF000000;
        return ok;
    }
}

/// <summary>The "start with Windows" entry of the current user.</summary>
internal static unsafe class AutoStart
{
    private const nint CurrentUser = unchecked((int)0x80000001);
    private const string Key = @"Software\Microsoft\Windows\CurrentVersion\Run", Name = "SnapLite";

    /// <summary>Tells a start by Windows, which stays silent, from one by the user.</summary>
    public const string Argument = "--autostart";

    private static string Command => $"\"{Environment.ProcessPath}\" {Argument}";

    private static string? Read()
    {
        var buffer = new char[1024];
        int bytes = buffer.Length * 2;
        fixed (char* p = buffer)
            return Win32.RegGetValueW(CurrentUser, Key, Name, 2, 0, p, ref bytes) == 0 ? new string(p) : null;
    }

    public static bool Enabled
    {
        get => Read() != null;
        set
        {
            if (value) Win32.RegSetKeyValueW(CurrentUser, Key, Name, 1, Command, (Command.Length + 1) * 2);
            else Win32.RegDeleteKeyValueW(CurrentUser, Key, Name);
        }
    }

    /// <summary>Follows the exe if the user moved it since turning auto-start on; adds the argument to entries of older versions.</summary>
    public static void Refresh()
    {
        if (Read() is { } command && command != Command) Enabled = true;
    }
}
