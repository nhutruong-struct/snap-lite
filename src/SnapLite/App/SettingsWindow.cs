using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Recording;

namespace SnapLite.App;

internal enum SettingsPage { Pictures, Recording, Shortcuts, General, About }

/// <summary>
/// The settings: a list of pages on the left, one page at a time on the right. Everything that can be operated is a
/// standard Windows control, so the keyboard and screen readers work as everywhere; only their looks are drawn here.
/// </summary>
internal static unsafe class SettingsWindow
{
    private const string ClassName = "SnapLite.Settings";
    private const uint Style = Win32.WS_POPUP | Win32.WS_CAPTION | Win32.WS_SYSMENU | Win32.WS_CLIPCHILDREN;
    private const int Ok = 1, Cancel = 2, Always = -1;
    private enum Id { Region = 100, Screen, Folder, Browse, Png, Jpg, Quality, Ask, Cursor, Notify, AutoStart, Vietnamese, English, Japanese, Taskbar, Record, Pause,
        VideoFolder, BrowseVideos, Fps30, Fps60, SystemSound, Microphone, Pointer, ClickSound, ShowVideo, Mp4, Gif, ClickMark, Magnifier, Website, Releases,
        Countdown = 200, // and one for each of RecordingSetup.Countdowns
        Theme = 210,     // and one for each ThemeChoice
        Nav = 220 }      // and one for each SettingsPage

    // Layout in 96-dpi pixels. A page is one or two cards; every row of a card has its text on the left and what
    // can be changed on the right, so all pages line up.
    private const int NavWidth = 184, Margin = 20, CardWidth = 508, Pad = 16, Left = NavWidth + Margin, Inner = Left + Pad, InnerRight = Left + CardWidth - Pad;
    private const int Row = 36, Line = 28, Caption = 22, Top = 12, CardGap = 10, TextInset = 9;
    private const int Width = Left + CardWidth + Margin, ButtonsTop = Top + 2 * (Caption + 5 * Row) + CardGap + 14, Height = ButtonsTop + 32 + 16;
    private const int BrowseWidth = 84, FieldLeft = Inner + 104, ButtonWidth = 96;

    private enum Kind { Header, Label, Hint, Title, Paragraph, Field, Button, Primary, Switch, Segment, Nav }

    /// <param name="Page">The page it is on, or <see cref="Always"/>.</param>
    /// <param name="First">Whether it is the first of the choices beside each other.</param>
    private sealed record Control(nint Hwnd, RectI Rect, Kind Kind, int Page, Glyph Icon = default, bool First = false, bool Last = false, bool OwnFont = false);
    private readonly record struct Card(RectI Rect, int Page);

    private static readonly List<Control> s_controls = [];
    private static readonly List<Card> s_cards = [];
    private static readonly Dictionary<nint, Hotkey> s_hotkeys = [];
    private static nint s_hwnd, s_font, s_boldFont, s_smallFont, s_titleFont, s_textFont, s_editProc;
    private static nint s_pageBrush, s_cardBrush, s_fieldBrush;
    private static uint s_dpi = 96;
    private static int s_page;
    private static bool s_registered;
    private static Settings s_settings = new();
    private static RecordingSetup s_shownSetup;
    private static Action? s_onClosed;

    public static bool IsOpen => s_hwnd != 0;

    public static bool HandleDialogMessage(in Msg msg) => s_hwnd != 0 && Win32.IsDialogMessageW(s_hwnd, msg) != 0;

