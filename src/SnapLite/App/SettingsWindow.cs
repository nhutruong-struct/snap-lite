using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Recording;

namespace SnapLite.App;

internal enum SettingsPage { Pictures, Recording, Shortcuts, General, About }

/// <summary>
/// The settings: a list of pages on the left, one page at a time on the right. Everything that can be operated is a
/// standard Windows control, so the keyboard and screen readers work as everywhere; only their looks are drawn here.
/// The start window, which tells that SnapLite runs and where to find it, is one more page, shown alone in a window of
/// its own. At most one of the two is open.
/// </summary>
internal static unsafe partial class SettingsWindow
{
    private const string ClassName = "SnapLite.Settings";
    private const uint Style = Win32.WS_POPUP | Win32.WS_CAPTION | Win32.WS_SYSMENU | Win32.WS_CLIPCHILDREN;
    private const int Ok = 1, Cancel = 2, Always = -1;
    private enum Id { Region = 100, Screen, Folder, Browse, Png, Jpg, Quality, Ask, Cursor, Notify, AutoStart, Vietnamese, English, Japanese, Taskbar, Record, Pause,
        VideoFolder, BrowseVideos, Fps30, Fps60, SystemSound, Microphone, Pointer, ClickSound, ShowVideo, Mp4, Gif, ClickMark, Magnifier, Website, Releases,
        ShowStart, ShowFile, Customize, ChangeShortcut,
        Countdown = 200, // and one for each of RecordingSetup.Countdowns
        Theme = 210,     // and one for each ThemeChoice
        Nav = 220,       // and one for each SettingsPage
        ImageStamp = 230, VideoStamp = 240 } // and one for each StampPlace

    private static readonly Dictionary<nint, Hotkey> s_hotkeys = [];
    private static nint s_hwnd, s_editProc;
    private static uint s_dpi = 96;
    private static int s_page, s_buttonsTop;
    /// <summary>The shortcuts that another app has taken, or an empty text.</summary>
    private static string s_taken = "";
    private static bool s_registered;
    private static Settings s_settings = new();
    private static RecordingSetup s_shownSetup;
    private static Action? s_onClosed;

    private const int StartPage = (int)SettingsPage.About + 1;
    private const uint RebuildMessage = Win32.WM_APP + 1;
    private static bool IsStart => s_page == StartPage;

    /// <summary>Whether the settings are open. The start window does not count: it changes no shortcuts.</summary>
    public static bool IsOpen => s_hwnd != 0 && !IsStart;

    public static bool HandleDialogMessage(in Msg msg)
    {
        if (s_hwnd == 0) return false;
        // Enter that is still held down, from opening the exe or from a button here, is no answer to the window that just appeared.
        if (msg.Message == Win32.WM_KEYDOWN && msg.WParam == Win32.VK_RETURN && (msg.LParam & 0x40000000) != 0 && (msg.Hwnd == s_hwnd || Win32.IsChild(s_hwnd, msg.Hwnd) != 0)) return true;
        return Win32.IsDialogMessageW(s_hwnd, msg) != 0;
    }

    public static void Open(Settings settings, Action onClosed, SettingsPage page = SettingsPage.Pictures)
    {
        if (IsOpen)
        {
            Win32.BringToFront(s_hwnd);
            if (page != SettingsPage.Pictures) ShowPage((int)page);
            return;
        }
        CloseStart();
        (s_settings, s_onClosed, s_page) = (settings, onClosed, (int)page);
        Create(Strings.SettingsTitle);
        Win32.SetFocus(Item(Id.Nav + s_page));
    }

    /// <summary>Tells that SnapLite runs, what to press and where to find it. Settings that are open come to the front instead.</summary>
    /// <param name="taken">The shortcuts that another app has taken, or an empty text.</param>
    public static void OpenStart(Settings settings, string taken, Action onClosed)
    {
        s_taken = taken;
        if (s_hwnd != 0)
        {
            if (IsStart) Rebuild();
            Win32.BringToFront(s_hwnd);
            if (IsStart) Win32.SetFocus(Win32.GetDlgItem(s_hwnd, Ok));
            return;
        }
        (s_settings, s_onClosed, s_page) = (settings, onClosed, StartPage);
        Create("SnapLite");
        Win32.SetFocus(Win32.GetDlgItem(s_hwnd, Ok));
    }

