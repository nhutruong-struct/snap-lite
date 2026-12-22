using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Overlay;
using SnapLite.Recording;

namespace SnapLite.App;

/// <summary>
/// The tray app's side of screen recording: opens the overlay to choose the area, runs the recorder process
/// and reports how each recording ended. Nothing here touches video until the user asks to record.
/// </summary>
internal static unsafe class RecordingControl
{
    /// <summary>Posted to the tray window once the overlay is up, to start the recorder behind it.</summary>
    public const uint LaunchMessage = Win32.WM_APP + 13;
    public const nuint WatchTimer = 4;

    private static readonly Link s_link = new();
    private static readonly RecordingFlow s_flow = new(s_link);
    private static nint s_hwnd;
    private static Settings s_settings = new();

    public static bool IsRecording => s_flow.Stage is RecordingStage.Starting or RecordingStage.Recording;
    /// <summary>Changes the tray icon and menu: called when a recording starts and ends.</summary>
    public static event Action? Changed;
    public static event Action<string, string, bool, string?>? Report;

    public static void Init(nint hwnd, Settings settings) => (s_hwnd, s_settings) = (hwnd, settings);

    /// <summary>The record shortcut or menu item: stops a recording, or opens the overlay to choose what to record.</summary>
    public static void Toggle()
    {
        if (s_flow.RequestStop()) { Changed?.Invoke(); return; }
        if (OverlayWindow.IsOpen || !s_flow.Choose()) return;
        OverlayWindow.Open(s_settings, (_, _, _) => { }, Chosen);
        if (OverlayWindow.IsOpen) Win32.PostMessageW(s_hwnd, LaunchMessage, 0, 0);
        else s_flow.Chosen(null, "");
    }

    private static void Chosen(RectI? area) =>
        s_flow.Chosen(area, area == null ? "" : ImageExport.NewFilePath(s_settings.SaveFolder, ".mp4", DateTime.Now));

    public static bool Handle(uint msg, nint wp, nint lp)
    {
        switch (msg)
        {
            case LaunchMessage:
                if (!s_flow.Launch()) Report?.Invoke(Strings.RecordingFailedTitle, Strings.RecorderFailed(s_link.LastError), true, null);
                return true;
            case Recorder.ReadyMessage when s_link.IsCurrent(wp):
                s_link.Bar = wp;
                s_flow.Ready();
                return true;
            case Recorder.StartedMessage when s_link.IsRunning:
                s_flow.Started();
                Changed?.Invoke();
                return true;
            case Recorder.FinishedMessage:
                string? path = s_flow.Path;
                s_flow.Finished();
                s_link.Forget();
                Changed?.Invoke();
                Finished((RecordingEnd)wp, (RecordingIssues)lp, path);
                return true;
            case Win32.WM_TIMER when (nuint)wp == WatchTimer:
                if (!s_link.HasExited) return true;
                string? lost = s_flow.Path;
                bool unexpected = s_flow.Exited();
                s_link.Forget();
                Changed?.Invoke();
                if (unexpected) Report?.Invoke(Strings.RecordingFailedTitle, lost != null && File.Exists(lost) ? Strings.RecorderLost(lost) : Strings.RecordingFailedText, true, lost);
                return true;
        }
        return false;
    }

    private static void Finished(RecordingEnd end, RecordingIssues issues, string? path)
    {
        if (path == null) return; // cancelled before anything was chosen
        string audio = issues == RecordingIssues.None ? "" : "\n" + IssueText.Long(issues);
        switch (end)
        {
            case RecordingEnd.Saved: Report?.Invoke(Strings.VideoSavedTitle, Strings.SavedText(path) + audio, issues != RecordingIssues.None, path); break;
            case RecordingEnd.DisplayChanged: Report?.Invoke(Strings.DisplayChangedTitle, Strings.SavedText(path), true, path); break;
            case RecordingEnd.DiskFull: Report?.Invoke(Strings.DiskFullTitle, File.Exists(path) ? Strings.SavedText(path) : path, true, path); break;
            case RecordingEnd.Failed: Report?.Invoke(Strings.RecordingFailedTitle, Strings.RecordingFailedText, true, null); break;
            case RecordingEnd.NothingRecorded: TryDelete(path); break;
        }
    }

    private static void TryDelete(string path)
    {
        try { File.Delete(path); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
    }

    /// <summary>The app is closing: let the recorder finish the file first.</summary>
    public static void Shutdown()
    {
        if (s_flow.Stage == RecordingStage.Idle || !s_link.CanStop) return; // one that is not ready stops when it sees this app gone
        s_flow.RequestStop();
        s_link.Stop();
        s_link.WaitForExit(10_000);
    }

    /// <summary>The recorder process, reached through its bar window.</summary>
    private sealed class Link : IRecorderProcess
    {
        private nint _process;
        private uint _pid;
        public nint Bar;
        public int LastError;

        public bool HasExited => _process == 0 || Win32.WaitForSingleObject(_process, 0) == 0;

        /// <summary>Whether a message comes from the process started last, not one that is still on its way out.</summary>
        public bool IsCurrent(nint bar)
        {
            Win32.GetWindowThreadProcessId(bar, out uint pid);
            return _process != 0 && pid == _pid;
        }

        public bool IsRunning => _process != 0;
        public bool CanStop => Bar != 0;

        public bool Launch()
        {
            string line = $"\"{Environment.ProcessPath}\" {Recorder.Argument} {(long)s_hwnd}";
            var startup = new StartupInfo { Size = sizeof(StartupInfo) };
            ProcessInformation info;
            fixed (char* p = line + "\0")
            {
                if (Win32.CreateProcessW(null, p, 0, 0, 0, 0, 0, null, &startup, &info) == 0)
                {
                    LastError = System.Runtime.InteropServices.Marshal.GetLastPInvokeError();
                    return false;
                }
            }
            Win32.CloseHandle(info.Thread);
            (_process, _pid, Bar) = (info.Process, info.ProcessId, 0);
            Win32.SetTimer(s_hwnd, WatchTimer, 500, 0);
            return true;
        }

        public void Start(RectI area, string path)
        {
            int size = sizeof(RectI) + path.Length * 2;
            byte* data = stackalloc byte[size];
            *(RectI*)data = area;
            path.AsSpan().CopyTo(new Span<char>(data + sizeof(RectI), path.Length));
            var copy = new CopyData { Data = Recorder.StartCommand, Size = size, Pointer = (nint)data };
            Win32.SendMessageW(Bar, Win32.WM_COPYDATA, s_hwnd, (nint)(&copy));
        }

        public void Stop()
        {
            if (Bar != 0) Win32.PostMessageW(Bar, Recorder.StopMessage, 0, 0);
        }

        public void WaitForExit(uint ms)
        {
            if (_process != 0) Win32.WaitForSingleObject(_process, ms);
        }

        public void Forget()
        {
            Win32.KillTimer(s_hwnd, WatchTimer);
            if (_process != 0) Win32.CloseHandle(_process);
            (_process, _pid, Bar) = (0, 0, 0);
        }
    }
}
