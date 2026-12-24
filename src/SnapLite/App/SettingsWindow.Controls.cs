using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Recording;

namespace SnapLite.App;

// What is in the window, and where.
internal static unsafe partial class SettingsWindow
{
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
    private const int IconTop = 28, IconSize = 64; // on the page about SnapLite
    private const int StartButtonWidth = 112, BesideIcon = 34;
    // Of the texts, boxes and buttons of Windows.
    private const uint Tab = Win32.WS_TABSTOP, Group = 0x20000, CentredLine = 0x200, CentredText = 0x1, AutoScroll = 0x80, ReadOnly = 0x800, DigitsOnly = 0x2000,
        CheckBox = 0x3, Radio = 0x9, DefaultButton = 0x1;

    private enum Kind { Header, Label, Hint, Title, Paragraph, Field, Key, Button, Primary, Switch, Segment, Nav }

    /// <param name="Page">The page it is on, or <see cref="Always"/>.</param>
    /// <param name="First">Whether it is the first of the choices beside each other.</param>
    /// <param name="Place">The place it stands for, shown as a small picture instead of its text.</param>
    private sealed record Control(nint Hwnd, RectI Rect, Kind Kind, int Page, Glyph Icon = default, bool First = false, bool Last = false, bool OwnFont = false, StampPlace Place = default);
    private readonly record struct Card(RectI Rect, int Page, int Row);

    private static readonly List<Control> s_controls = [];
    private static readonly List<Card> s_cards = [];
    private static readonly List<(Glyph Glyph, RectI Rect)> s_icons = []; // only in the start window
    private static readonly (Id Id, Language Language)[] Languages = [(Id.Vietnamese, Language.Vietnamese), (Id.English, Language.English), (Id.Japanese, Language.Japanese)];
    private static nint s_font, s_boldFont, s_smallFont, s_titleFont, s_textFont;
    /// <summary>The page that gets the controls being made.</summary>
    private static int s_newPage;

    private static int Scale(int v, uint dpi) => (int)(v * dpi / 96);
    private static RectI Scale(RectI r, uint dpi) => new(Scale(r.L, dpi), Scale(r.T, dpi), Scale(r.R, dpi), Scale(r.B, dpi));

    private static void CreateControls()
    {
        s_controls.Clear();
        s_cards.Clear();
        s_icons.Clear();
        s_hotkeys.Clear();
        if (IsStart)
        {
            AddStartPage();
            return;
        }
        s_newPage = Always;
        (string Text, Glyph Icon)[] pages = [(Strings.SavingImages, Glyph.Image), (Strings.Recording, Glyph.Video), (Strings.Shortcuts, Glyph.Keyboard), (Strings.General, Glyph.Sliders), (Strings.About, Glyph.Info)];
        for (int i = 0; i < pages.Length; i++)
            Check(Add(Kind.Nav, "BUTTON", pages[i].Text, Radio | Tab | (i == 0 ? Group : 0), RectI.FromSize(8, Top + i * 40, NavWidth - 16, 36), (int)Id.Nav + i, pages[i].Icon), i == s_page);

        AddPicturesPage();
        AddRecordingPage();
        AddShortcutsPage();
        AddGeneralPage();
        AddAboutPage();

        s_newPage = Always;
        s_buttonsTop = Top + 2 * Caption + 11 * Row + CardGap + 14; // the tallest page
        int right = Left + CardWidth;
        Add(Kind.Primary, "BUTTON", Strings.SaveShort, DefaultButton | Tab | Group, RectI.FromSize(right - 2 * ButtonWidth - 8, s_buttonsTop, ButtonWidth, 32), Ok);
        Add(Kind.Button, "BUTTON", Strings.Cancel, Tab, RectI.FromSize(right - ButtonWidth, s_buttonsTop, ButtonWidth, 32), Cancel);
    }

    // ---- the pages

    private static void AddPicturesPage()
    {
        s_newPage = (int)SettingsPage.Pictures;
        AddCard(Strings.WhenSaving, 5);
        AddFolder(0, Id.Folder, Id.Browse, s_settings.SaveFolder);
        AddChoices(1, Strings.Format, 64, (Id.Png, "PNG", s_settings.Format == ImageFormat.Png), (Id.Jpg, "JPG", s_settings.Format == ImageFormat.Jpg));
        AddLabel(2, Strings.JpegQuality, InnerRight - 64);
        AddField(2, Id.Quality, s_settings.JpegQuality.ToString(), DigitsOnly | Group, InnerRight - 64, InnerRight);
        AddSwitch(3, Id.Ask, Strings.AskWhereToSave, s_settings.AskWhereToSave);
        AddSwitch(4, Id.Notify, Strings.NotifyAfterSave, s_settings.NotifyAfterSave);
        AddCard(Strings.WhenCapturing, 4);
        AddSwitch(0, Id.Cursor, Strings.CaptureCursor, s_settings.CaptureCursor);
        AddSwitch(1, Id.Taskbar, Strings.IncludeTaskbar, s_settings.IncludeTaskbar);
        AddSwitch(2, Id.Magnifier, Strings.ShowMagnifier, s_settings.Magnifier);
        AddPlaces(3, Id.ImageStamp, s_settings.ImageStamp);
    }