    public static void Open(Settings settings, Action onClosed, SettingsPage page = SettingsPage.Pictures)
    {
        if (s_hwnd != 0)
        {
            Win32.BringToFront(s_hwnd);
            if (page != SettingsPage.Pictures) ShowPage((int)page);
            return;
        }
        s_settings = settings;
        s_onClosed = onClosed;
        s_page = (int)page;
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
        s_hwnd = Win32.CreateWindowExW(0, ClassName, Strings.SettingsTitle, Style, info.Work.L, info.Work.T, 100, 100, 0, 0, Win32.GetModuleHandleW(0), 0);
        ApplyTheme();
        CreateControls();
        uint dpi = Win32.GetDpiForWindow(s_hwnd);
        var frame = new RectI(0, 0, Scale(Width, dpi), Scale(Height, dpi));
        Win32.AdjustWindowRectExForDpi(ref frame, Style, 0, 0, dpi);
        int x = (info.Work.L + info.Work.R - frame.Width) / 2, y = Math.Max(info.Work.T, (info.Work.T + info.Work.B - frame.Height) / 2);
        Win32.SetWindowPos(s_hwnd, 0, x, y, frame.Width, frame.Height, 0x4);
        ApplyDpi(dpi);
        ShowPage(s_page);
        Win32.SendMessageW(s_hwnd, 0x127, 1 | 1 << 16, 0); // no focus frame until the keyboard is used
        Win32.ShowWindow(s_hwnd, 5);
        Win32.BringToFront(s_hwnd);
        Win32.SetFocus(Item(Id.Nav + s_page));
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
        s_hotkeys.Clear();

        nint Add(Kind kind, string cls, string text, uint style, RectI rect, int id = 0, Glyph icon = default, bool first = false, bool last = false, bool ownFont = false)
        {
            nint hwnd = Win32.CreateWindowExW(0, cls, text, Win32.WS_CHILD | (page == Always ? Win32.WS_VISIBLE : 0) | style, 0, 0, 0, 0, s_hwnd, id, Win32.GetModuleHandleW(0), 0);
            s_controls.Add(new Control(hwnd, rect, kind, page, icon, first, last, ownFont));
            return hwnd;
        }

        // The place for a control in a row of the current card.
        RectI At(int row, int left, int right, int height = Line) => new(left, top + row * Row + (Row - height) / 2, right, top + row * Row + (Row + height) / 2);
        void Page(SettingsPage p) => (page, top) = ((int)p, Top);
        void NewCard(string? title, int rows)
        {
            if (s_cards.Count > 0 && s_cards[^1].Page == page) top = s_cards[^1].Rect.B + CardGap;
            if (title != null) Add(Kind.Header, "STATIC", title, centred, new RectI(Left + 2, top, Left + CardWidth, top + Caption));
            if (title != null) top += Caption;
            s_cards.Add(new Card(RectI.FromSize(Left, top, CardWidth, rows * Row), page));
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
        void Folder(int row, Id id, Id browse, string folder)
        {
            Label(row, Strings.Folder, FieldLeft);
            Field(row, id, folder, autoScroll | group, FieldLeft, InnerRight - BrowseWidth - 8);
            Add(Kind.Button, "BUTTON", Strings.Browse, tab, At(row, InnerRight - BrowseWidth, InnerRight), (int)browse);
        }
        void HotkeyField(int row, Id id, string label, Hotkey value)
        {
            const int left = InnerRight - 196;
            Label(row, label, left);
            nint box = Field(row, id, value.ToString(), readOnly | autoScroll | group, left, InnerRight);
            s_hotkeys[box] = value;
            s_editProc = Win32.SetWindowLongPtrW(box, -4, (nint)(delegate* unmanaged<nint, uint, nint, nint, nint>)&HotkeyProc);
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
        NewCard(Strings.WhenCapturing, 3);
        Switch(0, Id.Cursor, Strings.CaptureCursor, s_settings.CaptureCursor);
        Switch(1, Id.Taskbar, Strings.IncludeTaskbar, s_settings.IncludeTaskbar);
        Switch(2, Id.Magnifier, Strings.ShowMagnifier, s_settings.Magnifier);

        Page(SettingsPage.Recording);
        var setup = s_shownSetup = s_settings.Recording;
        NewCard(Strings.VideoFile, 5);
        Folder(0, Id.VideoFolder, Id.BrowseVideos, s_settings.VideoFolder);
        Choices(1, Strings.Format, 64, (Id.Mp4, "MP4", !setup.Gif), (Id.Gif, "GIF", setup.Gif));
        Choices(2, Strings.FrameRate, 64, (Id.Fps30, "30 fps", setup.Fps != 60), (Id.Fps60, "60 fps", setup.Fps == 60));
        Choices(3, Strings.Countdown, 64, Array.ConvertAll(RecordingSetup.Countdowns, seconds =>
            (Id.Countdown + Array.IndexOf(RecordingSetup.Countdowns, seconds), seconds == 0 ? Strings.Off : Strings.Seconds(seconds), setup.Countdown == seconds)));
        Switch(4, Id.ShowVideo, Strings.ShowVideoInFolder, s_settings.ShowVideoInFolder);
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
        HotkeyField(1, Id.Screen, Strings.SaveScreen, s_settings.ScreenHotkey);
        HotkeyField(2, Id.Record, Strings.RecordScreen, s_settings.RecordHotkey);
        HotkeyField(3, Id.Pause, Strings.PauseOrResume, s_settings.PauseHotkey);
        Add(Kind.Hint, "STATIC", Strings.ShortcutHint, 0, RectI.FromSize(Left + 2, s_cards[^1].Rect.B + 8, CardWidth - 4, 20));

        Page(SettingsPage.General);
        NewCard(Strings.General, 3);
        Choices(0, Strings.LanguageLabel, 92,
            (Id.Vietnamese, Strings.NameOf(Language.Vietnamese), s_settings.Language == Language.Vietnamese),
            (Id.English, Strings.NameOf(Language.English), s_settings.Language == Language.English),
            (Id.Japanese, Strings.NameOf(Language.Japanese), s_settings.Language == Language.Japanese));
        Choices(1, Strings.Theme, 116,
            (Id.Theme, Strings.ThemeSystem, s_settings.Theme == ThemeChoice.System),
            (Id.Theme + 1, Strings.ThemeLight, s_settings.Theme == ThemeChoice.Light),
            (Id.Theme + 2, Strings.ThemeDark, s_settings.Theme == ThemeChoice.Dark));
        Switch(2, Id.AutoStart, Strings.StartWithWindows, AutoStart.Enabled);

        Page(SettingsPage.About);
        const int beside = Left + 84;
        Add(Kind.Title, "STATIC", $"SnapLite {typeof(SettingsWindow).Assembly.GetName().Version!.ToString(3)}", centred, RectI.FromSize(beside, IconTop, 300, 34));
        Add(Kind.Hint, "STATIC", Strings.AboutText, 0, RectI.FromSize(beside, IconTop + 36, 300, 20));
        Add(Kind.Paragraph, "STATIC", Strings.Privacy, 0, RectI.FromSize(Left, IconTop + 84, CardWidth, 48));
        Add(Kind.Button, "BUTTON", Strings.Website, tab | group, RectI.FromSize(Left, IconTop + 142, 128, 32), (int)Id.Website);
        Add(Kind.Button, "BUTTON", Strings.LatestVersion, tab, RectI.FromSize(Left + 136, IconTop + 142, 128, 32), (int)Id.Releases);

        page = Always;
        const int right = Left + CardWidth;
        Add(Kind.Primary, "BUTTON", Strings.SaveShort, 0x1 | tab | group, RectI.FromSize(right - 2 * ButtonWidth - 8, ButtonsTop, ButtonWidth, 32), Ok);
        Add(Kind.Button, "BUTTON", Strings.Cancel, tab, RectI.FromSize(right - ButtonWidth, ButtonsTop, ButtonWidth, 32), Cancel);
    }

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
        (s_titleFont, s_textFont) = (Font(22, 600, Strings.TextFace), Font(14, 400, Strings.TextFace));
        int line = TextPainter.LineHeight(Scale(14, dpi), typed: true);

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
                r = RectI.FromSize(r.L + inset, r.T + (r.Height - line) / 2, r.Width - 2 * inset, line);
            }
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

    /// <summary>Takes over the colours: when the window opens, and when Windows changes between light and dark.</summary>
    private static void ApplyTheme()
    {
        var p = Appearance.Colors;
        foreach (nint brush in (ReadOnlySpan<nint>)[s_pageBrush, s_cardBrush, s_fieldBrush]) if (brush != 0) Win32.DeleteObject(brush);
        (s_pageBrush, s_cardBrush, s_fieldBrush) = (Win32.CreateSolidBrush(ColorRef(p.Page)), Win32.CreateSolidBrush(ColorRef(p.Card)), Win32.CreateSolidBrush(ColorRef(p.Field)));
        Appearance.ApplyToTitleBar(s_hwnd, ColorRef(p.Side));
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
            s.Fill(client with { R = Scale(NavWidth, s_dpi) }, p.Side);
            int thin = Math.Max(1, Scale(1, s_dpi));
            using (var g = new Graphics2D(s, edgeAligned: true))
            {
                foreach (var card in s_cards) if (card.Page == s_page) g.RoundRect(Scale(card.Rect, s_dpi), Scale(8, s_dpi), p.Card, p.Border);
                nint focus = Win32.GetFocus();
                foreach (var c in s_controls)
                {
                    if (c.Kind != Kind.Field || c.Page != s_page) continue;
                    var r = Scale(c.Rect, s_dpi);
                    int border = c.Hwnd == focus ? 2 * thin : thin, radius = Scale(6, s_dpi);
                    g.RoundRect(r, radius, c.Hwnd == focus ? p.Accent : p.FieldBorder);
                    g.RoundRect(r.Inflate(-border), Math.Max(1, radius - border), p.Field);
                }
            }
            foreach (var card in s_cards)
                for (int y = card.Rect.T + Row; card.Page == s_page && y < card.Rect.B; y += Row)
                    s.Fill(RectI.FromSize(Scale(Inner, s_dpi), Scale(y, s_dpi), Scale(InnerRight, s_dpi) - Scale(Inner, s_dpi), thin), p.Border);
            if (s_page == (int)SettingsPage.About)
            {
                int size = Scale(IconSize, s_dpi);
                nint icon = Win32.LoadAppIcon(size);
                Win32.DrawIconEx(buffer.Hdc, Scale(Left, s_dpi), Scale(IconTop, s_dpi), icon, size, size, 0, 0, 3);
                Win32.DestroyIcon(icon);
            }
            Win32.GdiFlush();
            Win32.BitBlt(dc, 0, 0, client.Width, client.Height, buffer.Hdc, 0, 0, Win32.SRCCOPY);
        }
        Win32.EndPaint(hwnd, ps);
    }

