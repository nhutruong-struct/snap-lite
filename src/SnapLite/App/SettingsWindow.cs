using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Recording;

namespace SnapLite.App;

/// <summary>
/// The settings dialog: standard Windows controls on a painted background. The frames of the text boxes are
/// painted too, because a single-line edit control always puts its text at the top and cannot centre it.
/// </summary>
internal static unsafe class SettingsWindow
{
    private const string ClassName = "SnapLite.Settings";
    private const uint Style = Win32.WS_POPUP | Win32.WS_CAPTION | Win32.WS_SYSMENU | Win32.WS_CLIPCHILDREN;
    private const int Ok = 1, Cancel = 2;
    private enum Id { Region = 100, Screen, Folder, Browse, Png, Jpg, Quality, Ask, Cursor, Notify, AutoStart, Vietnamese, English, Japanese, Taskbar, Record, Pause,
        VideoFolder, BrowseVideos, Fps30, Fps60, SystemSound, Microphone, Pointer, ClickSound, ShowVideo,
        Countdown = 200 } // and one for each of RecordingSetup.Countdowns

    // Layout in 96-dpi pixels: one grid for the whole window, so that everything lines up across the cards.
    // Two equal columns hold a label, then four steps. Every row is Row tall, and rows are Pitch apart.
    private const int Margin = 14, Gap = 12, Pad = 14, Label = 80, Step = 85, Content = Label + 4 * Step;
    private const int Column = Content + 2 * Pad + Gap, Width = 2 * Margin + 2 * Column - Gap;
    private const int Row = 28, Pitch = 34, PadY = 12, Title = 20, TextInset = 8;
    // The top of each card. A card is as tall as its rows and OverRows, and has its title above it.
    private const int OverRows = 2 * PadY - (Pitch - Row), Next = OverRows + 10 + Title + 4;
    private const int ShortcutsTop = 34, MediaTop = ShortcutsTop + 2 * Pitch + Next, GeneralTop = MediaTop + 6 * Pitch + Next;
    private const int ButtonsTop = GeneralTop + Pitch + OverRows + Gap, Height = ButtonsTop + Row + Margin;
    private static readonly RectI[] s_cards =
    [
        new(Margin, ShortcutsTop, Width - Margin, ShortcutsTop + 2 * Pitch + OverRows),
        new(Margin, MediaTop, Margin + Column - Gap, MediaTop + 6 * Pitch + OverRows),
        new(Margin + Column, MediaTop, Width - Margin, MediaTop + 6 * Pitch + OverRows),
        new(Margin, GeneralTop, Width - Margin, GeneralTop + Pitch + OverRows),
    ];
    /// <summary>Where the controls being created start: the left edge of a column's content.</summary>
    private static int s_left;

    private const uint Page = 0xFFF3F3F3, Card = 0xFFFFFFFF, CardBorder = 0xFFE5E5E5, FieldBorder = 0xFFD0D0D0, FieldFocus = 0xFF0F9D8E;
    private const uint HintText = 0x006B6B6B;

    private enum Kind { Normal, Header, Hint, LanguageName, Field }
    private sealed record Control(nint Hwnd, RectI Rect, Kind Kind);

    private static readonly List<Control> s_controls = [];
    private static readonly Dictionary<nint, Hotkey> s_hotkeys = [];
    private static nint s_hwnd, s_font, s_headerFont, s_hintFont, s_textFont, s_editProc, s_pageBrush, s_cardBrush;
    private static uint s_dpi = 96;
    private static Settings s_settings = new();
    private static Action? s_onClosed;

    public static bool IsOpen => s_hwnd != 0;

    public static bool HandleDialogMessage(in Msg msg) => s_hwnd != 0 && Win32.IsDialogMessageW(s_hwnd, msg) != 0;