    private static void AddRecordingPage()
    {
        s_newPage = (int)SettingsPage.Recording;
        var setup = s_shownSetup = s_settings.Recording;
        AddCard(Strings.VideoFile, 6);
        AddFolder(0, Id.VideoFolder, Id.BrowseVideos, s_settings.VideoFolder);
        AddChoices(1, Strings.Format, 64, (Id.Mp4, "MP4", !setup.Gif), (Id.Gif, "GIF", setup.Gif));
        AddChoices(2, Strings.FrameRate, 64, (Id.Fps30, "30 fps", setup.Fps != 60), (Id.Fps60, "60 fps", setup.Fps == 60));
        AddChoices(3, Strings.Countdown, 64, Array.ConvertAll(RecordingSetup.Countdowns, seconds =>
            (Id.Countdown + Array.IndexOf(RecordingSetup.Countdowns, seconds), seconds == 0 ? Strings.Off : Strings.Seconds(seconds), setup.Countdown == seconds)));
        AddPlaces(4, Id.VideoStamp, setup.Stamp);
        AddSwitch(5, Id.ShowVideo, Strings.ShowVideoInFolder, s_settings.ShowVideoInFolder);
        AddCard(Strings.SoundAndMouse, 5);
        AddSwitch(0, Id.SystemSound, Strings.SystemSoundTip, setup.SystemSound);
        AddSwitch(1, Id.Microphone, Strings.MicrophoneTip, setup.Microphone);
        AddSwitch(2, Id.Pointer, Strings.PointerTip, setup.Pointer);
        AddSwitch(3, Id.ClickMark, Strings.ClickMarkTip, setup.ClickMark);
        AddSwitch(4, Id.ClickSound, Strings.ClickSoundTip, setup.ClickSound);
        EnableForFormat();
    }

    private static void AddShortcutsPage()
    {
        s_newPage = (int)SettingsPage.Shortcuts;
        AddCard(Strings.Shortcuts, 4);
        AddHotkey(0, Id.Region, Strings.CaptureRegion, s_settings.RegionHotkey);
        AddHotkey(1, Id.Screen, Strings.CaptureScreen, s_settings.ScreenHotkey);
        AddHotkey(2, Id.Record, Strings.RecordScreen, s_settings.RecordHotkey);
        AddHotkey(3, Id.Pause, Strings.PauseOrResume, s_settings.PauseHotkey);
        Add(Kind.Hint, "STATIC", Strings.ShortcutHint, 0, RectI.FromSize(Left + 2, s_cards[^1].Rect.B + 8, CardWidth - 4, 20));
    }

    private static void AddGeneralPage()
    {
        s_newPage = (int)SettingsPage.General;
        AddCard(Strings.General, 3);
        AddLanguages(0, 112);
        AddChoices(1, Strings.Theme, 112,
            (Id.Theme, Strings.ThemeSystem, s_settings.Theme == ThemeChoice.System),
            (Id.Theme + 1, Strings.ThemeLight, s_settings.Theme == ThemeChoice.Light),
            (Id.Theme + 2, Strings.ThemeDark, s_settings.Theme == ThemeChoice.Dark));
        AddSwitch(2, Id.AutoStart, Strings.StartWithWindows, AutoStart.Enabled);
    }

    private static void AddAboutPage()
    {
        s_newPage = (int)SettingsPage.About;
        int beside = Left + 84;
        Add(Kind.Title, "STATIC", $"SnapLite {typeof(SettingsWindow).Assembly.GetName().Version!.ToString(3)}", CentredLine, RectI.FromSize(beside, IconTop, 300, 34));
        Add(Kind.Hint, "STATIC", Strings.AboutText, 0, RectI.FromSize(beside, IconTop + 36, 300, 20));
        Add(Kind.Paragraph, "STATIC", Strings.Privacy, 0, RectI.FromSize(Left, IconTop + 84, CardWidth, 48));
        Add(Kind.Button, "BUTTON", Strings.Website, Tab | Group, RectI.FromSize(Left, IconTop + 142, 128, 32), (int)Id.Website);
        Add(Kind.Button, "BUTTON", Strings.LatestVersion, Tab, RectI.FromSize(Left + 136, IconTop + 142, 128, 32), (int)Id.Releases);
    }

