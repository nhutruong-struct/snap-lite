using System.Reflection;
using System.Runtime.InteropServices;
using System.Text.Json;
using SnapLite;
using SnapLite.App;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.IntroVideo;
using SnapLite.Overlay;
using SnapLite.Recording;

[assembly: System.Runtime.CompilerServices.DisableRuntimeMarshalling]

// Plays the script below against the app's own overlay, recording bar and settings window, and saves what they draw.
//
//   SnapLite.IntroVideo <folder> <en|vi>
//
// The folder has the desktops that scene.html draws, as rows of BGRA pixels: report.raw, and menu.raw with a menu open.
// It gets the pictures, and clips.js with what happens in every frame.
string folder = args[0];
bool vietnamese = args[1] == "vi";
Strings.Language = vietnamese ? Language.Vietnamese : Language.English;

string report = Path.Combine(folder, "report.raw"), menu = Path.Combine(folder, "menu.raw");
// Where things are in scene.html.
RectI app = new(120, 110, 1670, 930), side = new(120, 166, 530, 930), document = new(530, 166, 1670, 930), chart = new(562, 282, 1638, 600), exportMenu = new(1330, 236, 1640, 482);
(RectI, RectI[]) window = (app, [side, document, chart]);
var clips = new Dictionary<string, object>();

// ---- choosing, then every drawing tool
{
    var c = new OverlayClip(folder, "capture", report, new(1180, 1000), [window]);
    c.Wait(.5);
    c.Say("point");
    c.Move(400, 640, .9);
    c.Wait(.7);
    c.Move(1010, 470, .8);
    c.Wait(.7);
    c.Say("wheel");
    c.Wait(.3);
    c.Wheel(1); c.Wait(.6);
    c.Wheel(1); c.Wait(.6);
    c.Wheel(-1); c.Wait(.35);
    c.Wheel(-1); c.Wait(.6);
    c.Say("whole");
    c.Wait(.4);
    c.Key('A'); c.Wait(.8); c.Back();
    c.Wait(.15);
    c.Key('F'); c.Wait(.8); c.Back();
    c.Wait(.15);
    c.Key('W'); c.Wait(.9); c.Back();

    c.Say("color");
    c.Look(1.32, 1392, 420);
    c.Move(1392, 470, .9);
    c.Wait(.7);
    c.Key('C');
    c.Wait(1);
    c.Say("drag");
    c.Look(1);
    c.Move(530, 166, .9);
    c.Wait(.25);
    c.Drag(1480, 850, 1.3);
    c.Wait(.3);
    c.Drag(1669, 929, .7); // by its corner, to the edge of the window
    c.Wait(.4);

    c.Say("mark");
    c.Look(1.12, 1100, 640);
    c.Click(ButtonId.Box, .8);
    c.Move(1322, 350, .5);
    c.Drag(1456, 592, .6);
    c.Say("arrow");
    c.Wait(.3);
    c.Key('A');
    c.Move(vietnamese ? 1140 : 1110, 336, .45);
    c.Drag(1306, 384, .5);
    c.Key('T');
    c.Move(vietnamese ? 864 : 858, 326, .5);
    c.Click();
    c.Type(vietnamese ? "Cao nhất tuần" : "Best day yet", .9);
    c.Wait(.4);

    c.Say("style");
    c.Click(ButtonId.Ellipse, .7); // which also ends the text
    c.Wait(.1);
    c.Click(ButtonId.Color, .5);
    c.Wait(.25);
    c.Pick(5, .45);
    c.Wait(.2);
    c.Wheel(1); c.Wait(.12); c.Wheel(1); c.Wait(.25);
    c.Move(546, 184, .6);
    c.Drag(652, 254, .5);
    c.Say("more");
    c.Wait(.3);
    c.Key('L');
    c.Move(676, 250, .3);
    c.Drag(vietnamese ? 1030 : 960, 252, .45, shift: true);
    c.Key('P');
    c.Move(1500, 692, .55);
    c.Draw([(1516, 712), (1550, 668)], .4);
    c.Say("marker");
    c.Key('H');
    c.Move(584, 748, .6);
    c.Drag(800, 748, .5, shift: true);
    c.Say("steps");
    c.Key('N');
    c.Move(1391, 500, .6); c.Click(); c.Wait(.12);
    c.Move(1536, 500, .4); c.Click(); c.Wait(.12);
    c.Move(1246, 500, .5); c.Click(); c.Wait(.25);
    c.Say("blur");
    c.Key('B');
    c.Move(892, 668, .6);
    c.Drag(1236, 886, .8);
    c.Wait(.45);
    c.Say("undo");
    c.Wait(.3);
    c.Ctrl('Z'); c.Wait(.35);
    c.Ctrl('Z'); c.Wait(.35);
    c.Ctrl('Y'); c.Wait(.3);
    c.Ctrl('Y'); c.Wait(.5);
    c.Look(1);
    c.Say("copy");
    c.Wait(1.1);
    c.Ctrl('C');
    clips["capture"] = c.Describe();
}