    public static void Open(Settings settings, Action onClosed)
    {
        if (s_hwnd != 0) { Win32.BringToFront(s_hwnd); return; }
        s_settings = settings;
        s_onClosed = onClosed;
        if (s_pageBrush == 0)
        {
            Win32.InitCommonControlsEx(8 | 0xFFL << 32);
            Win32.RegisterClass(ClassName, &WndProc, icon: Win32.LoadAppIcon(32));
            s_pageBrush = Win32.CreateSolidBrush(Page & 0xFFFFFF);
            s_cardBrush = Win32.CreateSolidBrush(Card & 0xFFFFFF);
        }

        // Created on the monitor under the mouse, then sized for that monitor's scale.
        Win32.GetCursorPos(out var mouse);
        var info = new MonitorInfo { Size = sizeof(MonitorInfo) };
        Win32.GetMonitorInfoW(Win32.MonitorFromRect(RectI.Spanning(mouse, mouse), 2), ref info);
        s_hwnd = Win32.CreateWindowExW(0, ClassName, Strings.SettingsTitle, Style, info.Work.L, info.Work.T, 100, 100, 0, 0, Win32.GetModuleHandleW(0), 0);
        CreateControls();
        uint dpi = Win32.GetDpiForWindow(s_hwnd);
        var frame = new RectI(0, 0, Scale(Width, dpi), Scale(Height, dpi));
        Win32.AdjustWindowRectExForDpi(ref frame, Style, 0, 0, dpi);
        int x = (info.Work.L + info.Work.R - frame.Width) / 2, y = (info.Work.T + info.Work.B - frame.Height) / 2;
        Win32.SetWindowPos(s_hwnd, 0, x, y, frame.Width, frame.Height, 0x4);
        ApplyDpi(dpi);
        Win32.SendMessageW(s_hwnd, 0x127, 1 | 1 << 16, 0); // no dotted focus frame until the keyboard is used
        Win32.ShowWindow(s_hwnd, 5);
        Win32.BringToFront(s_hwnd);
        Win32.SetFocus(Item((Id)Ok));
    }

    // ---- layout

    private static int Scale(int v, uint dpi) => (int)(v * dpi / 96);
    private static RectI Scale(RectI r, uint dpi) => new(Scale(r.L, dpi), Scale(r.T, dpi), Scale(r.R, dpi), Scale(r.B, dpi));

    private static nint Add(Kind kind, string cls, string text, uint style, int left, int y, int right, int height = Row, int id = 0)
    {
        nint hwnd = Win32.CreateWindowExW(0, cls, text, Win32.WS_CHILD | Win32.WS_VISIBLE | style, 0, 0, 0, 0, s_hwnd, id, Win32.GetModuleHandleW(0), 0);
        s_controls.Add(new Control(hwnd, new RectI(s_left + left, y, s_left + right, y + height), kind));
        return hwnd;
    }