    private static void AddStartPage()
    {
        const uint noPrefix = 0x80, endEllipsis = 0x4000, pathEllipsis = 0x8000;
        s_newPage = StartPage;
        int title = Left + StartIconSize + 16, right = Left + CardWidth, besideButton = InnerRight - StartButtonWidth - 8;
        Add(Kind.Title, "STATIC", Strings.StartTitle, CentredLine, new RectI(title, StartIconTop - 4, right, StartIconTop + 26));
        Add(Kind.Hint, "STATIC", Strings.StartKeepsRunning, 0, RectI.FromSize(title, StartIconTop + 27, CardWidth - StartIconSize - 16, 20));

        AddCard(null, s_taken == "" ? 2 : 3);
        AddShortcut(0, Glyph.Region, Strings.CaptureRegion, s_settings.RegionHotkey);
        AddShortcut(1, Glyph.Video, Strings.RecordScreen, s_settings.RecordHotkey);
        if (s_taken != "")
        {
            AddIcon(2, Glyph.Info);
            Add(Kind.Label, "STATIC", Strings.TakenByOther(s_taken), CentredLine | endEllipsis, InRow(2, Inner + BesideIcon, besideButton));
            Add(Kind.Button, "BUTTON", Strings.ChangeShortcut, Tab | Group, InRow(2, InnerRight - StartButtonWidth, InnerRight), (int)Id.ChangeShortcut);
        }
        AddCard(null, 2, TallRow);
        AddTwoLines(0, Glyph.Pin, Strings.WhereIcon, Strings.WhereIconHint, InnerRight, noPrefix);
        AddTwoLines(1, Glyph.Folder, Strings.NothingInstalled, Strings.ThisFile(Environment.ProcessPath ?? ""), besideButton, noPrefix | pathEllipsis);
        Add(Kind.Button, "BUTTON", Strings.ShowFile, Tab | Group, InRow(1, InnerRight - StartButtonWidth, InnerRight), (int)Id.ShowFile);
        AddCard(null, 3);
        AddLanguages(0, 92);
        AddSwitch(1, Id.AutoStart, Strings.StartWithWindows, AutoStart.Enabled);
        AddSwitch(2, Id.ShowStart, Strings.ShowThisWindow, s_settings.ShowStartWindow);

        s_buttonsTop = s_cards[^1].Rect.B + 14;
        Add(Kind.Button, "BUTTON", Strings.Customize, Tab | Group, RectI.FromSize(right - 2 * StartButtonWidth - 8, s_buttonsTop, StartButtonWidth, 32), (int)Id.Customize);
        Add(Kind.Primary, "BUTTON", Strings.TryCapture, DefaultButton | Tab, RectI.FromSize(right - StartButtonWidth, s_buttonsTop, StartButtonWidth, 32), Ok);
    }

    // ---- what pages are made of

    private static nint Add(Kind kind, string cls, string text, uint style, RectI rect, int id = 0, Glyph icon = default, bool first = false, bool last = false, bool ownFont = false, StampPlace place = default)
    {
        nint hwnd = Win32.CreateWindowExW(0, cls, text, Win32.WS_CHILD | (s_newPage == Always ? Win32.WS_VISIBLE : 0) | style, 0, 0, 0, 0, s_hwnd, id, Win32.GetModuleHandleW(0), 0);
        s_controls.Add(new Control(hwnd, rect, kind, s_newPage, icon, first, last, ownFont, place));
        return hwnd;
    }

    private static void Check(nint button, bool on) => Win32.SendMessageW(button, SetCheck, on ? 1 : 0, 0);

    /// <summary>Starts a card, under the last one of the page. What is added to a row goes on it.</summary>
    private static void AddCard(string? title, int rows, int rowHeight = Row)
    {
        int top = s_cards.Count > 0 && s_cards[^1].Page == s_newPage ? s_cards[^1].Rect.B + CardGap : IsStart ? StartIconTop + StartIconSize + 16 : Top;
        if (title != null)
        {
            Add(Kind.Header, "STATIC", title, CentredLine, new RectI(Left + 2, top, Left + CardWidth, top + Caption));
            top += Caption;
        }
        s_cards.Add(new Card(RectI.FromSize(Left, top, CardWidth, rows * rowHeight), s_newPage, rowHeight));
    }

    /// <summary>The place for a control in a row of the current card.</summary>
    private static RectI InRow(int row, int left, int right, int height = Line)
    {
        var card = s_cards[^1];
        int middle = card.Rect.T + row * card.Row + card.Row / 2;
        return new(left, middle - height / 2, right, middle + height / 2);
    }