// ---- the same area again, and saving
{
    var c = new OverlayClip(folder, "again", report, new(1200, 640), [window], last: document, stamp: new Stamp(StampPlace.BottomRight) { Time = new DateTime(2026, 12, 23, 9, 41, 7) });
    c.Wait(.5);
    c.Key('R');
    c.Wait(.9);
    c.Say("stamp");
    c.Look(1.5, 1420, 760);
    c.Wait(2);
    c.Look(1);
    c.Say("save");
    c.Wait(1.7);
    c.Ctrl('S');
    clips["again"] = c.Describe();
}

// ---- pinning
{
    var c = new OverlayClip(folder, "pin", report, new(1500, 640), [window]);
    c.Move(1100, 440, .6);
    c.Wait(.25);
    c.Click();
    c.Wait(.5);
    c.Ctrl('P');
    clips["pin"] = c.Describe();
}

// ---- a menu, captured after a wait
RecorderClip.SaveCountdown(folder, "later", 5);
{
    var c = new OverlayClip(folder, "later", menu, new(1470, 330), [(exportMenu, []), window]);
    c.Wait(.6);
    c.Click();
    c.Wait(1);
    clips["later"] = c.Describe();
}

// ---- choosing what goes into a recording
{
    var c = new OverlayClip(folder, "setup", report, new(1500, 640), [window], record: true);
    c.Move(1100, 470, .7);
    c.Wait(.3);
    c.Click();
    c.Say("tips");
    c.Look(1.32, 1100, 640);
    c.Wait(.4);
    c.Point(ButtonId.Microphone, .7);
    c.Wait(1);
    c.Click(); c.Wait(.9);
    c.Say("choices");
    c.Move(1100, 470, .5);
    c.Key('C'); c.Wait(1.2);
    c.Key('H'); c.Wait(1);
    c.Say("format");
    c.Wait(.4);
    c.Key('R'); c.Wait(1.2);
    c.Key('G'); c.Wait(.9);
    c.Key('G'); c.Wait(.4);
    c.Look(1);
    c.Click(ButtonId.Record, .7);
    clips["setup"] = c.Describe();
}

// ---- recording
{
    var c = new RecorderClip(folder, "record", new(1290, 668), chart);
    c.Say("count");
    c.CountDown(3, new(1246, 480));
    c.Say("rings");
    c.Wait(.5);
    c.Click(); c.Wait(.6);
    c.Move(956, 500, .6);
    c.Click(); c.Wait(.6);
    c.Move(1391, 450, .6);
    c.Click(); c.Wait(.5);
    c.Say("move");
    c.MoveBar(-330, 210, .9);
    c.Wait(.5);
    c.Say("pause");
    c.Click(RecorderButton.Pause, .7);
    c.Wait(1.1);
    c.Click();
    c.Wait(.9);
    c.Say("ready");
    c.Click(RecorderButton.Stop, .5);
    c.Wait(.35);
    clips["record"] = c.Describe();
}

// ---- a recording that is not kept
{
    var c = new RecorderClip(folder, "discard", new(1330, 470), chart, time: 7.2);
    c.Wait(.6);
    c.Click(RecorderButton.Discard, .7);
    c.Wait(1.1);
    c.Click(DiscardAnswer.Discard, .6);
    c.Wait(.15);
    clips["discard"] = c.Describe();
}

// ---- the clock in the finished video, one picture for each second
clips["clock"] = RecorderClip.SaveClock(folder, report, chart, new DateTime(2026, 12, 23, 9, 41, 26), seconds: 5);

// ---- the windows, and where the button of this language is in the one that opens first
var language = Strings.Language;
clips["start"] = Pictures.OfWindows(folder, language);
File.WriteAllText(Path.Combine(folder, "clips.js"), $"const CLIPS = {JsonSerializer.Serialize(clips)};\n");
Clip.Finish();

internal static unsafe partial class Pictures
{
    [LibraryImport("user32", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint CreateDesktopW(string name, nint device, nint mode, uint flags, uint access, nint security);
    [LibraryImport("user32", SetLastError = true)] private static partial int SetThreadDesktop(nint desktop);
    [LibraryImport("user32")] private static partial int PrintWindow(nint hwnd, nint dc, uint flags);
    [LibraryImport("user32")] private static partial int PeekMessageW(out Msg msg, nint hwnd, uint min, uint max, uint remove);
    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)] private static partial nint FindWindowExW(nint parent, nint after, string? cls, string? title);

