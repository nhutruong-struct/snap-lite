using System.Diagnostics;
using System.Runtime.InteropServices;
using SnapLite.App;
using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// The recorder process, <c>SnapLite.exe --record &lt;tray window&gt;</c>. It owns the bar shown while recording
/// and talks to the tray app with window messages.
/// </summary>
internal static unsafe class Recorder
{
    public const string Argument = "--record", BarClass = "SnapLite.Recorder";
    /// <summary>To the tray window. Ready: wParam is the bar. Started: wParam is the <see cref="RecordingIssues"/>.
    /// Finished: wParam is the <see cref="RecordingEnd"/>, lParam the <see cref="RecordingIssues"/>.</summary>
    public const uint ReadyMessage = Win32.WM_APP + 10, StartedMessage = Win32.WM_APP + 11, FinishedMessage = Win32.WM_APP + 12;
    /// <summary>To the bar: stop now, or quit when nothing was started.</summary>
    public const uint StopMessage = Win32.WM_APP + 1;
    /// <summary>WM_COPYDATA tag of the start command: the area as a RECT in screen pixels, then the file path.</summary>
    public const nint StartCommand = 0x52454331;

    private const uint BeganMessage = Win32.WM_APP + 2, EndedMessage = Win32.WM_APP + 3;
    private const nuint Tick = 1;
    private const uint ExcludeFromCapture = 0x11;

    private static nint s_main, s_parent, s_bar;
    private static RecordingSession s_session = null!;
    private static RecorderBarLayout? s_layout;
    private static RectI s_area;
    private static bool s_hoverStop, s_stopping, s_ended;
    private static RecordingIssues s_issues;
    private static Bitmap32? s_buffer;

    public static int Run(string[] args)
    {
        if (args.Length < 3 || !long.TryParse(args[2], out long main)) return 2;
        s_main = (nint)main;
        Win32.GetWindowThreadProcessId(s_main, out uint pid);
        const uint synchronize = 0x100000;
        s_parent = Win32.OpenProcess(synchronize, 0, pid);
        if (s_parent == 0) return 3;
        var settings = Settings.Load();
        Strings.Language = settings.Language;

        Win32.RegisterClass(BarClass, &WndProc);
        const uint noActivate = 0x08000000;
        s_bar = Win32.CreateWindowExW(Win32.WS_EX_TOPMOST | Win32.WS_EX_TOOLWINDOW | noActivate, BarClass, "SnapLite", Win32.WS_POPUP, 0, 0, 0, 0, 0, 0, Win32.GetModuleHandleW(0), 0);
        if (s_bar == 0) return 4;
        // Shown on the screen but left out of every capture, including this recording.
        Win32.SetWindowDisplayAffinity(s_bar, ExcludeFromCapture);
        int round = 2; // DWMWCP_ROUND; Windows 10 ignores it and keeps square corners
        Win32.DwmSetWindowAttribute(s_bar, 33, &round, sizeof(int));
        s_session = new RecordingSession(settings.RecordFps, settings.RecordSystemAudio, settings.RecordMicrophone,
            started: () => Win32.PostMessageW(s_bar, BeganMessage, 0, 0),
            ended: () => Win32.PostMessageW(s_bar, EndedMessage, 0, 0));
        Win32.SetTimer(s_bar, Tick, 500, 0);
        Win32.PostMessageW(s_main, ReadyMessage, s_bar, 0);

        while (Win32.GetMessageW(out var msg, 0, 0, 0) > 0)
        {
            Win32.TranslateMessage(msg);
            Win32.DispatchMessageW(msg);
        }
        return 0;
    }

    [UnmanagedCallersOnly]
    private static nint WndProc(nint hwnd, uint msg, nint wp, nint lp)
    {
        try
        {
            if (Handle(hwnd, msg, wp, lp) is { } result) return result;
        }
        catch (Exception ex)
        {
            ErrorLog.Write(ex);
            Stop();
        }
        return Win32.DefWindowProcW(hwnd, msg, wp, lp);
    }

