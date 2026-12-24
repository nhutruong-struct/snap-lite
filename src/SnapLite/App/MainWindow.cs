using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Overlay;
using SnapLite.Recording;

namespace SnapLite.App;

/// <summary>Hidden window that owns the tray icon, the global hotkeys and background saves.</summary>
internal static unsafe class MainWindow
{
    public const string ClassName = "SnapLite.Main";
    /// <summary>From an exe that was opened while this one runs. Versions before 1.5.0 send it too.</summary>
    public const uint ShowStartMessage = Win32.WM_APP + 1;
    private const uint TrayMessage = Win32.WM_APP + 2, SavedMessage = Win32.WM_APP + 3;
    private const int RegionId = 1, ScreenId = 2, RecordId = 3, PauseId = 4;
    private const nuint RegionTimer = 1, ScreenTimer = 2, NoTaskbarTimer = 3, RecordTimer = 5, LaterTimer = 6, TrayTimer = 7;
    /// <summary>Seconds to open a menu or arrange windows before the screen is captured.</summary>
    private const int LaterSeconds = 5;
    private enum Command { Region = 1, Later, Screen, ScreenNoTaskbar, Record, Pause, OpenFolder, OpenVideoFolder, Settings, About, Exit }

    private static readonly ConcurrentQueue<(string Path, string? Error, bool? Copied)> s_saved = new();
    private static Settings s_settings = new();
    private static nint s_hwnd, s_icon, s_recordingIcon;
    private static uint s_taskbarCreated;
    private static string? s_balloonFile;
    private static bool s_balloonOpensSettings;
    /// <summary>The shortcuts that another app has taken, or an empty text.</summary>
    private static string s_taken = "";
    private static bool s_takenUnreported;

    /// <param name="silent">Started by Windows, not by the user: only problems are reported.</param>
    public static void Create(Settings settings, bool silent)
    {
        s_settings = settings;
        s_icon = Win32.LoadAppIcon(Win32.GetSystemMetrics(49));
        s_taskbarCreated = Win32.RegisterWindowMessageW("TaskbarCreated");
        Win32.RegisterClass(ClassName, &WndProc, icon: Win32.LoadAppIcon(32));
        s_hwnd = Win32.CreateWindowExW(0, ClassName, SingleInstance.Title, Win32.WS_POPUP, 0, 0, 0, 0, 0, 0, Win32.GetModuleHandleW(0), 0);
        RecordingControl.Init(s_hwnd, settings);
        RecordingControl.Changed += OnRecordingChanged;
        RecordingControl.Report += (title, text, error, file) =>
        {
            Balloon(title, text, error);
            s_balloonFile = file;
        };
        AddTrayIcon();
        bool showStart = !silent && settings.ShowStartWindow, ok = RegisterHotkeys(report: !showStart);
        if (showStart) Win32.PostMessageW(s_hwnd, ShowStartMessage, 0, 0);
        else if (!silent && ok) Balloon(Strings.ReadyTitle, Strings.ReadyText(settings.RegionHotkey.ToString()));
    }

    /// <summary>The answer to opening the exe: a window, because a notification is easily missed and Windows hides new tray icons.</summary>
    private static void ShowStart()
    {
        if (OverlayWindow.IsOpen) return;
        AddTrayIcon(); // the window says where it is
        if (!SettingsWindow.IsOpen) RegisterHotkeys(report: false); // the other app may be gone by now
        SettingsWindow.OpenStart(s_settings, s_taken, onClosed: TrimMemory);
    }

    /// <summary>The first capture of a new user, from the start window.</summary>
    public static void TryCapture()
    {
        SettingsWindow.CloseStart(atOnce: true);
        Win32.SetTimer(s_hwnd, RegionTimer, 250, 0);
    }