    /// <summary>
    /// The start window and the pages of the settings window at 200% without their title bars, from a desktop of their
    /// own that nobody sees.
    /// </summary>
    /// <returns>The middle of the button that chooses the language, in the start window.</returns>
    public static int[] OfWindows(string folder, Language chosen)
    {
        int[] button = [];
        Exception? failure = null;
        var thread = new Thread(() =>
        {
            try
            {
                nint desktop = CreateDesktopW("SnapLiteIntroVideo", 0, 0, 0, 0x10000000, 0);
                if (desktop == 0 || SetThreadDesktop(desktop) == 0) throw new InvalidOperationException($"no desktop ({Marshal.GetLastPInvokeError()})");
                Win32.OleInitialize(0);
                foreach (var language in Enum.GetValues<Language>())
                    foreach (var theme in (ThemeChoice[])[ThemeChoice.Light, ThemeChoice.Dark])
                        Settings(folder, language, theme);
                // It opens in Vietnamese, whoever opens it.
                button = Start(folder, Language.Vietnamese, chosen);
                if (chosen != Language.Vietnamese) Start(folder, chosen, chosen);
            }
            catch (Exception ex) { failure = ex; }
        });
        thread.Start();
        thread.Join();
        if (failure != null) throw failure;
        return button;
    }

    private static string Code(Language language) => language switch { Language.English => "en", Language.Japanese => "ja", _ => "vi" };

    private static int[] Start(string folder, Language language, Language button)
    {
        (Strings.Language, Appearance.Choice) = (language, ThemeChoice.Light);
        SettingsWindow.OpenStart(new Settings { Language = language, Theme = ThemeChoice.Light }, taken: "", () => { });
        nint hwnd = Enlarged();
        // It names the file that runs, which is this program in somebody's folder.
        nint file = FindWindowExW(hwnd, 0, null, Strings.ThisFile(Environment.ProcessPath!));
        if (file == 0) throw new InvalidOperationException("The start window does not show its file where it did");
        Win32.SetWindowTextW(file, Strings.ThisFile(@"D:\Tools\SnapLite.exe"));
        Pump();
        Take(hwnd, Path.Combine(folder, $"start-{Code(language)}.png"));
        Win32.GetWindowRect(FindWindowExW(hwnd, 0, null, Strings.NameOf(button)), out var r);
        Win32.GetWindowRect(hwnd, out var whole);
        Win32.GetClientRect(hwnd, out var client);
        // The frame is as thick at the bottom as at the sides; the rest of its height is the title bar.
        int frame = (whole.Width - client.Width) / 2, top = whole.B - frame - client.Height;
        Win32.DestroyWindow(hwnd);
        Pump();
        return [(r.L + r.R) / 2 - whole.L - frame, (r.T + r.B) / 2 - top];
    }

    private static void Settings(string folder, Language language, ThemeChoice theme)
    {
        const int firstPage = 220;
        (Strings.Language, Appearance.Choice) = (language, theme);
        SettingsWindow.Open(new Settings { Language = language, Theme = theme, SaveFolder = @"D:\Pictures\SnapLite", VideoFolder = @"D:\Videos\SnapLite" }, () => { });
        nint hwnd = Enlarged();
        // Not the page about the app: it names a version.
        foreach (var page in (SettingsPage[])[SettingsPage.Pictures, SettingsPage.Recording, SettingsPage.Shortcuts, SettingsPage.General])
        {
            Win32.SendMessageW(hwnd, Win32.WM_COMMAND, firstPage + (int)page, 0);
            Pump();
            Take(hwnd, Path.Combine(folder, $"settings-{Code(language)}-{theme}-{page}.png".ToLowerInvariant()));
        }
        Win32.DestroyWindow(hwnd);
        Pump();
    }

    /// <summary>The window that is open, at 200%.</summary>
    private static nint Enlarged()
    {
        const int dpi = 192;
        nint hwnd = (nint)typeof(SettingsWindow).GetField("s_hwnd", BindingFlags.NonPublic | BindingFlags.Static)!.GetValue(null)!;
        Pump();
        uint first = Win32.GetDpiForWindow(hwnd);
        Win32.GetClientRect(hwnd, out var client);
        Win32.GetWindowRect(hwnd, out var whole);
        var to = RectI.FromSize(0, 0, (int)(client.Width * dpi / first) + whole.Width - client.Width, (int)(client.Height * dpi / first) + whole.Height - client.Height);
        Win32.SendMessageW(hwnd, Win32.WM_DPICHANGED, dpi | dpi << 16, (nint)(&to));
        return hwnd;
    }

    private static void Take(nint hwnd, string path)
    {
        const int clientOnly = 1;
        Win32.GetClientRect(hwnd, out var r);
        using var picture = new Bitmap32(r.Width, r.Height);
        PrintWindow(hwnd, picture.Hdc, clientOnly);
        Win32.GdiFlush();
        Clip.Save(picture, picture.Bounds, path);
    }

    private static void Pump()
    {
        long until = Environment.TickCount64 + 40;
        while (Environment.TickCount64 < until)
        {
            while (PeekMessageW(out var msg, 0, 0, 0, 1) != 0)
            {
                Win32.TranslateMessage(msg);
                Win32.DispatchMessageW(msg);
            }
            Thread.Sleep(5);
        }
    }
}