    /// <param name="atOnce">Without fading out, so that it is not in a picture taken right after.</param>
    public static void CloseStart(bool atOnce = false)
    {
        if (s_hwnd == 0 || !IsStart) return;
        const uint noTransitions = 3; // DWMWA_TRANSITIONS_FORCEDISABLED
        int on = 1;
        if (atOnce) Win32.DwmSetWindowAttribute(s_hwnd, noTransitions, &on, sizeof(int));
        Win32.DestroyWindow(s_hwnd);
    }

    private static void Create(string title)
    {
        if (!s_registered)
        {
            Win32.InitCommonControlsEx(8 | 0xFFL << 32);
            Win32.RegisterClass(ClassName, &WndProc, icon: Win32.LoadAppIcon(32));
            s_registered = true;
        }

        // Created on the monitor under the mouse, then sized for that monitor's scale.
        Win32.GetCursorPos(out var mouse);
        var work = ScreenCapture.MonitorAt(mouse).Work;
        s_hwnd = Win32.CreateWindowExW(0, ClassName, title, Style, work.L, work.T, 100, 100, 0, 0, Win32.GetModuleHandleW(0), 0);
        ApplyTheme();
        CreateControls();
        uint dpi = Win32.GetDpiForWindow(s_hwnd);
        var frame = Frame(dpi);
        int x = (work.L + work.R - frame.Width) / 2, y = Math.Max(work.T, (work.T + work.B - frame.Height) / 2);
        Win32.SetWindowPos(s_hwnd, 0, x, y, frame.Width, frame.Height, Win32.SWP_NOZORDER);
        ApplyDpi(dpi);
        ShowPage(s_page);
        Win32.SendMessageW(s_hwnd, 0x127, 1 | 1 << 16, 0); // no focus frame until the keyboard is used
        Win32.ShowWindow(s_hwnd, Win32.SW_SHOW);
        Win32.BringToFront(s_hwnd);
    }

    /// <summary>The size of the window with its title bar.</summary>
    private static RectI Frame(uint dpi)
    {
        var frame = new RectI(0, 0, Scale(Width, dpi), Scale(Height, dpi));
        Win32.AdjustWindowRectExForDpi(ref frame, Style, 0, 0, dpi);
        return frame;
    }

    /// <summary>Makes the controls anew: in another language, or in the start window with other shortcuts. What was entered in the settings stays.</summary>
    private static void Rebuild()
    {
        int focus = Win32.GetDlgCtrlID(Win32.GetFocus());
        bool frameHidden = (Win32.SendMessageW(s_hwnd, QueryUiState, 0, 0) & 1) != 0;
        var entered = s_controls.ConvertAll(c => (Text: Win32.GetText(c.Hwnd), Check: Win32.SendMessageW(c.Hwnd, GetCheck, 0, 0), Key: s_hotkeys.GetValueOrDefault(c.Hwnd)));
        var shownSetup = s_shownSetup;
        foreach (var c in s_controls) Win32.DestroyWindow(c.Hwnd);
        CreateControls();
        if (!IsStart)
        {
            Win32.SetWindowTextW(s_hwnd, Strings.SettingsTitle);
            for (int i = 0; i < s_controls.Count; i++) // the same ones in every language
            {
                nint hwnd = s_controls[i].Hwnd;
                if (s_controls[i].Kind is Kind.Switch or Kind.Segment) Win32.SendMessageW(hwnd, SetCheck, entered[i].Check, 0);
                if (s_controls[i].Kind == Kind.Field) Win32.SetWindowTextW(hwnd, entered[i].Text);
                if (s_hotkeys.ContainsKey(hwnd)) s_hotkeys[hwnd] = entered[i].Key;
            }
            s_shownSetup = shownSetup;
            EnableForFormat();
        }
        var frame = Frame(s_dpi);
        Win32.SetWindowPos(s_hwnd, 0, 0, 0, frame.Width, frame.Height, Win32.SWP_NOMOVE | Win32.SWP_NOZORDER | Win32.SWP_NOACTIVATE);
        ApplyDpi(s_dpi);
        ShowPage(s_page);
        Win32.SendMessageW(s_hwnd, UpdateUiState, (frameHidden ? 1 : 2) | 1 << 16, 0); // new controls do not know whether the keyboard is used
        nint again = focus != 0 ? Win32.GetDlgItem(s_hwnd, focus) : 0; // texts have the number 0
        Win32.SetFocus(again != 0 ? again : Win32.GetDlgItem(s_hwnd, Ok));
    }

