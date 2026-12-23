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
    /// Finished: wParam is the <see cref="RecordingEnd"/>, lParam the <see cref="RecordingIssues"/>. Paused: wParam is
    /// 1 after a pause began and 0 after it ended.</summary>
    public const uint ReadyMessage = Win32.WM_APP + 10, StartedMessage = Win32.WM_APP + 11, FinishedMessage = Win32.WM_APP + 12, PausedMessage = Win32.WM_APP + 14;
    /// <summary>To the bar. Stop: stop now, or quit when nothing was started. Pause: pause, or go on after a pause.</summary>
    public const uint StopMessage = Win32.WM_APP + 1, PauseMessage = Win32.WM_APP + 4;
    /// <summary>WM_COPYDATA tag of the start command: a <see cref="StartHeader"/>, then the file path.</summary>
    public const nint StartCommand = 0x52454332;

    [StructLayout(LayoutKind.Sequential)]
    public readonly record struct StartHeader(RectI Area, RecordingSetup Setup);

    private const uint BeganMessage = Win32.WM_APP + 2, EndedMessage = Win32.WM_APP + 3;
    private const nuint Tick = 1;
    private const uint ExcludeFromCapture = 0x11;

    private static nint s_main, s_parent, s_bar;
    private static RecordingSession s_session = null!;
    private static RecorderBarLayout? s_layout;
    private static RectI s_area;
    private static RecorderButton s_hover, s_pressed;
    private static bool s_stopping, s_ended;
    /// <summary>Until when a second press discards the video, in ms of the system's clock.</summary>
    private static long s_sureUntil;
    private const int SureTime = 4000, DoubleClickTime = 700;
    private static RecordingIssues s_issues;
    private static Bitmap32? s_buffer;

    private static RecorderState State =>
        s_stopping ? RecorderState.Saving
        : s_session.Elapsed == null ? RecorderState.Preparing
        : s_session.IsPaused ? RecorderState.Paused : RecorderState.Recording;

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
        s_bar = Win32.CreateWindowExW(Win32.WS_EX_TOPMOST | Win32.WS_EX_TOOLWINDOW | Win32.WS_EX_NOACTIVATE, BarClass, "SnapLite", Win32.WS_POPUP, 0, 0, 0, 0, 0, 0, Win32.GetModuleHandleW(0), 0);
        if (s_bar == 0) return 4;
        KeepOutOfCaptures(s_bar);
        s_session = new RecordingSession(expected: settings.Recording,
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

    /// <summary>For windows shown on the screen but left out of every capture, including this recording. Rounds their corners too.</summary>
    public static void KeepOutOfCaptures(nint hwnd)
    {
        Win32.SetWindowDisplayAffinity(hwnd, ExcludeFromCapture);
        int round = 2; // DWMWCP_ROUND; Windows 10 ignores it and keeps square corners
        Win32.DwmSetWindowAttribute(hwnd, 33, &round, sizeof(int));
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
            case Win32.WM_COPYDATA: return Begin((CopyData*)lp);
            case BeganMessage:
                CountdownWindow.Close();
                Show();
                Win32.PostMessageW(s_main, StartedMessage, (nint)s_issues, 0);
                return 0;
            case EndedMessage: Ended(); return 0;
            case StopMessage: Stop(); return 0;
            case PauseMessage: TogglePause(); return 0;
            case Win32.WM_CLOSE: Stop(); return 0;
            case Win32.WM_TIMER:
                // The tray app is gone (killed, or it exited without waiting): finish the file anyway.
                if (Win32.WaitForSingleObject(s_parent, 0) == 0) Stop();
                UpdateHover(); // the mouse may have left the bar without another message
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
            // Everything but the buttons moves the bar when dragged, as the title of a window does.
            case Win32.WM_NCHITTEST:
                const int client = 1, caption = 2;
                return ButtonAt(ToBar(Win32.PointFrom(lp))) != RecorderButton.None ? client : caption;
            case Win32.WM_SETCURSOR:
                Win32.SetCursor(Win32.LoadCursorW(0, s_hover != RecorderButton.None ? 32649 : 32512));
                return 1;
            case Win32.WM_MOUSEMOVE or Win32.WM_NCMOUSEMOVE: UpdateHover(); return 0;
            case Win32.WM_LBUTTONDOWN: s_pressed = ButtonAt(Win32.PointFrom(lp)); return 0;
            case Win32.WM_LBUTTONUP:
                var button = ButtonAt(Win32.PointFrom(lp));
                if (button == s_pressed && button == RecorderButton.Discard) Discard();
                else s_sureUntil = 0;
                if (button == s_pressed && button == RecorderButton.Stop) Stop();
                else if (button == s_pressed && button == RecorderButton.Pause) TogglePause();
                s_pressed = RecorderButton.None;
                return 0;
            case Win32.WM_DESTROY: Win32.PostQuitMessage(0); return 0;
        }
        return null;
    }

    /// <summary>The user has chosen: the countdown begins, while the encoder and the capture open behind it.</summary>
    private static nint Begin(CopyData* data)
    {
        if (data->Data != StartCommand || data->Size < sizeof(StartHeader) + 2) return 0;
        var header = *(StartHeader*)data->Pointer;
        string path = new((char*)(data->Pointer + sizeof(StartHeader)), 0, (data->Size - sizeof(StartHeader)) / 2);
        s_area = header.Area;
        long now = RecordingClock.Now, startsAt = now + header.Setup.Countdown * RecordingClock.Second;
        s_session.Begin(new RecordingRequest(header.Area, header.Setup, path), startsAt);
        // Keep the screen on and the computer awake while recording, even with nobody at the mouse. A
        // screen that goes dark could also change the display and end the recording. Undone when the
        // process exits.
        const uint continuous = 0x80000000, systemRequired = 1, displayRequired = 2;
        Win32.SetThreadExecutionState(continuous | systemRequired | displayRequired);
        // The bar shows at once, saying it is preparing, so that the user sees the recording coming.
        var (monitor, scale) = Show();
        CountdownWindow.Show(s_area, monitor, scale, now, startsAt);
        return 1;
    }

    private static void Stop()
    {
        if (s_stopping) return;
        s_stopping = true;
        CountdownWindow.Close();
        s_session.Stop();
        UpdateHover();
        Repaint();
    }

    private static bool IsSure => Environment.TickCount64 < s_sureUntil;

    /// <summary>The first press only asks, so that a slip of the mouse does not cost a video.</summary>
    private static void Discard()
    {
        if (s_stopping || Environment.TickCount64 < s_sureUntil - SureTime + DoubleClickTime) return; // the second half of a double-click is no answer
        if (IsSure)
        {
            s_session.Discard();
            Stop();
        }
        else s_sureUntil = Environment.TickCount64 + SureTime;
        Repaint();
    }

    private static void TogglePause()
    {
        if (s_stopping || !s_session.TogglePause()) return;
        Win32.PostMessageW(s_main, PausedMessage, s_session.IsPaused ? 1 : 0, 0);
        Repaint();
    }

    /// <summary>Shows the bar at the area, and later with what went wrong, where the user has it by then.</summary>
    private static (RectI Monitor, float Scale) Show()
    {
        bool first = s_layout == null;
        s_issues = s_session.Issues;
        nint monitor = Win32.MonitorFromRect(s_area, 2);
        var info = new MonitorInfo { Size = sizeof(MonitorInfo) };
        Win32.GetMonitorInfoW(monitor, ref info);
        float scale = Win32.GetDpiForMonitor(monitor, 0, out uint dpi, out _) == 0 ? dpi / 96f : 1;
        s_layout = new RecorderBarLayout(IssueText.Short(s_issues), scale);
        var p = RecorderBarLayout.Place(s_layout.Panel, s_area, info.Monitor, scale);
        const uint noMove = 0x2, noActivate = 0x10, show = 0x40;
        Win32.SetWindowPos(s_bar, -1, p.X, p.Y, s_layout.Panel.Width, s_layout.Panel.Height, noActivate | show | (first ? 0 : noMove));
        Repaint();
        return (info.Monitor, scale);
    }

    private static void Ended()
    {
        if (s_ended) return;
        s_ended = true;
        CountdownWindow.Close();
        Win32.SetThreadExecutionState(0x80000000); // the screen may turn off again
        Win32.PostMessageW(s_main, FinishedMessage, (nint)s_session.End, (nint)s_session.Issues);
        Win32.DestroyWindow(s_bar);
    }

    // ---- the bar

    private static PointI ToBar(PointI screen)
    {
        Win32.GetWindowRect(s_bar, out var r);
        return new PointI(screen.X - r.L, screen.Y - r.T);
    }

    private static RecorderButton ButtonAt(PointI p) => s_layout?.ButtonAt(p, State) ?? RecorderButton.None;

    private static void UpdateHover()
    {
        Win32.GetCursorPos(out var mouse);
        var over = Win32.WindowFromPoint(mouse) == s_bar ? ButtonAt(ToBar(mouse)) : RecorderButton.None;
        if (over == s_hover) return;
        s_hover = over;
        Repaint();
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
            s.Fill(panel, Bar.Fill);
            s_layout.Paint(s, State, s_session.Elapsed ?? default, s_hover, IsSure && !s_stopping);
            Win32.GdiFlush();
            Win32.BitBlt(dc, 0, 0, panel.Width, panel.Height, s_buffer.Hdc, 0, 0, Win32.SRCCOPY);
        }
        Win32.EndPaint(hwnd, ps);
    }
}
