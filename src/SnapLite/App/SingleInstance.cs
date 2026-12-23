using SnapLite.Interop;

namespace SnapLite.App;

/// <summary>
/// At most one SnapLite runs. Opening the exe again is a request to see something, so it always ends in a window: that
/// of the running copy, the question whether to replace an older one, or a message why there is none.
/// </summary>
internal static class SingleInstance
{
    private const string Name = "SnapLite";
    /// <summary>How long another copy may take to close; it may be finishing a video.</summary>
    private const int CloseTime = 15_000, StepTime = 100;
    /// <summary>How long opening the exe may stay without an answer.</summary>
    private const int PatienceTime = 6_000;

    private static Mutex? s_mutex;

    private static Version Own { get; } = typeof(SingleInstance).Assembly.GetName().Version!;

    /// <summary>The title of the hidden main window, by which other copies learn the version.</summary>
    public static string Title => $"{Name} {Own.ToString(3)}";

    /// <summary>The title of a copy that is closing, perhaps still finishing a video: messages to it go nowhere.</summary>
    public const string Closing = Name + " closing";

    /// <summary>Versions before 1.5.0 did not write theirs.</summary>
    public static Version VersionIn(string title) =>
        title.StartsWith(Name + " ") && Version.TryParse(title[(Name.Length + 1)..], out var version) ? version : new Version(0, 0, 0);

    public static bool IsNewer(Version own, string title) => new Version(own.Major, own.Minor, own.Build) > VersionIn(title);

    /// <summary>Returns whether this process is the one to run.</summary>
    /// <param name="silent">Started by Windows: if another copy runs, there is nothing to tell.</param>
    public static bool Enter(bool silent)
    {
        for (int waited = 0; !TryBeFirst(); waited += StepTime)
        {
            nint other = Win32.FindWindowW(MainWindow.ClassName, null);
            string title = other == 0 ? Closing : Win32.GetText(other);
            if (title != Closing)
            {
                if (silent) return false;
                LoadLanguage();
                if (!IsNewer(Own, title)) return Show(other);
                bool replace = AskToReplace();
                if (Win32.FindWindowW(MainWindow.ClassName, null) != other) continue; // gone or replaced while the question was open
                if (!replace) return Show(other);
                if (!Close(other)) return Tell(Strings.OlderStillRuns);
            }
            else if (waited >= PatienceTime)
            {
                if (silent) return false;
                LoadLanguage();
                return Tell(Strings.StillClosing);
            }
            Thread.Sleep(StepTime); // it is opening or closing right now
        }
        return true;
    }

    private static bool TryBeFirst()
    {
        try
        {
            var mutex = new Mutex(false, @"Local\SnapLite.SingleInstance", out bool isFirst);
            if (isFirst) s_mutex = mutex;
            else mutex.Dispose(); // or it would live on through this process
            return isFirst;
        }
        catch (UnauthorizedAccessException) { return false; } // of a copy that runs as administrator
    }

    private static bool Show(nint other)
    {
        Win32.AllowSetForegroundWindow(-1);
        return Win32.PostMessageW(other, MainWindow.ShowStartMessage, 0, 0) == 0 && Tell(Strings.RunningOutOfReach);
    }

    /// <summary>Asks it to exit, as its menu does, and waits until its settings are written and its shortcuts are free.</summary>
    private static bool Close(nint other)
    {
        const uint synchronize = 0x100000;
        Win32.GetWindowThreadProcessId(other, out uint pid);
        nint process = Win32.OpenProcess(synchronize, 0, pid);
        if (process == 0) return false;
        bool closed = Win32.PostMessageW(other, Win32.WM_CLOSE, 0, 0) != 0 && Win32.WaitForSingleObject(process, CloseTime) == 0;
        Win32.CloseHandle(process);
        return closed;
    }

    private static void LoadLanguage()
    {
        try { Strings.Language = Settings.Load().Language; }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { } // then in the default one
    }

    private static bool AskToReplace()
    {
        const uint yesNo = 0x4, questionMark = 0x20, defaultNo = 0x100, foreground = 0x10000;
        const int yes = 6;
        uint type = yesNo | questionMark | foreground;
        string question = Strings.ReplaceOlder(Own.ToString(3));
        if (Win32.FindWindowW(Recording.Recorder.BarClass, null) != 0)
        {
            question += "\n\n" + Strings.ReplaceStopsRecording;
            type |= defaultNo; // Enter that is still held down from opening the exe must not end a video
        }
        return Win32.MessageBoxW(0, question, Name, type) == yes;
    }

    /// <summary>Returns false, for "do not run".</summary>
    private static bool Tell(string message)
    {
        const uint information = 0x40, foreground = 0x10000;
        Win32.MessageBoxW(0, message, Name, information | foreground);
        return false;
    }
}