    private static void ShowPage(int page)
    {
        s_page = page;
        for (int i = 0; i <= (int)SettingsPage.About; i++) Win32.SendMessageW(Item(Id.Nav + i), SetCheck, i == page ? 1 : 0, 0);
        foreach (var c in s_controls) if (c.Page != Always) Win32.ShowWindow(c.Hwnd, c.Page == page ? Win32.SW_SHOWNA : Win32.SW_HIDE);
        Repaint(new RectI(0, 0, Width, Height));
    }

    // ---- behaviour

    private const uint GetCheck = 0xF0, SetCheck = 0xF1, UpdateUiState = 0x128, QueryUiState = 0x129;

    private static nint Item(Id id)
    {
        foreach (var c in s_controls) if (Win32.GetDlgCtrlID(c.Hwnd) == (int)id) return c.Hwnd;
        return 0;
    }

    private static bool IsChecked(Id id) => Win32.SendMessageW(Item(id), GetCheck, 0, 0) == 1;

    private static StampPlace ChosenPlace(Id id)
    {
        for (int i = 1; i <= (int)StampPlace.BottomRight; i++) if (IsChecked(id + i)) return (StampPlace)i;
        return StampPlace.None;
    }

    private static ThemeChoice ChosenTheme() => IsChecked(Id.Theme + 1) ? ThemeChoice.Light : IsChecked(Id.Theme + 2) ? ThemeChoice.Dark : ThemeChoice.System;
    private static Language ChosenLanguage() => IsChecked(Id.English) ? Language.English : IsChecked(Id.Japanese) ? Language.Japanese : Language.Vietnamese;

