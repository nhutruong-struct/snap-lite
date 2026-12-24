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
internal static unsafe class SettingsWindow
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

    // Layout in 96-dpi pixels. A page is one or two cards; every row of a card has its text on the left and what
    // can be changed on the right, so all pages line up.
    private const int NavWidth = 184, Margin = 20, CardWidth = 508, Pad = 16;
    private static int Left => IsStart ? Margin : NavWidth + Margin;
    private static int Inner => Left + Pad;
    private static int InnerRight => Left + CardWidth - Pad;
    private static int FieldLeft => Inner + 104;
    private static int Width => Left + CardWidth + Margin;
    private static int Height => s_buttonsTop + 32 + 16;
    private const int Row = 38, Line = 30, Caption = 22, Top = 12, CardGap = 10, TextInset = 9;
    private const int BrowseWidth = 84, ButtonWidth = 96, PlaceWidth = 38;
    private const int TallRow = 52, StartIconTop = 16, StartIconSize = 44;

    private enum Kind { Header, Label, Hint, Title, Paragraph, Field, Key, Button, Primary, Switch, Segment, Nav }

    /// <param name="Page">The page it is on, or <see cref="Always"/>.</param>
    /// <param name="First">Whether it is the first of the choices beside each other.</param>
    /// <param name="Place">The place it stands for, shown as a small picture instead of its text.</param>
    private sealed record Control(nint Hwnd, RectI Rect, Kind Kind, int Page, Glyph Icon = default, bool First = false, bool Last = false, bool OwnFont = false, StampPlace Place = default);
    private readonly record struct Card(RectI Rect, int Page, int Row);

    private static readonly List<Control> s_controls = [];
    private static readonly List<Card> s_cards = [];
    private static readonly List<(Glyph Glyph, RectI Rect)> s_icons = []; // only in the start window
    private static readonly Dictionary<nint, Hotkey> s_hotkeys = [];
    private static nint s_hwnd, s_font, s_boldFont, s_smallFont, s_titleFont, s_textFont, s_editProc;
    private static nint s_pageBrush, s_cardBrush, s_fieldBrush;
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
        var info = new MonitorInfo { Size = sizeof(MonitorInfo) };
        Win32.GetMonitorInfoW(Win32.MonitorFromRect(RectI.Spanning(mouse, mouse), 2), ref info);
        s_hwnd = Win32.CreateWindowExW(0, ClassName, title, Style, info.Work.L, info.Work.T, 100, 100, 0, 0, Win32.GetModuleHandleW(0), 0);
        ApplyTheme();
        CreateControls();
        uint dpi = Win32.GetDpiForWindow(s_hwnd);
        var frame = Frame(dpi);
        int x = (info.Work.L + info.Work.R - frame.Width) / 2, y = Math.Max(info.Work.T, (info.Work.T + info.Work.B - frame.Height) / 2);
        Win32.SetWindowPos(s_hwnd, 0, x, y, frame.Width, frame.Height, 0x4);
        ApplyDpi(dpi);
        ShowPage(s_page);
        Win32.SendMessageW(s_hwnd, 0x127, 1 | 1 << 16, 0); // no focus frame until the keyboard is used
        Win32.ShowWindow(s_hwnd, 5);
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
        Win32.SetWindowPos(s_hwnd, 0, 0, 0, frame.Width, frame.Height, 0x2 | 0x4 | 0x10);
        ApplyDpi(s_dpi);
        ShowPage(s_page);
        Win32.SendMessageW(s_hwnd, UpdateUiState, (frameHidden ? 1 : 2) | 1 << 16, 0); // new controls do not know whether the keyboard is used
        nint again = focus != 0 ? Win32.GetDlgItem(s_hwnd, focus) : 0; // texts have the number 0
        Win32.SetFocus(again != 0 ? again : Win32.GetDlgItem(s_hwnd, Ok));
    }

    // ---- layout

    private static int Scale(int v, uint dpi) => (int)(v * dpi / 96);
    private static RectI Scale(RectI r, uint dpi) => new(Scale(r.L, dpi), Scale(r.T, dpi), Scale(r.R, dpi), Scale(r.B, dpi));

    private static void CreateControls()
    {
        const uint tab = Win32.WS_TABSTOP, autoScroll = 0x80, readOnly = 0x800, digitsOnly = 0x2000, centred = 0x200, checkBox = 0x3, radio = 0x9, group = 0x20000;
        int page = Always, top = 0;
        s_controls.Clear();
        s_cards.Clear();
        s_icons.Clear();
        s_hotkeys.Clear();

        nint Add(Kind kind, string cls, string text, uint style, RectI rect, int id = 0, Glyph icon = default, bool first = false, bool last = false, bool ownFont = false, StampPlace place = default)
        {
            nint hwnd = Win32.CreateWindowExW(0, cls, text, Win32.WS_CHILD | (page == Always ? Win32.WS_VISIBLE : 0) | style, 0, 0, 0, 0, s_hwnd, id, Win32.GetModuleHandleW(0), 0);
            s_controls.Add(new Control(hwnd, rect, kind, page, icon, first, last, ownFont, place));
            return hwnd;
        }

        // The place for a control in a row of the current card.
        RectI At(int row, int left, int right, int height = Line)
        {
            int rowHeight = s_cards[^1].Row, middle = top + row * rowHeight + rowHeight / 2;
            return new(left, middle - height / 2, right, middle + height / 2);
        }
        void Page(SettingsPage p) => (page, top) = ((int)p, Top);
        void NewCard(string? title, int rows, int rowHeight = Row)
        {
            if (s_cards.Count > 0 && s_cards[^1].Page == page) top = s_cards[^1].Rect.B + CardGap;
            if (title != null) Add(Kind.Header, "STATIC", title, centred, new RectI(Left + 2, top, Left + CardWidth, top + Caption));
            if (title != null) top += Caption;
            s_cards.Add(new Card(RectI.FromSize(Left, top, CardWidth, rows * rowHeight), page, rowHeight));
        }
        // It ends before what it belongs to: Windows would paint it over that.
        void Label(int row, string text, int right) => Add(Kind.Label, "STATIC", text, centred, At(row, Inner, right - 8));
        nint Field(int row, Id id, string text, uint style, int left, int right) => Add(Kind.Field, "EDIT", text, style | tab, At(row, left, right), (int)id);
        void Switch(int row, Id id, string text, bool on) =>
            Win32.SendMessageW(Add(Kind.Switch, "BUTTON", text, checkBox | tab | group, At(row, Inner, InnerRight, Row - 4), (int)id), SetCheck, on ? 1 : 0, 0);
        void Choices(int row, string label, int width, params ReadOnlySpan<(Id Id, string Text, bool On)> choices)
        {
            Label(row, label, InnerRight - choices.Length * width);
            for (int i = 0; i < choices.Length; i++)
            {
                int left = InnerRight - (choices.Length - i) * width;
                nint hwnd = Add(Kind.Segment, "BUTTON", choices[i].Text, radio | tab | (i == 0 ? group : 0), At(row, left, left + width), (int)choices[i].Id,
                    first: i == 0, last: i == choices.Length - 1, ownFont: choices[i].Id is Id.Vietnamese or Id.English or Id.Japanese);
                Win32.SendMessageW(hwnd, SetCheck, choices[i].On ? 1 : 0, 0);
            }
        }
        void Places(int row, Id id, StampPlace chosen)
        {
            string[] names = [Strings.Off, Strings.TopLeft, Strings.TopMiddle, Strings.TopRight, Strings.BottomLeft, Strings.BottomMiddle, Strings.BottomRight];
            const int offWidth = 64;
            int left = InnerRight - offWidth - (names.Length - 1) * PlaceWidth;
            Label(row, Strings.AddDateAndTime, left);
            for (int i = 0; i < names.Length; i++)
            {
                int width = i == 0 ? offWidth : PlaceWidth;
                nint hwnd = Add(Kind.Segment, "BUTTON", names[i], radio | tab | (i == 0 ? group : 0), At(row, left, left + width), (int)id + i,
                    first: i == 0, last: i == names.Length - 1, place: (StampPlace)i);
                Win32.SendMessageW(hwnd, SetCheck, (int)chosen == i ? 1 : 0, 0);
                left += width;
            }
        }
        void Folder(int row, Id id, Id browse, string folder)
        {
            Label(row, Strings.Folder, FieldLeft);
            Field(row, id, folder, autoScroll | group, FieldLeft, InnerRight - BrowseWidth - 8);
            Add(Kind.Button, "BUTTON", Strings.Browse, tab, At(row, InnerRight - BrowseWidth, InnerRight), (int)browse);
        }
        void HotkeyField(int row, Id id, string label, Hotkey value)
        {
            int left = InnerRight - 196;
            Label(row, label, left);
            nint box = Field(row, id, value.ToString(), readOnly | autoScroll | group, left, InnerRight);
            s_hotkeys[box] = value;
            s_editProc = Win32.SetWindowLongPtrW(box, -4, (nint)(delegate* unmanaged<nint, uint, nint, nint, nint>)&HotkeyProc);
        }

        if (IsStart)
        {
            CreateStart();
            return;
        }

        (string Text, Glyph Icon)[] pages = [(Strings.SavingImages, Glyph.Image), (Strings.Recording, Glyph.Video), (Strings.Shortcuts, Glyph.Keyboard), (Strings.General, Glyph.Sliders), (Strings.About, Glyph.Info)];
        for (int i = 0; i < pages.Length; i++)
            Win32.SendMessageW(Add(Kind.Nav, "BUTTON", pages[i].Text, radio | tab | (i == 0 ? group : 0), RectI.FromSize(8, Top + i * 40, NavWidth - 16, 36), (int)Id.Nav + i, pages[i].Icon),
                SetCheck, i == s_page ? 1 : 0, 0);

        Page(SettingsPage.Pictures);
        NewCard(Strings.WhenSaving, 5);
        Folder(0, Id.Folder, Id.Browse, s_settings.SaveFolder);
        Choices(1, Strings.Format, 64, (Id.Png, "PNG", s_settings.Format == ImageFormat.Png), (Id.Jpg, "JPG", s_settings.Format == ImageFormat.Jpg));
        Label(2, Strings.JpegQuality, InnerRight - 64);
        Field(2, Id.Quality, s_settings.JpegQuality.ToString(), digitsOnly | group, InnerRight - 64, InnerRight);
        Switch(3, Id.Ask, Strings.AskWhereToSave, s_settings.AskWhereToSave);
        Switch(4, Id.Notify, Strings.NotifyAfterSave, s_settings.NotifyAfterSave);
        NewCard(Strings.WhenCapturing, 4);
        Switch(0, Id.Cursor, Strings.CaptureCursor, s_settings.CaptureCursor);
        Switch(1, Id.Taskbar, Strings.IncludeTaskbar, s_settings.IncludeTaskbar);
        Switch(2, Id.Magnifier, Strings.ShowMagnifier, s_settings.Magnifier);
        Places(3, Id.ImageStamp, s_settings.ImageStamp);

        Page(SettingsPage.Recording);
        var setup = s_shownSetup = s_settings.Recording;
        NewCard(Strings.VideoFile, 6);
        Folder(0, Id.VideoFolder, Id.BrowseVideos, s_settings.VideoFolder);
        Choices(1, Strings.Format, 64, (Id.Mp4, "MP4", !setup.Gif), (Id.Gif, "GIF", setup.Gif));
        Choices(2, Strings.FrameRate, 64, (Id.Fps30, "30 fps", setup.Fps != 60), (Id.Fps60, "60 fps", setup.Fps == 60));
        Choices(3, Strings.Countdown, 64, Array.ConvertAll(RecordingSetup.Countdowns, seconds =>
            (Id.Countdown + Array.IndexOf(RecordingSetup.Countdowns, seconds), seconds == 0 ? Strings.Off : Strings.Seconds(seconds), setup.Countdown == seconds)));
        Places(4, Id.VideoStamp, setup.Stamp);
        Switch(5, Id.ShowVideo, Strings.ShowVideoInFolder, s_settings.ShowVideoInFolder);
        NewCard(Strings.SoundAndMouse, 5);
        Switch(0, Id.SystemSound, Strings.SystemSoundTip, setup.SystemSound);
        Switch(1, Id.Microphone, Strings.MicrophoneTip, setup.Microphone);
        Switch(2, Id.Pointer, Strings.PointerTip, setup.Pointer);
        Switch(3, Id.ClickMark, Strings.ClickMarkTip, setup.ClickMark);
        Switch(4, Id.ClickSound, Strings.ClickSoundTip, setup.ClickSound);
        EnableForFormat();

        Page(SettingsPage.Shortcuts);
        NewCard(Strings.Shortcuts, 4);
        HotkeyField(0, Id.Region, Strings.CaptureRegion, s_settings.RegionHotkey);
        HotkeyField(1, Id.Screen, Strings.CaptureScreen, s_settings.ScreenHotkey);
        HotkeyField(2, Id.Record, Strings.RecordScreen, s_settings.RecordHotkey);
        HotkeyField(3, Id.Pause, Strings.PauseOrResume, s_settings.PauseHotkey);
        Add(Kind.Hint, "STATIC", Strings.ShortcutHint, 0, RectI.FromSize(Left + 2, s_cards[^1].Rect.B + 8, CardWidth - 4, 20));

        Page(SettingsPage.General);
        NewCard(Strings.General, 3);
        Choices(0, Strings.LanguageLabel, 112, Array.ConvertAll(Languages, l => (l.Id, Strings.NameOf(l.Language), s_settings.Language == l.Language)));
        Choices(1, Strings.Theme, 112,
            (Id.Theme, Strings.ThemeSystem, s_settings.Theme == ThemeChoice.System),
            (Id.Theme + 1, Strings.ThemeLight, s_settings.Theme == ThemeChoice.Light),
            (Id.Theme + 2, Strings.ThemeDark, s_settings.Theme == ThemeChoice.Dark));
        Switch(2, Id.AutoStart, Strings.StartWithWindows, AutoStart.Enabled);

        Page(SettingsPage.About);
        int beside = Left + 84;
        Add(Kind.Title, "STATIC", $"SnapLite {typeof(SettingsWindow).Assembly.GetName().Version!.ToString(3)}", centred, RectI.FromSize(beside, IconTop, 300, 34));
        Add(Kind.Hint, "STATIC", Strings.AboutText, 0, RectI.FromSize(beside, IconTop + 36, 300, 20));
        Add(Kind.Paragraph, "STATIC", Strings.Privacy, 0, RectI.FromSize(Left, IconTop + 84, CardWidth, 48));
        Add(Kind.Button, "BUTTON", Strings.Website, tab | group, RectI.FromSize(Left, IconTop + 142, 128, 32), (int)Id.Website);
        Add(Kind.Button, "BUTTON", Strings.LatestVersion, tab, RectI.FromSize(Left + 136, IconTop + 142, 128, 32), (int)Id.Releases);

        page = Always;
        s_buttonsTop = Top + 2 * Caption + 11 * Row + CardGap + 14; // the tallest page
        int right = Left + CardWidth;
        Add(Kind.Primary, "BUTTON", Strings.SaveShort, 0x1 | tab | group, RectI.FromSize(right - 2 * ButtonWidth - 8, s_buttonsTop, ButtonWidth, 32), Ok);
        Add(Kind.Button, "BUTTON", Strings.Cancel, tab, RectI.FromSize(right - ButtonWidth, s_buttonsTop, ButtonWidth, 32), Cancel);

        void CreateStart()
        {
            const uint noPrefix = 0x80, endEllipsis = 0x4000, pathEllipsis = 0x8000;
            const int buttonWidth = 112, beside = 34; // the text beside an icon
            void Icon(int row, Glyph glyph) => s_icons.Add((glyph, At(row, Inner - 4, Inner + 20, 24)));
            void Shortcut(int row, Glyph glyph, string text, Hotkey key)
            {
                string keys = key.IsSet ? key.ToString() : Strings.NoShortcut;
                int left = InnerRight - TextPainter.MeasureWidth(keys, 14) - 22;
                Icon(row, glyph);
                Add(Kind.Label, "STATIC", text, centred, At(row, Inner + beside, left - 8));
                Add(Kind.Key, "STATIC", keys, centred | 0x1, At(row, left, InnerRight, 26));
            }
            void TwoLines(int row, Glyph glyph, string text, string hint, int right, uint hintStyle = 0)
            {
                var r = At(row, Inner + beside, right, 40);
                Icon(row, glyph);
                Add(Kind.Label, "STATIC", text, centred, r with { B = r.T + 21 });
                Add(Kind.Hint, "STATIC", hint, noPrefix | hintStyle, r with { T = r.T + 22 });
            }

            page = StartPage;
            int title = Left + StartIconSize + 16;
            Add(Kind.Title, "STATIC", Strings.StartTitle, centred, new RectI(title, StartIconTop - 4, Left + CardWidth, StartIconTop + 26));
            Add(Kind.Hint, "STATIC", Strings.StartKeepsRunning, 0, RectI.FromSize(title, StartIconTop + 27, CardWidth - StartIconSize - 16, 20));

            top = StartIconTop + StartIconSize + 16;
            NewCard(null, s_taken == "" ? 2 : 3);
            Shortcut(0, Glyph.Region, Strings.CaptureRegion, s_settings.RegionHotkey);
            Shortcut(1, Glyph.Video, Strings.RecordScreen, s_settings.RecordHotkey);
            if (s_taken != "")
            {
                Icon(2, Glyph.Info);
                Add(Kind.Label, "STATIC", Strings.TakenByOther(s_taken), centred | endEllipsis, At(2, Inner + beside, InnerRight - buttonWidth - 8));
                Add(Kind.Button, "BUTTON", Strings.ChangeShortcut, tab | group, At(2, InnerRight - buttonWidth, InnerRight), (int)Id.ChangeShortcut);
            }
            NewCard(null, 2, TallRow);
            TwoLines(0, Glyph.Pin, Strings.WhereIcon, Strings.WhereIconHint, InnerRight);
            TwoLines(1, Glyph.Folder, Strings.NothingInstalled, Strings.ThisFile(Environment.ProcessPath ?? ""), InnerRight - buttonWidth - 8, pathEllipsis);
            Add(Kind.Button, "BUTTON", Strings.ShowFile, tab | group, At(1, InnerRight - buttonWidth, InnerRight), (int)Id.ShowFile);
            NewCard(null, 3);
            Choices(0, Strings.LanguageLabel, 92, Array.ConvertAll(Languages, l => (l.Id, Strings.NameOf(l.Language), s_settings.Language == l.Language)));
            Switch(1, Id.AutoStart, Strings.StartWithWindows, AutoStart.Enabled);
            Switch(2, Id.ShowStart, Strings.ShowThisWindow, s_settings.ShowStartWindow);

            s_buttonsTop = s_cards[^1].Rect.B + 14;
            int right = Left + CardWidth;
            Add(Kind.Button, "BUTTON", Strings.Customize, tab | group, RectI.FromSize(right - 2 * buttonWidth - 8, s_buttonsTop, buttonWidth, 32), (int)Id.Customize);
            Add(Kind.Primary, "BUTTON", Strings.TryCapture, 0x1 | tab, RectI.FromSize(right - buttonWidth, s_buttonsTop, buttonWidth, 32), Ok);
        }
    }

    private static readonly (Id Id, Language Language)[] Languages = [(Id.Vietnamese, Language.Vietnamese), (Id.English, Language.English), (Id.Japanese, Language.Japanese)];

    private const int IconTop = 28, IconSize = 64;

    private static void ShowPage(int page)
    {
        s_page = page;
        for (int i = 0; i <= (int)SettingsPage.About; i++) Win32.SendMessageW(Item(Id.Nav + i), SetCheck, i == page ? 1 : 0, 0);
        foreach (var c in s_controls) if (c.Page != Always) Win32.ShowWindow(c.Hwnd, c.Page == page ? 8 : 0); // shown without the focus
        Repaint(new RectI(0, 0, Width, Height));
    }

    private static void ApplyDpi(uint dpi)
    {
        s_dpi = dpi;
        nint[] old = [s_font, s_boldFont, s_smallFont, s_titleFont, s_textFont];
        nint Font(int size, int weight, string face) => Win32.CreateFontW(-Scale(size, dpi), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face);
        (s_font, s_boldFont, s_smallFont) = (Font(14, 400, Strings.LabelFace), Font(14, 600, Strings.LabelFace), Font(12, 400, Strings.LabelFace));
        (s_titleFont, s_textFont) = (Font(22, 600, Strings.LabelFace), Font(14, 400, Strings.TextFace));
        int size = Scale(14, dpi), line = TextPainter.LineHeight(size, typed: true), height = Scale(Line, dpi);
        // Windows centres the box of a text, not its letters. Its texts go up to the line of those that are drawn here.
        int rise = (height - TextPainter.LineHeight(size)) / 2 - TextPainter.Centre(0, height, size);

        foreach (var c in s_controls)
        {
            Win32.SendMessageW(c.Hwnd, Win32.WM_SETFONT, FontOf(c), 1);
            var r = Scale(c.Rect, dpi);
            if (c.Kind == Kind.Field)
            {
                // A single-line edit control puts its text at the top, so it is only as tall as that and sits in
                // the middle of a frame that the window paints.
                Win32.SendMessageW(c.Hwnd, 0xD3, 3, 0);
                int inset = Scale(TextInset, dpi);
                r = RectI.FromSize(r.L + inset, TextPainter.Centre(r.T, r.Height, size, typed: true), r.Width - 2 * inset, line);
            }
            else if (c.Kind == Kind.Key) r = r.Inflate(-Scale(3, dpi)).Offset(0, -rise); // in a frame too
            else if (c.Kind == Kind.Label) r = r.Offset(0, -rise);
            Win32.MoveWindow(c.Hwnd, r.L, r.T, r.Width, r.Height, 1);
        }
        foreach (nint font in old) if (font != 0) Win32.DeleteObject(font);
        Repaint(new RectI(0, 0, Width, Height));
    }

    private static nint FontOf(Control c) => c.Kind switch
    {
        Kind.Title => s_titleFont,
        Kind.Hint or Kind.Header => s_smallFont,
        Kind.Primary => s_boldFont,
        Kind.Field => s_textFont,
        _ => c.OwnFont ? s_textFont : s_font,
    };

    // ---- painting

    private static uint ColorRef(uint argb) => (argb & 0xFF) << 16 | argb & 0xFF00 | argb >> 16 & 0xFF;

    /// <summary>Takes over the colours: when the window opens, when another appearance is chosen, and when Windows changes between light and dark.</summary>
    private static void ApplyTheme()
    {
        var p = Appearance.Colors;
        foreach (nint brush in (ReadOnlySpan<nint>)[s_pageBrush, s_cardBrush, s_fieldBrush]) if (brush != 0) Win32.DeleteObject(brush);
        (s_pageBrush, s_cardBrush, s_fieldBrush) = (Win32.CreateSolidBrush(ColorRef(p.Page)), Win32.CreateSolidBrush(ColorRef(p.Card)), Win32.CreateSolidBrush(ColorRef(p.Field)));
        Appearance.ApplyToTitleBar(s_hwnd, ColorRef(IsStart ? p.Page : p.Side));
        Appearance.ApplyToMenus();
        foreach (var c in s_controls) Win32.InvalidateRect(c.Hwnd, new RectI(0, 0, 1 << 14, 1 << 14), 1);
        Repaint(new RectI(0, 0, Width, Height));
    }

    /// <param name="r">In 96-dpi pixels.</param>
    private static void Repaint(RectI r) => Win32.InvalidateRect(s_hwnd, Scale(r, s_dpi), 0);

    private static void Paint(nint hwnd)
    {
        nint dc = Win32.BeginPaint(hwnd, out var ps);
        Win32.GetClientRect(hwnd, out var client);
        var p = Appearance.Colors;
        using (var buffer = new Bitmap32(Math.Max(1, client.Width), Math.Max(1, client.Height)))
        {
            var s = buffer.AsSurface();
            s.Fill(client, p.Page);
            if (!IsStart) s.Fill(client with { R = Scale(NavWidth, s_dpi) }, p.Side);
            int thin = Math.Max(1, Scale(1, s_dpi));
            using (var g = new Graphics2D(s, edgeAligned: true))
            {
                foreach (var card in s_cards) if (card.Page == s_page) g.RoundRect(Scale(card.Rect, s_dpi), Scale(8, s_dpi), p.Card, p.Border);
                nint focus = Win32.GetFocus();
                foreach (var c in s_controls)
                {
                    if (c.Kind is not (Kind.Field or Kind.Key) || c.Page != s_page) continue;
                    var r = Scale(c.Rect, s_dpi);
                    int border = c.Hwnd == focus ? 2 * thin : thin, radius = Scale(6, s_dpi);
                    g.RoundRect(r, radius, c.Hwnd == focus ? p.Accent : p.FieldBorder);
                    g.RoundRect(r.Inflate(-border), Math.Max(1, radius - border), p.Field);
                }
                foreach (var (glyph, rect) in s_icons) Icons.Draw(g, glyph, Scale(rect, s_dpi), p.TextDim, Scale(18, s_dpi) / 20f);
            }
            foreach (var card in s_cards)
                for (int y = card.Rect.T + card.Row; card.Page == s_page && y < card.Rect.B; y += card.Row)
                    s.Fill(RectI.FromSize(Scale(Inner, s_dpi), Scale(y, s_dpi), Scale(InnerRight, s_dpi) - Scale(Inner, s_dpi), thin), p.Border);
            if (IsStart || s_page == (int)SettingsPage.About)
            {
                int size = Scale(IsStart ? StartIconSize : IconSize, s_dpi);
                nint icon = Win32.LoadAppIcon(size);
                Win32.DrawIconEx(buffer.Hdc, Scale(Left, s_dpi), Scale(IsStart ? StartIconTop : IconTop, s_dpi), icon, size, size, 0, 0, 3);
                Win32.DestroyIcon(icon);
            }
            Win32.GdiFlush();
            Win32.BitBlt(dc, 0, 0, client.Width, client.Height, buffer.Hdc, 0, 0, Win32.SRCCOPY);
        }
        Win32.EndPaint(hwnd, ps);
    }

    private static bool IsOnCard(Control c)
    {
        foreach (var card in s_cards) if (card.Page == c.Page && card.Rect.Contains(c.Rect)) return true;
        return false;
    }

    /// <summary>Colours for the texts and boxes, which Windows draws.</summary>
    private static nint Background(nint dc, nint control)
    {
        var p = Appearance.Colors;
        var c = s_controls.Find(c => c.Hwnd == control);
        Win32.SetTextColor(dc, ColorRef(c?.Kind is Kind.Hint or Kind.Header ? p.TextDim : p.Text));
        var (color, brush) = c?.Kind switch
        {
            Kind.Field or Kind.Key => (p.Field, s_fieldBrush),
            _ => c != null && IsOnCard(c) ? (p.Card, s_cardBrush) : (p.Page, s_pageBrush),
        };
        Win32.SetBkColor(dc, ColorRef(color));
        return brush;
    }

    /// <summary>Draws a button, switch or choice instead of Windows. Returns whether it did.</summary>
    private static bool DrawControl(in CustomDraw info)
    {
        nint hwnd = info.Header.Hwnd;
        if (s_controls.Find(c => c.Hwnd == hwnd) is not { } c) return false;
        const int isChecked = 1, pressed = 4, focused = 8, hot = 0x200, styleIndex = -16, disabled = 0x08000000;
        int state = (int)Win32.SendMessageW(hwnd, 0xF2, 0, 0);
        bool on = (state & isChecked) != 0, hover = (state & (hot | pressed)) != 0, enabled = (Win32.GetWindowLongPtrW(hwnd, styleIndex) & disabled) == 0;
        var p = Appearance.Colors;
        Win32.GetClientRect(hwnd, out var r);
        if (r.IsEmpty) return true;
        int D(int v) => Scale(v, s_dpi);

        using var buffer = new Bitmap32(r.Width, r.Height);
        var s = buffer.AsSurface();
        s.Fill(r, c.Kind == Kind.Nav ? p.Side : IsOnCard(c) ? p.Card : p.Page);
        uint ink = enabled ? p.Text : p.SwitchOff;
        var text = r;
        bool centred = true;
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            switch (c.Kind)
            {
                case Kind.Button:
                    g.RoundRect(r, D(6), hover ? p.Hover : p.Card, p.FieldBorder);
                    break;
                case Kind.Primary:
                    g.RoundRect(r, D(6), hover ? p.AccentHover : p.Accent);
                    ink = p.OnAccent;
                    break;
                case Kind.Segment:
                    // One long track behind all choices: rounded only at its ends.
                    var track = new RectI(c.First ? 0 : -D(20), 0, c.Last ? r.R : r.R + D(20), r.B);
                    g.RoundRect(track, D(7), p.Track, p.Border);
                    if (on) g.RoundRect(r.Inflate(-D(2)), D(5), enabled ? p.Accent : p.Hover);
                    else if (hover && enabled) g.RoundRect(r.Inflate(-D(2)), D(5), p.Hover);
                    if (on && enabled) ink = p.OnAccent;
                    if (c.Place != StampPlace.None) DrawPlace(g, r, c.Place, ink);
                    break;
                case Kind.Switch:
                    var pill = RectI.FromSize(r.R - D(40), (r.Height - D(22)) / 2, D(40), D(22));
                    int knob = D(14);
                    if (on) g.RoundRect(pill, pill.Height / 2f, !enabled ? p.FieldBorder : hover ? p.AccentHover : p.Accent);
                    else
                    {
                        g.RoundRect(pill, pill.Height / 2f, enabled ? p.SwitchOff : p.FieldBorder);
                        g.RoundRect(pill.Inflate(-Math.Max(1, D(1))), pill.Height / 2f, hover && enabled ? p.Hover : p.Card);
                    }
                    g.FillEllipse(on ? p.OnAccent : enabled ? p.SwitchOff : p.FieldBorder, on ? pill.R - knob - D(4) : pill.L + D(4), pill.T + (pill.Height - knob) / 2f, knob, knob);
                    centred = false;
                    break;
                case Kind.Nav:
                    if (on || hover) g.RoundRect(r, D(6), on ? p.Card : p.Hover);
                    if (on) g.RoundRect(RectI.FromSize(0, r.Height / 4, D(3), r.Height / 2), D(1), p.Accent);
                    Icons.Draw(g, c.Icon, RectI.FromSize(D(10), 0, D(24), r.Height), on ? p.Accent : p.TextDim, D(18) / 20f);
                    text = r with { L = D(42) };
                    centred = false;
                    break;
            }
            // Only once the keyboard is used, as everywhere in Windows.
            if ((state & focused) != 0 && (Win32.SendMessageW(hwnd, QueryUiState, 0, 0) & 1) == 0)
                g.RoundFrame(c.Kind == Kind.Primary || (c.Kind == Kind.Segment && on) ? p.Text : p.Accent, D(2), D(1), D(1), r.Width - D(2), r.Height - D(2), D(5));
        }
        if (c.Place == StampPlace.None) DrawText(buffer.Hdc, Win32.GetText(hwnd), text, FontOf(c), ink, centred);
        Win32.GdiFlush();
        Win32.BitBlt(info.Dc, info.Rect.L, info.Rect.T, r.Width, r.Height, buffer.Hdc, 0, 0, Win32.SRCCOPY);
        return true;
    }

    /// <summary>A small picture with a mark where the date and time go.</summary>
    private static void DrawPlace(in Graphics2D g, RectI button, StampPlace place, uint ink)
    {
        float k = s_dpi / 96f, w = 20 * k, h = 14 * k, x = (button.Width - w) / 2, y = (button.Height - h) / 2;
        g.RoundFrame(ink, 1.25f * k, x, y, w, h, 2.5f * k);
        int markW = Scale(6, s_dpi), markH = Scale(3, s_dpi);
        float inset = 2.5f * k, room = w - 2 * inset - markW;
        float left = x + inset + ((int)place - 1) % 3 * room / 2, top = place <= StampPlace.TopRight ? y + inset : y + h - inset - markH;
        g.RoundRect(RectI.FromSize((int)MathF.Round(left), (int)MathF.Round(top), markW, markH), Math.Max(1, k), ink);
    }

    /// <summary>One line in the middle of the height; at the left, or in the middle of the width too.</summary>
    private static void DrawText(nint dc, string text, RectI r, nint font, uint color, bool centred)
    {
        nint old = Win32.SelectObject(dc, font);
        Win32.SetBkMode(dc, 1);
        Win32.SetTextColor(dc, ColorRef(color));
        fixed (char* c = text)
        {
            Win32.GetTextExtentPoint32W(dc, c, text.Length, out var size);
            Win32.TextOutW(dc, centred ? r.L + (r.Width - size.W) / 2 : r.L, TextPainter.Centre(dc, r.T, r.Height), c, text.Length);
        }
        Win32.SelectObject(dc, old);
    }

    private static Control? FieldAt(PointI p) => s_controls.Find(c => c.Kind == Kind.Field && c.Page == s_page && Scale(c.Rect, s_dpi).Contains(p));

    private static void RepaintField(nint box)
    {
        if (s_controls.Find(c => c.Hwnd == box) is { Kind: Kind.Field } field) Repaint(field.Rect);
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
                    Win32.SetWindowPos(hwnd, 0, r.L, r.T, r.Width, r.Height, 0x4 | 0x10);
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
            Win32.MessageBoxW(hwnd, ex.Message, "SnapLite", 0x10);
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
            Win32.MessageBoxW(s_hwnd, message, "SnapLite", 0x30);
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

/// <summary>NMHDR.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct NotifyHeader { public nint Hwnd; public nuint Id; public int Code; }

/// <summary>NMCUSTOMDRAW.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct CustomDraw { public NotifyHeader Header; public uint Stage; public nint Dc; public RectI Rect; public nuint Item; public uint State; public nint Data; }