    private static void TrimMemory() => Win32.SetProcessWorkingSetSize(Win32.GetCurrentProcess(), -1, -1);

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        try
        {
            if (Handle(hwnd, msg, wp, lp)) return 0;
        }
        catch (Exception ex)
        {
            ErrorLog.Write(ex);
            Balloon(Strings.ErrorTitle, ex.Message, error: true);
            return 0;
        }
        return Win32.DefWindowProcW(hwnd, msg, wp, lp);
    }

    private static bool Handle(nint hwnd, uint msg, nint wp, nint lp)
    {
        switch (msg)
        {
            case Win32.WM_HOTKEY when wp == RegionId: CaptureRegion(); return true;
            case Win32.WM_HOTKEY when wp == ScreenId: CaptureScreen(s_settings.IncludeTaskbar); return true;
            case Win32.WM_HOTKEY when wp == RecordId: RecordingControl.Toggle(); return true;
            case Win32.WM_HOTKEY when wp == PauseId: RecordingControl.TogglePause(); return true;
            case Win32.WM_TIMER when (nuint)wp == RecordTimer:
                Win32.KillTimer(hwnd, RecordTimer);
                RecordingControl.Toggle();
                return true;
            case Win32.WM_TIMER when (nuint)wp == TrayTimer:
                Win32.KillTimer(hwnd, TrayTimer);
                AddTrayIcon();
                if (s_takenUnreported) ReportTaken();
                return true;
            case Win32.WM_TIMER when (nuint)wp != RecordingControl.WatchTimer:
                Win32.KillTimer(hwnd, (nuint)wp);
                if ((nuint)wp is RegionTimer or LaterTimer) CaptureRegion(); else CaptureScreen(taskbar: (nuint)wp == ScreenTimer);
                return true;
            case ShowStartMessage: ShowStart(); return true;
            case SavedMessage: ReportSaved(); return true;
            case TrayMessage: OnTray((uint)(lp & 0xFFFF)); return true;
            case Win32.WM_ENDSESSION when wp != 0: s_settings.Save(); return true;
            case Win32.WM_CLOSE: Win32.DestroyWindow(hwnd); return true;
            case Win32.WM_DESTROY:
                Win32.PostQuitMessage(0); // first: whatever fails below, the process must not stay behind without a window
                Win32.SetWindowTextW(hwnd, SingleInstance.Closing);
                RecordingControl.Shutdown();
                SuspendHotkeys();
                PrintScreenHook.Stop();
                RemoveTrayIcon();
                s_settings.Save();
                return true;
        }
        if (RecordingControl.Handle(msg, wp, lp)) return true;
        // Explorer restarted and forgot every tray icon.
        if (msg == s_taskbarCreated && msg != 0) { AddTrayIcon(); return true; }
        return false;
    }

    // ---- capture

    private static void CaptureRegion()
    {
        if (OverlayWindow.IsOpen) return;
        Win32.KillTimer(s_hwnd, LaterTimer);
        CountdownWindow.Close();
        OverlayWindow.Open(s_settings, SaveInBackground);
    }

    /// <summary>
    /// For what disappears when a shortcut is pressed, such as an open menu. The countdown is shown in the middle of
    /// the monitor with the mouse, and clicks go through it.
    /// </summary>
    private static void CaptureLater()
    {
        Win32.GetCursorPos(out var mouse);
        var (monitor, _, scale) = ScreenCapture.MonitorAt(RectI.Spanning(mouse, mouse));
        long now = RecordingClock.Now;
        CountdownWindow.Show(monitor, monitor, scale, now, now + LaterSeconds * RecordingClock.Second);
        Win32.SetTimer(s_hwnd, LaterTimer, LaterSeconds * 1000, 0);
    }

    /// <summary>To a file and to the clipboard, so that it can be pasted at once.</summary>
    private static void CaptureScreen(bool taskbar)
    {
        if (OverlayWindow.IsOpen) return;
        Trace.Start("capture screen");
        var screen = ScreenCapture.VirtualScreen();
        using var image = ScreenCapture.Capture(screen, s_settings.CaptureCursor);
        var area = taskbar ? image.Bounds : ScreenCapture.RemoveTaskbars(image, screen);
        Trace.Mark("captured");
        var stamp = new Stamp(s_settings.ImageStamp) { Time = DateTime.Now };
        stamp.Fit(area, ScreenCapture.MonitorAt(area.Offset(screen.L, screen.T)).Scale);
        using var stamped = stamp.On(image);
        bool copied = ImageExport.CopyToClipboard(s_hwnd, image, area);
        Trace.Mark("copied");
        SaveInBackground(new PixelCopy(image, area), ImageExport.NewFilePath(s_settings.SaveFolder, s_settings.Format, DateTime.Now), s_settings.Format, copied);
    }

    private static void SaveInBackground(PixelCopy pixels, string path, ImageFormat format) => SaveInBackground(pixels, path, format, copied: null);

    /// <param name="copied">Whether the picture is on the clipboard too, or null if it was not meant to be.</param>
    private static void SaveInBackground(PixelCopy pixels, string path, ImageFormat format, bool? copied)
    {
        int quality = s_settings.JpegQuality;
        // A foreground thread: exiting right after a capture must not lose the picture.
        new Thread(() =>
        {
            string? error = null;
            try { using (pixels) ImageExport.Save(pixels, path, format, quality); }
            catch (Exception ex)
            {
                ErrorLog.Write(ex);
                error = ex.Message;
            }
            s_saved.Enqueue((path, error, copied));
            Win32.PostMessageW(s_hwnd, SavedMessage, 0, 0);
        }, 256 * 1024).Start();
    }

    private static void ReportSaved()
    {
        Trace.Mark("saved");
        Trace.Flush();
        while (s_saved.TryDequeue(out var result))
        {
            if (result.Error != null) Balloon(Strings.SaveFailedTitle, $"{result.Path}\n{result.Error}", error: true);
            else if (result.Copied == false || s_settings.NotifyAfterSave)
            {
                if (result.Copied == false) Balloon(Strings.SavedTitle, Strings.ClipboardBusy, error: true);
                else Balloon(result.Copied == true ? Strings.SavedAndCopiedTitle : Strings.SavedTitle, Strings.SavedText(result.Path));
                s_balloonFile = result.Path;
            }
        }
        TrimMemory();
    }

    // ---- hotkeys

    /// <param name="report">Whether to tell the user about shortcuts that another app has taken.</param>
    private static bool RegisterHotkeys(bool report = true)
    {
        SuspendHotkeys();
        (int Id, Hotkey Key)[] keys = [(RegionId, s_settings.RegionHotkey), (ScreenId, s_settings.ScreenHotkey), (RecordId, s_settings.RecordHotkey)];
        if (!Array.Exists(keys, k => k.Key.IsPlainPrintScreen)) PrintScreenHook.Stop();
        s_takenUnreported = false;
        s_taken = string.Join(", ", keys.Where(k => !Register(k.Id, k.Key)).Select(k => k.Key));
        UpdatePauseHotkey();
        if (s_taken == "") return true;
        if (!report || SettingsWindow.IsOpen) return false; // the settings report it once they close
        ReportTaken();
        return false;
    }

    private static void ReportTaken()
    {
        // While Windows starts there may be no icon yet for the notification to come from.
        s_takenUnreported = !Balloon(Strings.ShortcutTakenTitle(s_taken), Strings.ShortcutTakenText, error: true);
        s_balloonOpensSettings = true;
    }

    /// <summary>Returns false when Windows refuses the key, which another app has taken. A key that is not set is fine.</summary>
    private static bool Register(int id, Hotkey key)
    {
        const uint noRepeat = 0x4000;
        if (!key.IsSet) return true;
        bool ok = key.IsPlainPrintScreen
            ? PrintScreenHook.Start(s_hwnd, Win32.WM_HOTKEY, id)
            : Win32.RegisterHotKey(s_hwnd, id, (uint)key.Modifiers | noRepeat, (uint)key.Key) != 0;
        Trace.Flush($"hotkey {key}: {(ok ? "registered" : $"error {Marshal.GetLastPInvokeError()}")}");
        return ok;
    }

    /// <summary>
    /// The pause shortcut belongs to other apps while nothing is recorded. If one of them keeps it, the bar and the
    /// tray menu still pause; a message about it would only end up in the video.
    /// </summary>
    private static void UpdatePauseHotkey()
    {
        Win32.UnregisterHotKey(s_hwnd, PauseId);
        if (RecordingControl.CanPause) Register(PauseId, s_settings.PauseHotkey);
    }

    /// <summary>Lets any shortcut, including the current ones, be typed into a box of the settings window.</summary>
    public static void RecordHotkeysIn(nint box)
    {
        SuspendHotkeys();
        PrintScreenHook.Start(box, Win32.WM_KEYUP, Win32.VK_SNAPSHOT);
    }

    private static void SuspendHotkeys()
    {
        Win32.UnregisterHotKey(s_hwnd, RegionId);
        Win32.UnregisterHotKey(s_hwnd, ScreenId);
        Win32.UnregisterHotKey(s_hwnd, RecordId);
        Win32.UnregisterHotKey(s_hwnd, PauseId);
    }

    public static void OpenSettings(SettingsPage page = SettingsPage.Pictures)
    {
        if (!OverlayWindow.IsOpen) SettingsWindow.Open(s_settings, onClosed: ResumeHotkeys, page);
    }

    public static void ResumeHotkeys() => RegisterHotkeys();

    // ---- tray

    private static NotifyIconData TrayData(uint flags) => new()
    {
        Size = sizeof(NotifyIconData), Hwnd = s_hwnd, Id = 1, Flags = flags, CallbackMessage = TrayMessage,
        Icon = RecordingControl.IsRecording ? RecordingIcon() : s_icon,
    };

    private static void SetText(char* target, int capacity, string text)
    {
        if (text.Length >= capacity) text = text[..(capacity - 2)] + "…";
        text.CopyTo(new Span<char>(target, capacity));
        target[text.Length] = '\0';
    }

    /// <summary>Does no harm if the icon is there already. While Windows starts, the taskbar can be too busy to take it.</summary>
    private static void AddTrayIcon()
    {
        var data = TrayData(1 | 2 | 4);
        SetText(data.Tip, 128, $"SnapLite – {Tip()}");
        if (Win32.Shell_NotifyIconW(1, &data) == 0 && Win32.Shell_NotifyIconW(0, &data) == 0) Win32.SetTimer(s_hwnd, TrayTimer, 2000, 0);
    }

    private static string Tip() => RecordingControl.IsPaused ? Strings.TrayTipPaused
        : RecordingControl.IsRecording ? Strings.TrayTipRecording : Strings.TrayTip(s_settings.RegionHotkey.ToString());

    private static void OnRecordingChanged()
    {
        var data = TrayData(2 | 4);
        SetText(data.Tip, 128, $"SnapLite – {Tip()}");
        Win32.Shell_NotifyIconW(1, &data);
        if (!SettingsWindow.IsOpen) UpdatePauseHotkey(); // a box there may be waiting for this very key
    }

    /// <summary>A red dot, the usual sign of a recording; drawn once, the first time it is needed.</summary>
    private static nint RecordingIcon()
    {
        if (s_recordingIcon != 0) return s_recordingIcon;
        int size = Win32.GetSystemMetrics(49);
        var bi = new BitmapInfoHeader { Size = sizeof(BitmapInfoHeader), Width = size, Height = -size, Planes = 1, BitCount = 32 };
        nint color = Win32.CreateDIBSection(0, &bi, 0, out nint bits, 0, 0);
        if (color == 0) return s_icon;
        RecordingDot.Draw(new Span<uint>((void*)bits, size * size), size);
        nint mask = Win32.CreateBitmap(size, size, 1, 1, null);
        s_recordingIcon = Win32.CreateIconIndirect(new IconInfo { IsIcon = 1, Mask = mask, Color = color });
        Win32.DeleteObject(mask);
        Win32.DeleteObject(color);
        return s_recordingIcon != 0 ? s_recordingIcon : s_icon;
    }

    private static void RemoveTrayIcon()
    {
        var data = TrayData(0);
        Win32.Shell_NotifyIconW(2, &data);
    }

    /// <summary>Returns whether the taskbar took it.</summary>
    private static bool Balloon(string title, string text, bool error = false)
    {
        s_balloonFile = null;
        s_balloonOpensSettings = false;
        var data = TrayData(0x10);
        SetText(data.InfoTitle, 64, title);
        SetText(data.Info, 256, text);
        data.InfoFlags = (error ? 2u : 1u) | 0x10; // no sound
        return Win32.Shell_NotifyIconW(1, &data) != 0;
    }

    private static void OnTray(uint msg)
    {
        const uint balloonClicked = 0x405;
        if (msg == Win32.WM_LBUTTONUP)
        {
            if (RecordingControl.IsRecording) RecordingControl.Toggle();
            else CaptureRegion();
        }
        else if (msg == Win32.WM_RBUTTONUP) ShowMenu();
        else if (msg == balloonClicked)
        {
            if (s_balloonOpensSettings) OpenSettings(SettingsPage.Shortcuts);
            else if (s_balloonFile is { } file && File.Exists(file)) Explorer.ShowFile(file);
        }
    }

    private static void ShowMenu()
    {
        if (OverlayWindow.IsOpen) return;
        Command command;
        using (var menu = new PopupMenu())
        {
            string Shortcut(Hotkey key, bool used = true) => used && key.IsSet ? $"\t{key}" : "";
            void Item(Command id, string text, Glyph? icon = null) => menu.Add((int)id, text, icon);
            Item(Command.Region, Strings.CaptureRegion + Shortcut(s_settings.RegionHotkey), Glyph.Region);
            Item(Command.Later, Strings.CaptureLater(LaterSeconds), Glyph.Timer);
            Item(Command.Screen, Strings.CaptureScreen + Shortcut(s_settings.ScreenHotkey, s_settings.IncludeTaskbar), Glyph.Screen);
            Item(Command.ScreenNoTaskbar, Strings.CaptureScreenNoTaskbar + Shortcut(s_settings.ScreenHotkey, !s_settings.IncludeTaskbar), Glyph.ScreenNoTaskbar);
            menu.AddSeparator();
            bool recording = RecordingControl.IsRecording;
            Item(Command.Record, (recording ? Strings.StopRecording : Strings.RecordScreen) + Shortcut(s_settings.RecordHotkey), recording ? Glyph.Stop : Glyph.Record);
            if (RecordingControl.CanPause)
                Item(Command.Pause, (RecordingControl.IsPaused ? Strings.ResumeRecording : Strings.PauseRecording) + Shortcut(s_settings.PauseHotkey), RecordingControl.IsPaused ? Glyph.Play : Glyph.Pause);
            menu.AddSeparator();
            Item(Command.OpenFolder, Strings.OpenFolder, Glyph.Image);
            Item(Command.OpenVideoFolder, Strings.OpenVideoFolder, Glyph.Video);
            Item(Command.Settings, Strings.SettingsMenu, Glyph.Sliders);
            Item(Command.About, Strings.About, Glyph.Info);
            menu.AddSeparator();
            Item(Command.Exit, Strings.Exit, Glyph.Exit);
            menu.SetDefault((int)Command.Region);
            command = (Command)menu.Show(s_hwnd);
        }

        switch (command)
        {
            // Give the menu time to fade out, or it would be in the picture.
            case Command.Region: Win32.SetTimer(s_hwnd, RegionTimer, 250, 0); break;
            case Command.Later: CaptureLater(); break;
            case Command.Screen: Win32.SetTimer(s_hwnd, ScreenTimer, 250, 0); break;
            case Command.ScreenNoTaskbar: Win32.SetTimer(s_hwnd, NoTaskbarTimer, 250, 0); break;
            case Command.Record when RecordingControl.IsRecording: RecordingControl.Toggle(); break;
            case Command.Record: Win32.SetTimer(s_hwnd, RecordTimer, 250, 0); break;
            case Command.Pause: RecordingControl.TogglePause(); break;
            case Command.OpenFolder: Explorer.OpenFolder(s_settings.SaveFolder); break;
            case Command.OpenVideoFolder: Explorer.OpenFolder(s_settings.VideoFolder); break;
            case Command.Settings: OpenSettings(); break;
            case Command.About: OpenSettings(SettingsPage.About); break;
            case Command.Exit: Win32.DestroyWindow(s_hwnd); break;
        }
    }

    public static void OnSettingsSaved()
    {
        RemoveTrayIcon();
        AddTrayIcon();
    }
}