    /// <summary>It ends before what it belongs to: Windows would paint it over that.</summary>
    private static void AddLabel(int row, string text, int right) => Add(Kind.Label, "STATIC", text, CentredLine, InRow(row, Inner, right - 8));

    private static nint AddField(int row, Id id, string text, uint style, int left, int right) => Add(Kind.Field, "EDIT", text, style | Tab, InRow(row, left, right), (int)id);

    private static void AddSwitch(int row, Id id, string text, bool on) =>
        Check(Add(Kind.Switch, "BUTTON", text, CheckBox | Tab | Group, InRow(row, Inner, InnerRight, Row - 4), (int)id), on);

    private static void AddChoices(int row, string label, int width, params ReadOnlySpan<(Id Id, string Text, bool On)> choices)
    {
        AddLabel(row, label, InnerRight - choices.Length * width);
        for (int i = 0; i < choices.Length; i++)
        {
            int left = InnerRight - (choices.Length - i) * width;
            Check(Add(Kind.Segment, "BUTTON", choices[i].Text, Radio | Tab | (i == 0 ? Group : 0), InRow(row, left, left + width), (int)choices[i].Id,
                first: i == 0, last: i == choices.Length - 1, ownFont: choices[i].Id is Id.Vietnamese or Id.English or Id.Japanese), choices[i].On);
        }
    }

    private static void AddLanguages(int row, int width) =>
        AddChoices(row, Strings.LanguageLabel, width, Array.ConvertAll(Languages, l => (l.Id, Strings.NameOf(l.Language), s_settings.Language == l.Language)));

    private static void AddPlaces(int row, Id id, StampPlace chosen)
    {
        string[] names = [Strings.Off, Strings.TopLeft, Strings.TopMiddle, Strings.TopRight, Strings.BottomLeft, Strings.BottomMiddle, Strings.BottomRight];
        const int offWidth = 64;
        int left = InnerRight - offWidth - (names.Length - 1) * PlaceWidth;
        AddLabel(row, Strings.AddDateAndTime, left);
        for (int i = 0; i < names.Length; i++)
        {
            int width = i == 0 ? offWidth : PlaceWidth;
            Check(Add(Kind.Segment, "BUTTON", names[i], Radio | Tab | (i == 0 ? Group : 0), InRow(row, left, left + width), (int)id + i,
                first: i == 0, last: i == names.Length - 1, place: (StampPlace)i), (int)chosen == i);
            left += width;
        }
    }

    private static void AddFolder(int row, Id id, Id browse, string folder)
    {
        AddLabel(row, Strings.Folder, FieldLeft);
        AddField(row, id, folder, AutoScroll | Group, FieldLeft, InnerRight - BrowseWidth - 8);
        Add(Kind.Button, "BUTTON", Strings.Browse, Tab, InRow(row, InnerRight - BrowseWidth, InnerRight), (int)browse);
    }

    private static void AddHotkey(int row, Id id, string label, Hotkey value)
    {
        int left = InnerRight - 196;
        AddLabel(row, label, left);
        nint box = AddField(row, id, value.ToString(), ReadOnly | AutoScroll | Group, left, InnerRight);
        s_hotkeys[box] = value;
        s_editProc = Win32.SetWindowLongPtrW(box, -4, (nint)(delegate* unmanaged<nint, uint, nint, nint, nint>)&HotkeyProc);
    }

    // ---- only in the start window

    private static void AddIcon(int row, Glyph glyph) => s_icons.Add((glyph, InRow(row, Inner - 4, Inner + 20, 24)));

    private static void AddShortcut(int row, Glyph glyph, string text, Hotkey key)
    {
        string keys = key.IsSet ? key.ToString() : Strings.NoShortcut;
        int left = InnerRight - TextPainter.MeasureWidth(keys, 14) - 22;
        AddIcon(row, glyph);
        Add(Kind.Label, "STATIC", text, CentredLine, InRow(row, Inner + BesideIcon, left - 8));
        Add(Kind.Key, "STATIC", keys, CentredLine | CentredText, InRow(row, left, InnerRight, 26));
    }

    private static void AddTwoLines(int row, Glyph glyph, string text, string hint, int right, uint hintStyle)
    {
        var r = InRow(row, Inner + BesideIcon, right, 40);
        AddIcon(row, glyph);
        Add(Kind.Label, "STATIC", text, CentredLine, r with { B = r.T + 21 });
        Add(Kind.Hint, "STATIC", hint, hintStyle, r with { T = r.T + 22 });
    }

    // ---- sizes and fonts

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
}