    /// <summary>Colours for the texts and boxes, which Windows draws.</summary>
    private static nint Background(nint dc, nint control)
    {
        var p = Appearance.Colors;
        var c = s_controls.Find(c => c.Hwnd == control);
        Win32.SetTextColor(dc, ColorRef(c?.Kind is Kind.Hint or Kind.Header ? p.TextDim : p.Text));
        var (color, brush) = c?.Kind switch
        {
            Kind.Field => (p.Field, s_fieldBrush),
            Kind.Label => (p.Card, s_cardBrush),
            _ => (p.Page, s_pageBrush),
        };
        Win32.SetBkColor(dc, ColorRef(color));
        return brush;
    }

    /// <summary>Draws a button, switch or choice instead of Windows. Returns whether it did.</summary>
    private static bool DrawControl(in CustomDraw info)
    {
        nint hwnd = info.Header.Hwnd;
        if (s_controls.Find(c => c.Hwnd == hwnd) is not { } c) return false;
        const int isChecked = 1, pressed = 4, focused = 8, hot = 0x200, queryUiState = 0x129, styleIndex = -16, disabled = 0x08000000;
        int state = (int)Win32.SendMessageW(hwnd, 0xF2, 0, 0);
        bool on = (state & isChecked) != 0, hover = (state & (hot | pressed)) != 0, enabled = (Win32.GetWindowLongPtrW(hwnd, styleIndex) & disabled) == 0;
        var p = Appearance.Colors;
        Win32.GetClientRect(hwnd, out var r);
        if (r.IsEmpty) return true;
        int D(int v) => Scale(v, s_dpi);

        using var buffer = new Bitmap32(r.Width, r.Height);
        var s = buffer.AsSurface();
        s.Fill(r, c.Kind == Kind.Nav ? p.Side : Array.Exists([.. s_cards], card => card.Page == c.Page && card.Rect.Contains(c.Rect)) ? p.Card : p.Page);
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
                    if (on) g.RoundRect(r.Inflate(-D(3)), D(5), enabled ? p.Accent : p.Hover);
                    else if (hover && enabled) g.RoundRect(r.Inflate(-D(3)), D(5), p.Hover);
                    if (on && enabled) ink = p.OnAccent;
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
            if ((state & focused) != 0 && (Win32.SendMessageW(hwnd, queryUiState, 0, 0) & 1) == 0)
                g.RoundFrame(c.Kind == Kind.Primary || (c.Kind == Kind.Segment && on) ? p.Text : p.Accent, D(2), D(1), D(1), r.Width - D(2), r.Height - D(2), D(5));
        }
        DrawText(buffer.Hdc, Win32.GetText(hwnd), text, FontOf(c), ink, centred);
        Win32.GdiFlush();
        Win32.BitBlt(info.Dc, info.Rect.L, info.Rect.T, r.Width, r.Height, buffer.Hdc, 0, 0, Win32.SRCCOPY);
        return true;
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
            Win32.TextOutW(dc, centred ? r.L + (r.Width - size.W) / 2 : r.L, r.T + (r.Height - size.H) / 2, c, text.Length);
        }
        Win32.SelectObject(dc, old);
    }

    private static Control? FieldAt(PointI p) => s_controls.Find(c => c.Kind == Kind.Field && c.Page == s_page && Scale(c.Rect, s_dpi).Contains(p));

    private static void RepaintField(nint box)
    {
        if (s_controls.Find(c => c.Hwnd == box) is { Kind: Kind.Field } field) Repaint(field.Rect);
    }

    // ---- behaviour

    private const uint SetCheck = 0xF1;

    private static nint Item(Id id)
    {
        foreach (var c in s_controls) if (Win32.GetDlgCtrlID(c.Hwnd) == (int)id) return c.Hwnd;
        return 0;
    }

    private static bool IsChecked(Id id) => Win32.SendMessageW(Item(id), 0xF0, 0, 0) == 1;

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
            case (int)Id.Mp4 or (int)Id.Gif: EnableForFormat(); break;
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
            Pointer: IsChecked(Id.Pointer), ClickMark: IsChecked(Id.ClickMark), ClickSound: IsChecked(Id.ClickSound), Gif: IsChecked(Id.Gif));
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
        s_settings.Language = IsChecked(Id.English) ? Language.English : IsChecked(Id.Japanese) ? Language.Japanese : Language.Vietnamese;
        s_settings.Theme = IsChecked(Id.Theme + 1) ? ThemeChoice.Light : IsChecked(Id.Theme + 2) ? ThemeChoice.Dark : ThemeChoice.System;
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