    private static void CreateControls()
    {
        const uint tab = Win32.WS_TABSTOP, autoScroll = 0x80, readOnly = 0x800, digitsOnly = 0x2000, centred = 0x200, alignRight = 0x2, checkBox = 0x3, radio = 0x9, group = 0x20000;
        const int browse = Content - 72; // where the buttons beside the folders start
        int top = 0;
        s_controls.Clear();
        s_hotkeys.Clear();

        void Start(int column, int cardTop) => (s_left, top) = (Margin + Pad + column * Column, cardTop);
        int Y(int row) => top + PadY + row * Pitch;
        void Header(string text) => Add(Kind.Header, "STATIC", text, centred, 2 - Pad, top - Title - 4, Content, Title);
        void Text(string text, int row, int x = 0, int right = Label - 4, uint style = 0) => Add(Kind.Normal, "STATIC", text, centred | style, x, Y(row), right);
        nint Field(Id id, string text, uint style, int row, int x, int right) => Add(Kind.Field, "EDIT", text, style | tab, x, Y(row), right, Row, (int)id);
        void Button(int id, string text, uint style, int x, int y, int right) => Add(Kind.Normal, "BUTTON", text, style | tab, x, y, right, Row, id);
        void Check(Id id, string text, int row, bool on, uint style = 0, int step = 0, int steps = 4) =>
            Win32.SendMessageW(Add(Kind.Normal, "BUTTON", text, checkBox | tab | style, Label + step * Step, Y(row), Label + (step + steps) * Step, Row, (int)id), 0xF1, on ? 1 : 0, 0);
        void Radio(Id id, string text, uint style, int row, int x, int width, bool on, Kind kind = Kind.Normal) =>
            Win32.SendMessageW(Add(kind, "BUTTON", text, radio | tab | style, x, Y(row), x + width, Row, (int)id), 0xF1, on ? 1 : 0, 0);
        void Folder(Id id, Id button, string folder)
        {
            Text(Strings.Folder, 0);
            Field(id, folder, autoScroll, 0, Label, browse - 8);
            Button((int)button, Strings.Browse, 0, browse, Y(0), Content);
        }
        void HotkeyField(Id id, string label, int row, Hotkey value)
        {
            Text(label, row, right: Label + 2 * Step - 4);
            nint box = Field(id, value.ToString(), readOnly | autoScroll, row, Label + 2 * Step, Content);
            s_hotkeys[box] = value;
            s_editProc = Win32.SetWindowLongPtrW(box, -4, (nint)(delegate* unmanaged<nint, uint, nint, nint, nint>)&HotkeyProc);
        }

        Start(0, ShortcutsTop);
        Header(Strings.Shortcuts);
        HotkeyField(Id.Region, Strings.CaptureRegion, 0, s_settings.RegionHotkey);
        HotkeyField(Id.Screen, Strings.SaveScreen, 1, s_settings.ScreenHotkey);
        Start(1, ShortcutsTop);
        Add(Kind.Hint, "STATIC", Strings.ShortcutHint, centred | alignRight, 0, top - Title - 4, Content + Pad - 2, Title);
        HotkeyField(Id.Record, Strings.RecordScreen, 0, s_settings.RecordHotkey);
        HotkeyField(Id.Pause, Strings.PauseOrResume, 1, s_settings.PauseHotkey);

        Start(0, MediaTop);
        Header(Strings.SavingImages);
        Folder(Id.Folder, Id.Browse, s_settings.SaveFolder);
        Text(Strings.Format, 1);
        Radio(Id.Png, "PNG", group, 1, Label, Step, s_settings.Format == ImageFormat.Png);
        Radio(Id.Jpg, "JPG", 0, 1, Label + Step, 56, s_settings.Format == ImageFormat.Jpg);
        Text(Strings.JpegQuality, 1, Label + Step + 60, browse - 8, alignRight);
        Field(Id.Quality, s_settings.JpegQuality.ToString(), digitsOnly | group, 1, browse, Content);
        Text(Strings.WhenSaving, 2);
        Check(Id.Ask, Strings.AskWhereToSave, 2, s_settings.AskWhereToSave);
        Check(Id.Notify, Strings.NotifyAfterSave, 3, s_settings.NotifyAfterSave);
        Text(Strings.WhenCapturing, 4);
        Check(Id.Cursor, Strings.CaptureCursor, 4, s_settings.CaptureCursor);
        Check(Id.Taskbar, Strings.IncludeTaskbar, 5, s_settings.IncludeTaskbar);

        Start(1, MediaTop);
        var setup = s_settings.Recording;
        Header(Strings.Recording);
        Folder(Id.VideoFolder, Id.BrowseVideos, s_settings.VideoFolder);
        Text(Strings.FrameRate, 1);
        Radio(Id.Fps30, "30 fps", group, 1, Label, Step, setup.Fps != 60);
        Radio(Id.Fps60, "60 fps", 0, 1, Label + Step, Step, setup.Fps == 60);
        Text(Strings.Countdown, 2);
        for (int i = 0; i < RecordingSetup.Countdowns.Length; i++)
        {
            int seconds = RecordingSetup.Countdowns[i];
            Radio(Id.Countdown + i, seconds == 0 ? Strings.Off : Strings.Seconds(seconds), i == 0 ? group : 0, 2, Label + i * Step, Step, setup.Countdown == seconds);
        }
        Text(Strings.Sound, 3);
        Check(Id.SystemSound, Strings.ComputerSound, 3, setup.SystemSound, group, 0, 2);
        Check(Id.Microphone, Strings.Microphone, 3, setup.Microphone, 0, 2, 2);
        Text(Strings.Mouse, 4);
        Check(Id.Pointer, Strings.Pointer, 4, setup.Pointer, 0, 0, 2);
        Check(Id.ClickSound, Strings.ClickSound, 4, setup.ClickSound, 0, 2, 2);
        Text(Strings.WhenRecorded, 5);
        Check(Id.ShowVideo, Strings.ShowVideoInFolder, 5, s_settings.ShowVideoInFolder);

        Start(0, GeneralTop);
        Header(Strings.General);
        Text(Strings.LanguageLabel, 0);
        Id[] choices = [Id.Vietnamese, Id.English, Id.Japanese];
        Language[] languages = [Language.Vietnamese, Language.English, Language.Japanese];
        const int third = 4 * Step / 3;
        for (int i = 0; i < choices.Length; i++)
            Radio(choices[i], Strings.NameOf(languages[i]), i == 0 ? group : 0, 0, Label + i * third, third, s_settings.Language == languages[i], Kind.LanguageName);
        Start(1, GeneralTop);
        Text(Strings.StartUp, 0);
        Check(Id.AutoStart, Strings.StartWithWindows, 0, AutoStart.Enabled, group);

        const int edge = Content + Pad; // of the cards
        Button(Ok, "OK", 0x1, edge - 2 * 88 - 8, ButtonsTop, edge - 88 - 8);
        Button(Cancel, Strings.Cancel, 0, edge - 88, ButtonsTop, edge);
    }

