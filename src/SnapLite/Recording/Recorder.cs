using System.Runtime.InteropServices;
using SnapLite.App;
using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Overlay;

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
    private const nuint Tick = 1, HoverTick = 2;
    private const uint ExcludeFromCapture = 0x11;

    private static nint s_main, s_parent, s_bar;
    private static RecordingSession s_session = null!;
    private static RecorderBarLayout? s_layout;
    private static RectI s_area;
    private static RecorderButton s_hover, s_pressed;
    private static bool s_stopping, s_ended, s_moving;
    private static long s_shownAt;
    /// <summary>Whether the recording was paused already when the user was asked about discarding it.</summary>
    private static bool s_wasPaused;
    private static Settings s_settings = new();
    private static RecordingIssues s_issues;
    private static Bitmap32? s_buffer;

    private static RecorderState State =>
        s_stopping ? RecorderState.Saving
        : DiscardDialog.IsOpen ? RecorderState.Asking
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
        s_settings = Settings.Load();
        Strings.Language = s_settings.Language;

        Win32.RegisterClass(BarClass, &WndProc);
        s_bar = Win32.CreateWindowExW(Win32.WS_EX_TOPMOST | Win32.WS_EX_TOOLWINDOW | Win32.WS_EX_NOACTIVATE, BarClass, "SnapLite", Win32.WS_POPUP, 0, 0, 0, 0, 0, 0, Win32.GetModuleHandleW(0), 0);
        if (s_bar == 0) return 4;
        KeepOutOfCaptures(s_bar);
        s_session = new RecordingSession(expected: s_settings.Recording,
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
        const uint beginsToMove = 0x231, endsToMove = 0x232; // WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE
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
            case PauseMessage when DiscardDialog.IsOpen: // going on is an answer too, also for a recording that was paused before
                s_wasPaused = false;
                DiscardDialog.Answer(DiscardAnswer.Keep);
                return 0;
            case PauseMessage: TogglePause(); return 0;
            case Win32.WM_CLOSE: Stop(); return 0;
            case Win32.WM_TIMER when (nuint)wp == HoverTick: UpdateHover(); return 0; // the mouse may have left the bar without another message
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
            // Everything but the buttons moves the bar when dragged, as the title of a window does.
            case Win32.WM_NCHITTEST:
                const int client = 1, caption = 2;
                return Moves(ButtonAt(ToBar(Win32.PointFrom(lp)))) ? caption : client;
            case Win32.WM_SETCURSOR:
                const int hand = 32649, fourArrows = 32646;
                Win32.SetCursor(Win32.LoadCursorW(0, Moves(s_hover) ? fourArrows : hand));
                return 1;
            case beginsToMove:
                s_moving = true;
                TipWindow.Hide();
                return 0;
            case endsToMove:
                s_moving = false;
                KeepInReach();
                Repaint();
                return 0;
            case Win32.WM_MOUSEMOVE or Win32.WM_NCMOUSEMOVE: UpdateHover(); return 0;
            case Win32.WM_LBUTTONDOWN:
                // The bar comes where the button that began the recording was: the second half of a double-click there must not cancel it.
                s_pressed = Environment.TickCount64 - s_shownAt < DiscardDialog.DoubleClickTime ? RecorderButton.None : ButtonAt(Win32.PointFrom(lp));
                return 0;
            case Win32.WM_LBUTTONUP:
                var button = ButtonAt(Win32.PointFrom(lp));
                if (button != s_pressed) button = RecorderButton.None;
                s_pressed = RecorderButton.None;
                if (button == RecorderButton.Stop) Stop();
                else if (button == RecorderButton.Pause) TogglePause();
                else if (button == RecorderButton.Discard) AskToDiscard();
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
        DiscardDialog.Close();
        s_session.Stop();
        UpdateHover();
        Repaint();
    }

    /// <summary>
    /// A slip of the mouse must not cost a video, so the user is asked. The recording is paused meanwhile: the time that
    /// takes and the sound that comes with the question do not belong in it.
    /// </summary>
    private static void AskToDiscard()
    {
        s_wasPaused = s_session.IsPaused;
        if (!s_wasPaused) TogglePause();
        if (!s_session.IsPaused) return; // it has just ended
        var (_, work, scale) = ScreenCapture.MonitorAt(s_area);
        DiscardDialog.Show(s_area, work, scale, RecorderBarLayout.Elapsed(s_session.Elapsed ?? default), s_wasPaused, discard =>
        {
            if (discard)
            {
                s_session.Discard();
                Stop();
            }
            else if (!s_wasPaused) TogglePause();
            UpdateHover();
            Repaint();
        });
        UpdateHover();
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
        var (monitor, work, scale) = ScreenCapture.MonitorAt(s_area);
        s_layout = new RecorderBarLayout(IssueText.Short(s_issues), scale);
        var p = RecorderBarLayout.Place(s_layout.Panel, s_area, work, scale);
        const uint noMove = 0x2, noActivate = 0x10, show = 0x40;
        Win32.SetWindowPos(s_bar, -1, p.X, p.Y, s_layout.Panel.Width, s_layout.Panel.Height, noActivate | show | (first ? 0 : noMove));
        if (first) s_shownAt = Environment.TickCount64;
        else if (!s_moving) KeepInReach(); // it may have been moved to an edge, and be wider now with a note
        Repaint();
        return (monitor, scale);
    }

    private static void Ended()
    {
        if (s_ended) return;
        s_ended = true;
        CountdownWindow.Close();
        DiscardDialog.Close();
        TipWindow.Hide();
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

    private static bool Moves(RecorderButton button) => button is RecorderButton.None or RecorderButton.Move;

    /// <summary>All of the bar stays on the screen, wherever it was dropped, because it is needed again to stop.</summary>
    private static void KeepInReach()
    {
        Win32.GetWindowRect(s_bar, out var r);
        var kept = RectI.InMiddle(r, ScreenCapture.MonitorAt(r).Work, r.Width, r.Height);
        const uint noSize = 0x1, noZOrder = 0x4, noActivate = 0x10;
        if (kept != r) Win32.SetWindowPos(s_bar, 0, kept.L, kept.T, 0, 0, noSize | noZOrder | noActivate);
    }

    private static void UpdateHover()
    {
        Win32.GetCursorPos(out var mouse);
        var over = Win32.WindowFromPoint(mouse) == s_bar ? ButtonAt(ToBar(mouse)) : RecorderButton.None;
        if (over == s_hover) return;
        s_hover = over;
        if (over != RecorderButton.None) Win32.SetTimer(s_bar, HoverTick, 100, 0);
        else Win32.KillTimer(s_bar, HoverTick);
        Repaint();
    }

    private static void Repaint()
    {
        if (s_layout == null || s_ended) return;
        Win32.InvalidateRect(s_bar, s_layout.Panel, 0);
        if (s_hover == RecorderButton.None || s_moving) { TipWindow.Hide(); return; }
        string tip = RecorderBarLayout.TipOf(s_hover, State, s_settings.RecordHotkey, s_settings.PauseHotkey);
        Win32.GetWindowRect(s_bar, out var bar);
        var (monitor, _, _) = ScreenCapture.MonitorAt(bar);
        TipWindow.Show(tip, OverlayPainter.TipRect(tip, s_layout.RectOf(s_hover).Offset(bar.L, bar.T), bar, monitor, s_layout.Scale), s_layout.Scale);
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
            s_layout.Paint(s, State, s_session.Elapsed ?? default, s_hover);
            Win32.GdiFlush();
            Win32.BitBlt(dc, 0, 0, panel.Width, panel.Height, s_buffer.Hdc, 0, 0, Win32.SRCCOPY);
        }
        Win32.EndPaint(hwnd, ps);
    }
}