    private static nint? Handle(nint hwnd, uint msg, nint wp, nint lp)
    {
        switch (msg)
        {
            case Win32.WM_COPYDATA:
                var data = (CopyData*)lp;
                if (data->Data != StartCommand || data->Size < sizeof(RectI) + 2) return 0;
                s_area = *(RectI*)data->Pointer;
                string path = new((char*)(data->Pointer + sizeof(RectI)), 0, (data->Size - sizeof(RectI)) / 2);
                s_session.Begin(s_area, path);
                // Keep the screen on and the computer awake while recording, even with nobody at the mouse. A
                // screen that goes dark could also change the display and end the recording. Undone when the
                // process exits.
                const uint continuous = 0x80000000, systemRequired = 1, displayRequired = 2;
                Win32.SetThreadExecutionState(continuous | systemRequired | displayRequired);
                // The bar shows at once, saying it is preparing, so that the user sees the recording coming.
                Show();
                return 1;
            case BeganMessage:
                Show();
                Win32.PostMessageW(s_main, StartedMessage, (nint)s_issues, 0);
                return 0;
            case EndedMessage: Ended(); return 0;
            case StopMessage: Stop(); return 0;
            case Win32.WM_CLOSE: Stop(); return 0;
            case Win32.WM_TIMER:
                // The tray app is gone (killed, or it exited without waiting): finish the file anyway.
                if (Win32.WaitForSingleObject(s_parent, 0) == 0) Stop();
                Repaint();
                return 0;
            case Win32.WM_DISPLAYCHANGE: s_session.Stop(RecordingEnd.DisplayChanged); return 0;
            case Win32.WM_QUERYENDSESSION: return 1;
            case Win32.WM_ENDSESSION when wp != 0:
                // Windows ends the process once this returns: the file has to be complete by then.
                Win32.ShutdownBlockReasonCreate(hwnd, Strings.SavingVideo);
                s_session.Stop();
                s_session.Wait(5000);
                return 0;
            case Win32.WM_ERASEBKGND: return 1;
            case Win32.WM_PAINT: Paint(hwnd); return 0;
            case Win32.WM_SETCURSOR:
                Win32.SetCursor(Win32.LoadCursorW(0, s_hoverStop ? 32649 : 32512));
                return 1;
            case Win32.WM_MOUSEMOVE:
                bool over = s_layout?.Stop.Contains(Win32.PointFrom(lp)) == true;
                if (over != s_hoverStop) { s_hoverStop = over; Repaint(); }
                return 0;
            case Win32.WM_LBUTTONUP:
                if (s_layout?.Stop.Contains(Win32.PointFrom(lp)) == true) Stop();
                return 0;
            case Win32.WM_DESTROY: Win32.PostQuitMessage(0); return 0;
        }
        return null;
    }

    private static void Stop()
    {
        if (s_stopping) return;
        s_stopping = true;
        s_session.Stop();
        Repaint();
    }

    private static void Show()
    {
        s_issues = s_session.Issues;
        nint monitor = Win32.MonitorFromRect(s_area, 2);
        var info = new MonitorInfo { Size = sizeof(MonitorInfo) };
        Win32.GetMonitorInfoW(monitor, ref info);
        float scale = Win32.GetDpiForMonitor(monitor, 0, out uint dpi, out _) == 0 ? dpi / 96f : 1;
        s_layout = new RecorderBarLayout(IssueText.Short(s_issues), scale);
        var p = RecorderBarLayout.Place(s_layout.Panel, s_area, info.Monitor, scale);
        Win32.SetWindowPos(s_bar, -1, p.X, p.Y, s_layout.Panel.Width, s_layout.Panel.Height, 0x10 | 0x40); // no activate, show
        Repaint();
    }

    private static void Ended()
    {
        if (s_ended) return;
        s_ended = true;
        Win32.SetThreadExecutionState(0x80000000); // the screen may turn off again
        Win32.PostMessageW(s_main, FinishedMessage, (nint)s_session.End, (nint)s_session.Issues);
        Win32.DestroyWindow(s_bar);
    }

    private static void Repaint()
    {
        if (s_layout != null) Win32.InvalidateRect(s_bar, s_layout.Panel, 0);
    }

    private static void Paint(nint hwnd)
    {
        nint dc = Win32.BeginPaint(hwnd, out var ps);
        if (s_layout != null)
        {
            var panel = s_layout.Panel;
            if (s_buffer == null || s_buffer.Width != panel.Width || s_buffer.Height != panel.Height)
            {
                s_buffer?.Dispose();
                s_buffer = new Bitmap32(panel.Width, panel.Height);
            }
            var s = s_buffer.AsSurface();
            s.Fill(panel, RecorderBarLayout.Background);
            long started = s_session.StartedAt;
            var elapsed = started == 0 ? TimeSpan.Zero : Stopwatch.GetElapsedTime(started);
            string time = RecorderBarLayout.TimeText(started == 0 ? null : elapsed, s_stopping);
            s_layout.Paint(s, time, blinkOn: s_stopping || started == 0 || elapsed.Milliseconds < 500, s_hoverStop && !s_stopping);
            Win32.GdiFlush();
            Win32.BitBlt(dc, 0, 0, panel.Width, panel.Height, s_buffer.Hdc, 0, 0, Win32.SRCCOPY);
        }
        Win32.EndPaint(hwnd, ps);
    }
}