    private static void ApplyDpi(uint dpi)
    {
        s_dpi = dpi;
        nint[] old = [s_font, s_headerFont, s_hintFont, s_textFont];
        nint Font(int size, int weight, string face) => Win32.CreateFontW(-Scale(size, dpi), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face);
        (s_font, s_headerFont, s_hintFont) = (Font(14, 400, Strings.LabelFace), Font(14, 600, Strings.LabelFace), Font(12, 400, Strings.LabelFace));
        s_textFont = Font(14, 400, Strings.TextFace);
        int line = TextPainter.LineHeight(Scale(14, dpi), typed: true);

        foreach (var (hwnd, rect, kind) in s_controls)
        {
            Win32.SendMessageW(hwnd, Win32.WM_SETFONT, kind switch { Kind.Header => s_headerFont, Kind.Hint => s_hintFont, Kind.Field or Kind.LanguageName => s_textFont, _ => s_font }, 1);
            var r = Scale(rect, dpi);
            if (kind == Kind.Field)
            {
                // The edit control is only as tall as its text and sits in the middle of the painted frame.
                Win32.SendMessageW(hwnd, 0xD3, 3, 0);
                int inset = Scale(TextInset, dpi);
                r = RectI.FromSize(r.L + inset, r.T + (r.Height - line) / 2, r.Width - 2 * inset, line);
            }
            Win32.MoveWindow(hwnd, r.L, r.T, r.Width, r.Height, 1);
        }
        foreach (nint font in old) if (font != 0) Win32.DeleteObject(font);
        Win32.InvalidateRect(s_hwnd, new RectI(0, 0, Scale(Width, dpi), Scale(Height, dpi)), 0);
    }

    // ---- painting

    private static void Paint(nint hwnd)
    {
        nint dc = Win32.BeginPaint(hwnd, out var ps);
        Win32.GetClientRect(hwnd, out var client);
        using (var buffer = new Bitmap32(client.Width, client.Height))
        {
            var s = buffer.AsSurface();
            s.Fill(client, Page);
            using (var g = new Graphics2D(s, edgeAligned: true))
            {
                int thin = Math.Max(1, Scale(1, s_dpi));
                foreach (var card in s_cards) Frame(g, Scale(card, s_dpi), Scale(8, s_dpi), thin, CardBorder);
                nint focus = Win32.GetFocus();
                foreach (var (box, rect, kind) in s_controls)
                    if (kind == Kind.Field) Frame(g, Scale(rect, s_dpi), Scale(4, s_dpi), box == focus ? 2 * thin : thin, box == focus ? FieldFocus : FieldBorder);
            }
            Win32.BitBlt(dc, 0, 0, client.Width, client.Height, buffer.Hdc, 0, 0, Win32.SRCCOPY);
        }
        Win32.EndPaint(hwnd, ps);
    }

    private static void Frame(in Graphics2D g, RectI r, int radius, int border, uint color)
    {
        g.RoundRect(r, radius, color);
        g.RoundRect(r.Inflate(-border), Math.Max(1, radius - border), Card);
    }