    /// <summary>A GIF has no sound and a frame rate of its own.</summary>
    private static void EnableForFormat()
    {
        int video = IsChecked(Id.Gif) ? 0 : 1;
        foreach (var id in (ReadOnlySpan<Id>)[Id.Fps30, Id.Fps60, Id.SystemSound, Id.Microphone, Id.ClickSound]) Win32.EnableWindow(Item(id), video);
    }

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        try
        {
            switch (msg)
            {
                case Win32.WM_COMMAND:
                    if (Win32.HiWord(wp) is 0x100 or 0x200) RepaintField(lp); // an edit box gained or lost the focus
                    else if (Win32.HiWord(wp) == 0) OnCommand((int)(wp & 0xFFFF));
                    return 0;
                case Win32.WM_NOTIFY:
                    const int customDraw = -12, skipDefault = 4;
                    if (((NotifyHeader*)lp)->Code == customDraw && DrawControl(*(CustomDraw*)lp)) return skipDefault;
                    break;
                case Win32.WM_ERASEBKGND: return 1;
                case Win32.WM_PAINT: Paint(hwnd); return 0;
                case Win32.WM_CTLCOLORSTATIC or Win32.WM_CTLCOLOREDIT or Win32.WM_CTLCOLORBTN: return Background(wp, lp);
                case Win32.WM_LBUTTONDOWN:
                    if (FieldAt(Win32.PointFrom(lp)) is { } field) Win32.SetFocus(field.Hwnd); // clicked beside the text
                    return 0;
                case Win32.WM_SETTINGCHANGE: ApplyTheme(); break;
                case Win32.WM_DPICHANGED:
                    var r = *(RectI*)lp;
                    Win32.SetWindowPos(hwnd, 0, r.L, r.T, r.Width, r.Height, Win32.SWP_NOZORDER | Win32.SWP_NOACTIVATE);
                    ApplyDpi((uint)(wp & 0xFFFF));
                    return 0;
                case RebuildMessage: Rebuild(); return 0;
                case Win32.WM_CLOSE: Win32.DestroyWindow(hwnd); return 0;
                case Win32.WM_DESTROY:
                    s_hwnd = 0;
                    // Shown, but perhaps not saved.
                    Strings.Language = s_settings.Language;
                    if (Appearance.Choice != s_settings.Theme)
                    {
                        Appearance.Choice = s_settings.Theme;
                        Appearance.ApplyToMenus();
                    }
                    s_onClosed?.Invoke();
                    return 0;
            }
        }
        catch (Exception ex)
        {
            ErrorLog.Write(ex);
            Win32.MessageBoxW(hwnd, ex.Message, "SnapLite", Win32.MB_ICONERROR);
            return 0;
        }
        return Win32.DefWindowProcW(hwnd, msg, wp, lp);
    }

    /// <summary>What is chosen in the start window counts at once: there is nothing to save or cancel.</summary>
    private static void OnStartCommand(int id)
    {
        switch (id)
        {
            case Ok: MainWindow.TryCapture(); break;
            case Cancel: Win32.DestroyWindow(s_hwnd); break;
            case (int)Id.Customize: MainWindow.OpenSettings(); break;
            case (int)Id.ChangeShortcut: MainWindow.OpenSettings(SettingsPage.Shortcuts); break;
            case (int)Id.ShowFile when Environment.ProcessPath is { } exe: Explorer.ShowFile(exe); break;
            case (int)Id.AutoStart: AutoStart.Enabled = IsChecked(Id.AutoStart); break;
            case (int)Id.ShowStart:
                s_settings.ShowStartWindow = IsChecked(Id.ShowStart);
                s_settings.TrySave();
                break;
            case (int)Id.Vietnamese or (int)Id.English or (int)Id.Japanese:
                var language = Array.Find(Languages, l => l.Id == (Id)id).Language;
                if (language == s_settings.Language) break;
                s_settings.Language = language;
                s_settings.TrySave();
                Speak(language);
                MainWindow.OnSettingsSaved();
                break;
        }
    }

    /// <summary>Changes the language of the window.</summary>
    private static void Speak(Language language)
    {
        Strings.Language = language;
        Win32.PostMessageW(s_hwnd, RebuildMessage, 0, 0); // not now: this comes from a button that it replaces
    }

    private static void OnCommand(int id)
    {
        if (IsStart)
        {
            OnStartCommand(id);
            return;
        }
        switch (id)
        {
            case Ok: if (Apply()) Win32.DestroyWindow(s_hwnd); break;
            case Cancel: Win32.DestroyWindow(s_hwnd); break;
            case (int)Id.Browse: Browse(Id.Folder); break;
            case (int)Id.BrowseVideos: Browse(Id.VideoFolder); break;
            case (int)Id.Mp4 or (int)Id.Gif: EnableForFormat(); break;
            // These two at once, so that the user sees what they choose. Closing the window without saving takes it back.
            case >= (int)Id.Theme and <= (int)Id.Theme + (int)ThemeChoice.Dark when ChosenTheme() != Appearance.Choice:
                Appearance.Choice = ChosenTheme();
                ApplyTheme();
                break;
            case (int)Id.Vietnamese or (int)Id.English or (int)Id.Japanese when ChosenLanguage() != Strings.Language: Speak(ChosenLanguage()); break;
            case (int)Id.Website: Explorer.OpenPage("https://nhutruong-struct.github.io/snap-lite/" + (Strings.Language == Language.Vietnamese ? "vi/" : "")); break;
            case (int)Id.Releases: Explorer.OpenPage("https://github.com/nhutruong-struct/snap-lite/releases/latest"); break;
            case >= (int)Id.Nav and <= (int)Id.Nav + (int)SettingsPage.About when id - (int)Id.Nav != s_page: ShowPage(id - (int)Id.Nav); break;
        }
    }

    private static void Browse(Id field)
    {
        if (FileDialogs.PickFolder(s_hwnd) is { } folder) Win32.SetWindowTextW(Item(field), folder);
    }

    /// <summary>Checks the input and stores it. Returns false, after telling the user why, if something is wrong.</summary>
    private static bool Apply()
    {
        bool Fail(Id id, string message)
        {
            nint box = Item(id);
            if (s_controls.Find(c => c.Hwnd == box) is { } control && control.Page != s_page) ShowPage(control.Page);
            Win32.MessageBoxW(s_hwnd, message, "SnapLite", Win32.MB_ICONWARNING);
            Win32.SetFocus(box);
            return false;
        }

        bool UsableFolder(Id id, out string folder)
        {
            folder = Win32.GetText(Item(id)).Trim();
            if (!Path.IsPathFullyQualified(folder)) return Fail(id, Strings.FolderMustBeFullPath);
            try
            {
                folder = Path.GetFullPath(folder);
                Directory.CreateDirectory(folder);
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or ArgumentException or NotSupportedException)
            {
                return Fail(id, Strings.FolderUnusable(ex.Message));
            }
            return true;
        }

        Id[] boxes = [Id.Region, Id.Screen, Id.Record, Id.Pause];
        var keys = Array.ConvertAll(boxes, id => s_hotkeys[Item(id)]);
        for (int i = 1; i < keys.Length; i++)
            if (keys[i].IsSet && Array.IndexOf(keys, keys[i]) < i) return Fail(boxes[i], Strings.ShortcutsMustDiffer);
        if (!UsableFolder(Id.Folder, out string folder) || !UsableFolder(Id.VideoFolder, out string videoFolder)) return false;
        if (!int.TryParse(Win32.GetText(Item(Id.Quality)), out int quality) || quality is < 10 or > 100)
            return Fail(Id.Quality, Strings.QualityOutOfRange);

        int countdown = 0;
        for (int i = 0; i < RecordingSetup.Countdowns.Length; i++) if (IsChecked(Id.Countdown + i)) countdown = RecordingSetup.Countdowns[i];

        (s_settings.RegionHotkey, s_settings.ScreenHotkey, s_settings.RecordHotkey, s_settings.PauseHotkey) = (keys[0], keys[1], keys[2], keys[3]);
        s_settings.VideoFolder = videoFolder;
        var setup = new RecordingSetup(
            Fps: IsChecked(Id.Fps60) ? 60 : 30, countdown,
            SystemSound: IsChecked(Id.SystemSound), Microphone: IsChecked(Id.Microphone),
            Pointer: IsChecked(Id.Pointer), ClickMark: IsChecked(Id.ClickMark), ClickSound: IsChecked(Id.ClickSound), Gif: IsChecked(Id.Gif),
            Stamp: ChosenPlace(Id.VideoStamp));
        if (setup != s_shownSetup) s_settings.Recording = setup; // else keep what was chosen on the recording bar meanwhile
        s_settings.ShowVideoInFolder = IsChecked(Id.ShowVideo);
        s_settings.SaveFolder = folder;
        s_settings.Format = IsChecked(Id.Jpg) ? ImageFormat.Jpg : ImageFormat.Png;
        s_settings.JpegQuality = quality;
        s_settings.AskWhereToSave = IsChecked(Id.Ask);
        s_settings.NotifyAfterSave = IsChecked(Id.Notify);
        s_settings.CaptureCursor = IsChecked(Id.Cursor);
        s_settings.IncludeTaskbar = IsChecked(Id.Taskbar);
        s_settings.Magnifier = IsChecked(Id.Magnifier);
        s_settings.ImageStamp = ChosenPlace(Id.ImageStamp);
        s_settings.Language = ChosenLanguage();
        s_settings.Theme = ChosenTheme();
        (Strings.Language, Appearance.Choice) = (s_settings.Language, s_settings.Theme);
        if (IsChecked(Id.AutoStart) != AutoStart.Enabled) AutoStart.Enabled = IsChecked(Id.AutoStart);
        s_settings.Save();
        MainWindow.OnSettingsSaved();
        return true;
    }

    /// <summary>Turns a read-only edit box into one that records the key combination pressed in it.</summary>
    [UnmanagedCallersOnly]
    private static nint HotkeyProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        if (msg == Win32.WM_SETFOCUS) MainWindow.RecordHotkeysIn(hwnd);
        else if (msg == Win32.WM_KILLFOCUS) MainWindow.ResumeHotkeys();
        int key = (int)wp;
        // Windows reports PrtSc only when it is released.
        bool pressed = msg is Win32.WM_KEYDOWN or Win32.WM_SYSKEYDOWN || (msg is Win32.WM_KEYUP or Win32.WM_SYSKEYUP && key == Win32.VK_SNAPSHOT);
        if (pressed && key is not (Win32.VK_TAB or Win32.VK_ESCAPE or Win32.VK_RETURN))
        {
            var modifiers = Modifiers.None;
            if (Win32.IsDown(Win32.VK_CONTROL)) modifiers |= Modifiers.Ctrl;
            if (Win32.IsDown(Win32.VK_SHIFT)) modifiers |= Modifiers.Shift;
            if (Win32.IsDown(Win32.VK_MENU)) modifiers |= Modifiers.Alt;
            if (Win32.IsDown(Win32.VK_LWIN) || Win32.IsDown(Win32.VK_RWIN)) modifiers |= Modifiers.Win;
            var hotkey = new Hotkey(modifiers, key);
            if (key is Win32.VK_BACK && modifiers == Modifiers.None) hotkey = default;
            else if (!hotkey.IsUsable) return 0;
            s_hotkeys[hwnd] = hotkey;
            Win32.SetWindowTextW(hwnd, hotkey.ToString());
            return 0;
        }
        if (msg == Win32.WM_CHAR) return 0;
        return Win32.CallWindowProcW(s_editProc, hwnd, msg, wp, lp);
    }
}
