using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Overlay;

namespace SnapLite.App;

/// <summary>Hidden window that owns the tray icon, the global hotkeys and background saves.</summary>
internal static unsafe class MainWindow
{
    public const string ClassName = "SnapLite.Main";
    public const uint ShowSettingsMessage = Win32.WM_APP + 1;
    private const uint TrayMessage = Win32.WM_APP + 2, SavedMessage = Win32.WM_APP + 3;
    private const int RegionId = 1, ScreenId = 2;
    private const nuint RegionTimer = 1, ScreenTimer = 2, NoTaskbarTimer = 3;
    private enum Command { Region = 1, Screen, ScreenNoTaskbar, OpenFolder, Settings, About, Exit }

    private static readonly ConcurrentQueue<(string Path, string? Error)> s_saved = new();
    private static Settings s_settings = new();
    private static nint s_hwnd, s_icon;
    private static uint s_taskbarCreated;
    private static string? s_balloonFile;
    private static bool s_balloonOpensSettings;

    public static void Create(Settings settings, bool firstRun)
    {
        s_settings = settings;
        s_icon = Win32.LoadAppIcon(Win32.GetSystemMetrics(49));
        s_taskbarCreated = Win32.RegisterWindowMessageW("TaskbarCreated");
        Win32.RegisterClass(ClassName, &WndProc, icon: Win32.LoadAppIcon(32));
        s_hwnd = Win32.CreateWindowExW(0, ClassName, "SnapLite", Win32.WS_POPUP, 0, 0, 0, 0, 0, 0, Win32.GetModuleHandleW(0), 0);
        AddTrayIcon();
        bool ok = RegisterHotkeys();
        if (firstRun && ok) Balloon(Strings.ReadyTitle, Strings.ReadyText(settings.RegionHotkey.ToString()));
    }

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
            case Win32.WM_TIMER:
                Win32.KillTimer(hwnd, (nuint)wp);
                if ((nuint)wp == RegionTimer) CaptureRegion(); else CaptureScreen(taskbar: (nuint)wp == ScreenTimer);
                return true;
            case ShowSettingsMessage: OpenSettings(); return true;
            case SavedMessage: ReportSaved(); return true;
            case TrayMessage: OnTray((uint)(lp & 0xFFFF)); return true;
            case Win32.WM_ENDSESSION when wp != 0: s_settings.Save(); return true;
            case Win32.WM_CLOSE: Win32.DestroyWindow(hwnd); return true;
            case Win32.WM_DESTROY:
                SuspendHotkeys();
                PrintScreenHook.Stop();
                RemoveTrayIcon();
                s_settings.Save();
                Win32.PostQuitMessage(0);
                return true;
        }
        // Explorer restarted and forgot every tray icon.
        if (msg == s_taskbarCreated && msg != 0) { AddTrayIcon(); return true; }
        return false;
    }

    // ---- capture

    private static void CaptureRegion()
    {
        if (OverlayWindow.IsOpen) return;
        OverlayWindow.Open(s_settings, SaveInBackground);
    }

    private static void CaptureScreen(bool taskbar)
    {
        if (OverlayWindow.IsOpen) return;
        Trace.Start("capture screen");
        PixelCopy pixels;
        var screen = ScreenCapture.VirtualScreen();
        using (var image = ScreenCapture.Capture(screen, s_settings.CaptureCursor))
            pixels = new PixelCopy(image, taskbar ? image.Bounds : ScreenCapture.RemoveTaskbars(image, screen));
        Trace.Mark("captured");
        SaveInBackground(pixels, ImageExport.NewFilePath(s_settings.SaveFolder, s_settings.Format, DateTime.Now), s_settings.Format);
    }

    private static void SaveInBackground(PixelCopy pixels, string path, ImageFormat format)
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
            s_saved.Enqueue((path, error));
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
            else if (s_settings.NotifyAfterSave)
            {
                Balloon(Strings.SavedTitle, Strings.SavedText(result.Path));
                s_balloonFile = result.Path;
            }
        }
        Win32.SetProcessWorkingSetSize(Win32.GetCurrentProcess(), -1, -1);
    }

    // ---- hotkeys

    private static bool RegisterHotkeys()
    {
        SuspendHotkeys();
        if (!s_settings.RegionHotkey.IsPlainPrintScreen && !s_settings.ScreenHotkey.IsPlainPrintScreen) PrintScreenHook.Stop();
        string failed = "";
        void Register(int id, Hotkey key)
        {
            const uint noRepeat = 0x4000;
            if (!key.IsSet) return;
            bool ok = key.IsPlainPrintScreen
                ? PrintScreenHook.Start(s_hwnd, Win32.WM_HOTKEY, id)
                : Win32.RegisterHotKey(s_hwnd, id, (uint)key.Modifiers | noRepeat, (uint)key.Key) != 0;
            Trace.Flush($"hotkey {key}: {(ok ? "registered" : $"error {Marshal.GetLastPInvokeError()}")}");
            if (!ok) failed += (failed == "" ? "" : ", ") + key;
        }
        Register(RegionId, s_settings.RegionHotkey);
        Register(ScreenId, s_settings.ScreenHotkey);
        if (failed == "") return true;
        if (SettingsWindow.IsOpen) return false; // reported once the window closes
        Balloon(Strings.ShortcutTakenTitle(failed), Strings.ShortcutTakenText, error: true);
        s_balloonOpensSettings = true;
        return false;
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
    }

    private static void OpenSettings()
    {
        if (!OverlayWindow.IsOpen) SettingsWindow.Open(s_settings, onClosed: ResumeHotkeys);
    }

    public static void ResumeHotkeys() => RegisterHotkeys();

    // ---- tray

    private static NotifyIconData TrayData(uint flags) => new()
    {
        Size = sizeof(NotifyIconData), Hwnd = s_hwnd, Id = 1, Flags = flags, CallbackMessage = TrayMessage, Icon = s_icon,
    };

    private static void SetText(char* target, int capacity, string text)
    {
        if (text.Length >= capacity) text = text[..(capacity - 2)] + "…";
        text.CopyTo(new Span<char>(target, capacity));
        target[text.Length] = '\0';
    }

    private static void AddTrayIcon()
    {
        var data = TrayData(1 | 2 | 4);
        SetText(data.Tip, 128, $"SnapLite – {Strings.TrayTip(s_settings.RegionHotkey.ToString())}");
        Win32.Shell_NotifyIconW(0, &data);
    }

    private static void RemoveTrayIcon()
    {
        var data = TrayData(0);
        Win32.Shell_NotifyIconW(2, &data);
    }

    private static void Balloon(string title, string text, bool error = false)
    {
        s_balloonFile = null;
        s_balloonOpensSettings = false;
        var data = TrayData(0x10);
        SetText(data.InfoTitle, 64, title);
        SetText(data.Info, 256, text);
        data.InfoFlags = (error ? 2u : 1u) | 0x10; // no sound
        Win32.Shell_NotifyIconW(1, &data);
    }

    private static void OnTray(uint msg)
    {
        const uint balloonClicked = 0x405;
        if (msg == Win32.WM_LBUTTONUP) CaptureRegion();
        else if (msg == Win32.WM_RBUTTONUP) ShowMenu();
        else if (msg == balloonClicked)
        {
            if (s_balloonOpensSettings) OpenSettings();
            else if (s_balloonFile is { } file && File.Exists(file)) Win32.ShellExecuteW(0, null, "explorer.exe", $"/select,\"{file}\"", null, 1);
        }
    }

    private static void ShowMenu()
    {
        if (OverlayWindow.IsOpen) return;
        nint menu = Win32.CreatePopupMenu();
        void Item(Command id, string text) => Win32.AppendMenuW(menu, 0, (nint)id, text);
        void Separator() => Win32.AppendMenuW(menu, 0x800, 0, null);
        Item(Command.Region, $"{Strings.CaptureRegion}\t{s_settings.RegionHotkey}");
        Item(Command.Screen, Strings.SaveScreen + ShortcutIf(s_settings.IncludeTaskbar));
        Item(Command.ScreenNoTaskbar, Strings.SaveScreenNoTaskbar + ShortcutIf(!s_settings.IncludeTaskbar));
        string ShortcutIf(bool used) => used ? $"\t{s_settings.ScreenHotkey}" : "";
        Separator();
        Item(Command.OpenFolder, Strings.OpenFolder);
        Item(Command.Settings, Strings.SettingsMenu);
        Item(Command.About, Strings.About);
        Separator();
        Item(Command.Exit, Strings.Exit);
        Win32.SetMenuDefaultItem(menu, (uint)Command.Region, 0);

        Win32.GetCursorPos(out var p);
        Win32.SetForegroundWindow(s_hwnd); // otherwise the menu does not close when clicking elsewhere
        var command = (Command)Win32.TrackPopupMenuEx(menu, 0x100 | 0x2, p.X, p.Y, s_hwnd, 0);
        Win32.DestroyMenu(menu);

        switch (command)
        {
            // Give the menu time to fade out, or it would be in the picture.
            case Command.Region: Win32.SetTimer(s_hwnd, RegionTimer, 250, 0); break;
            case Command.Screen: Win32.SetTimer(s_hwnd, ScreenTimer, 250, 0); break;
            case Command.ScreenNoTaskbar: Win32.SetTimer(s_hwnd, NoTaskbarTimer, 250, 0); break;
            case Command.OpenFolder:
                Directory.CreateDirectory(s_settings.SaveFolder);
                Win32.ShellExecuteW(0, null, s_settings.SaveFolder, null, null, 1);
                break;
            case Command.Settings: OpenSettings(); break;
            case Command.About:
                string version = typeof(MainWindow).Assembly.GetName().Version!.ToString(3);
                Win32.MessageBoxW(0, Strings.AboutText(version), Strings.AboutTitle, 0x40);
                break;
            case Command.Exit: Win32.DestroyWindow(s_hwnd); break;
        }
    }

    public static void OnSettingsSaved()
    {
        RemoveTrayIcon();
        AddTrayIcon();
    }
}