    /// <summary>Background for a control: the page for headers and the bottom buttons, white for all on a card.</summary>
    private static nint Background(nint dc, nint control)
    {
        Win32.SetBkMode(dc, 1);
        var c = s_controls.Find(c => c.Hwnd == control);
        if (c?.Kind == Kind.Hint) Win32.SetTextColor(dc, HintText);
        return c == null || Array.Exists(s_cards, card => card.Contains(c.Rect)) ? s_cardBrush : s_pageBrush;
    }

    private static Control? FieldAt(PointI p) => s_controls.Find(c => c.Kind == Kind.Field && Scale(c.Rect, s_dpi).Contains(p));

    private static void RepaintField(nint box)
    {
        if (s_controls.Find(c => c.Hwnd == box) is { Kind: Kind.Field } field) Win32.InvalidateRect(s_hwnd, Scale(field.Rect, s_dpi), 0);
    }

    // ---- behaviour

    private static nint Item(Id id)
    {
        foreach (var c in s_controls) if (Win32.GetDlgCtrlID(c.Hwnd) == (int)id) return c.Hwnd;
        return 0;
    }

    private static bool IsChecked(Id id) => Win32.SendMessageW(Item(id), 0xF0, 0, 0) == 1;

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        try
        {
            switch (msg)
            {
                case Win32.WM_COMMAND:
                    if (Win32.HiWord(wp) is 0x100 or 0x200) RepaintField(lp); // an edit box gained or lost the focus
                    else OnCommand((int)(wp & 0xFFFF));
                    return 0;
                case Win32.WM_ERASEBKGND: return 1;
                case Win32.WM_PAINT: Paint(hwnd); return 0;
                case Win32.WM_CTLCOLORSTATIC or Win32.WM_CTLCOLOREDIT or Win32.WM_CTLCOLORBTN: return Background(wp, lp);
                case Win32.WM_LBUTTONDOWN:
                    if (FieldAt(Win32.PointFrom(lp)) is { } field) Win32.SetFocus(field.Hwnd); // clicked beside the text
                    return 0;
                case Win32.WM_DPICHANGED:
                    var r = *(RectI*)lp;
                    Win32.SetWindowPos(hwnd, 0, r.L, r.T, r.Width, r.Height, 0x4 | 0x10);
                    ApplyDpi((uint)(wp & 0xFFFF));
                    return 0;
                case Win32.WM_CLOSE: Win32.DestroyWindow(hwnd); return 0;
                case Win32.WM_DESTROY:
                    s_hwnd = 0;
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

    private static void OnCommand(int id)
    {
        switch (id)
        {
            case Ok: if (Apply()) Win32.DestroyWindow(s_hwnd); break;
            case Cancel: Win32.DestroyWindow(s_hwnd); break;
            case (int)Id.Browse: Browse(Id.Folder); break;
            case (int)Id.BrowseVideos: Browse(Id.VideoFolder); break;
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
            Win32.MessageBoxW(s_hwnd, message, "SnapLite", 0x30);
            Win32.SetFocus(Item(id));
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
        s_settings.Recording = new RecordingSetup(
            Fps: IsChecked(Id.Fps60) ? 60 : 30, countdown,
            SystemSound: IsChecked(Id.SystemSound), Microphone: IsChecked(Id.Microphone),
            Pointer: IsChecked(Id.Pointer), ClickSound: IsChecked(Id.ClickSound));
        s_settings.ShowVideoInFolder = IsChecked(Id.ShowVideo);
        s_settings.SaveFolder = folder;
        s_settings.Format = IsChecked(Id.Jpg) ? ImageFormat.Jpg : ImageFormat.Png;
        s_settings.JpegQuality = quality;
        s_settings.AskWhereToSave = IsChecked(Id.Ask);
        s_settings.NotifyAfterSave = IsChecked(Id.Notify);
        s_settings.CaptureCursor = IsChecked(Id.Cursor);
        s_settings.IncludeTaskbar = IsChecked(Id.Taskbar);
        s_settings.Language = IsChecked(Id.English) ? Language.English : IsChecked(Id.Japanese) ? Language.Japanese : Language.Vietnamese;
        Strings.Language = s_settings.Language;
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
