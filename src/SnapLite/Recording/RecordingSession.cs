using System.Diagnostics;
using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// One recording, on its own thread: prepares the GPU and Media Foundation as soon as it is created, waits for the
/// area, then takes a frame at every slot of the frame rate until it is stopped.
/// </summary>
internal sealed unsafe class RecordingSession
{
    /// <summary>Below this much free space the recording stops, so that the end of the file can still be written.</summary>
    public static long MinFreeBytes { get; set; } = 200L << 20;
    private const int NotImplemented = unchecked((int)0x80004001); // E_NOTIMPL

    private readonly int _fps;
    private readonly bool _systemSound, _microphone;
    private AudioCapture? _sound;
    private long _videoEnd;
    private readonly Action _ended;
    private readonly nint _start = Win32.CreateEventW(0, 1, 0, 0), _stop = Win32.CreateEventW(0, 1, 0, 0);
    private RectI _area;
    private string _path = "";
    private nint _device, _context;
    private long _started, _chosenAt;
    private Mp4Writer _writer = null!;
    private ScreenSource? _source;
    private Thread? _warmUp;

    private readonly Thread _thread;
    private RecordingEnd? _stopReason;

    public RecordingSession(int fps, bool systemSound, bool microphone, Action started, Action ended)
    {
        (_fps, _systemSound, _microphone) = (fps, systemSound, microphone);
        Started = started;
        _ended = ended;
        // In the foreground: the file must be finished even while the process is on its way out.
        _thread = new Thread(Run, 1024 * 1024) { Name = "Recording" };
        _thread.Start();
    }

    private Action Started { get; }
    public RecordingEnd End { get; private set; } = RecordingEnd.NothingRecorded;
    public RecordingIssues Issues { get; private set; }
    public string Path => _path;
    /// <summary>When the first frame was taken, as a <see cref="Stopwatch"/> timestamp; 0 before.</summary>
    public long StartedAt => Volatile.Read(ref _started);
    public string? Error { get; private set; }

    public void Begin(RectI area, string path)
    {
        (_area, _path, _chosenAt) = (area, path, Stopwatch.GetTimestamp());
        Win32.SetEvent(_start);
    }

    public void Stop() => Win32.SetEvent(_stop);

    private bool Stopped => Win32.WaitForSingleObject(_stop, 0) == 0;

    /// <summary>Stops because something outside changed; the reason is reported if the recording was going well.</summary>
    public void Stop(RecordingEnd reason)
    {
        _stopReason ??= reason;
        Stop();
    }

    /// <summary>Waits until the file is complete.</summary>
    public bool Wait(int ms) => _thread.Join(ms);

    private void Run()
    {
        Win32.CoInitializeEx(0, 0); // multithreaded, as Windows.Graphics.Capture and Media Foundation prefer
        bool mf = false;
        try
        {
            Trace.Start("recording");
            int started = Mf.MFStartup(Mf.Version, Mf.StartupNoSocket);
            // "Media Foundation is not implemented on the system" (MFStartup documentation): an N edition of Windows.
            if (started == NotImplemented)
            {
                End = RecordingEnd.NoMediaFoundation;
                return;
            }
            Com.Check(started, "MFStartup");
            mf = true;
            // Prepared before the area is known: the overlay, and so most likely the area, is where the mouse is.
            Win32.GetCursorPos(out var mouse);
            (_device, _context) = Direct3D.CreateDevice(Win32.MonitorFromRect(RectI.Spanning(mouse, mouse), 2));
            Trace.Mark($"ready on {Direct3D.AdapterName(_device)}");
            _sound = new AudioCapture(_systemSound, _microphone);
            Issues = _sound.Issues;
            // Not when the area is already there: the real encoder would only have to wait for it.
            if (Win32.WaitForSingleObject(_start, 0) != 0)
                (_warmUp = new Thread(WarmUp, 256 * 1024) { IsBackground = true }).Start();
            nint* events = stackalloc nint[] { _start, _stop };
            if (Win32.WaitForMultipleObjects(2, events, 0, 0xFFFFFFFF) != 0) return;
            Record();
        }
        catch (Exception ex)
        {
            ErrorLog.Write(ex);
            Error = ex.Message;
            End = ex is DllNotFoundException or EntryPointNotFoundException ? RecordingEnd.NoMediaFoundation // its DLLs are missing
                : IsDiskFull(ex) ? RecordingEnd.DiskFull : StartedAt != 0 ? RecordingEnd.CutShort : RecordingEnd.Failed;
        }
        finally
        {
            // The file is complete: the tray app can go on while the capture and the devices close, which takes up
            // to a second.
            _ended();
            _warmUp?.Join(); // it uses the device
            _source?.Dispose();
            Trace.Mark("capture closed");
            _sound?.Dispose();
            Com.Release(ref _context);
            Com.Release(ref _device);
            if (mf) Mf.MFShutdown();
            Trace.Flush();
        }
    }

    /// <summary>
    /// Opens and closes a small encoder while the area is chosen. The first encoder of a process loads the DLLs of
    /// Media Foundation and the driver; the real one opened after it took 0.3 s here, against 0.7–1.2 s without.
    /// A failure here is left to the real one to report.
    /// </summary>
    private void WarmUp()
    {
        Win32.CoInitializeEx(0, 0);
        string path = System.IO.Path.Combine(System.IO.Path.GetTempPath(), $"SnapLite-{Environment.ProcessId}.mp4");
        try
        {
            new Mp4Writer(path, 640, 360, _fps, audio: true, _device, allowHardware: true).Dispose();
            Trace.Mark("encoder warmed up");
        }
        catch (Exception) { }
        TryDelete(path);
    }

    private bool IsDiskFull(Exception ex) =>
        ex is ComException { Code: unchecked((int)0x80070070) or unchecked((int)0x80070027) } || FreeSpace() < MinFreeBytes;

    private long FreeSpace()
    {
        string? folder = System.IO.Path.GetDirectoryName(_path);
        return folder != null && Win32.GetDiskFreeSpaceExW(folder, out ulong free, 0, 0) != 0 ? (long)Math.Min(free, long.MaxValue) : long.MaxValue;
    }

    private void Record()
    {
        // Any selection of the overlay can be recorded, including one across monitors: each is captured on its own.
        var plan = VideoPlan.For(_area, Imaging.ScreenCapture.VirtualScreen());
        var monitors = Imaging.ScreenCapture.Monitors().FindAll(m => !m.Bounds.Intersect(plan.Source).IsEmpty);
        if (plan.Halvings > 0) Issues |= RecordingIssues.HalfSize;
        Trace.Mark($"area {plan.Source} on {monitors.Count} monitor(s), video {plan.Width}x{plan.Height} at {_fps} fps");
        Directory.CreateDirectory(System.IO.Path.GetDirectoryName(_path)!);
        if (FreeSpace() < MinFreeBytes) { End = RecordingEnd.DiskFull; return; }

        // Two encoders are never opened at once on the device: the real one waits for the small one to close.
        while (_warmUp?.Join(10) == false) if (Stopped) return;
        if (Stopped) return; // stopped while the area was on its way: no file at all
        _writer = OpenWriter(plan, onGpu: true);
        try
        {
            if (Stopped) return;
            // Started after the encoder, which takes a while: pictures that arrive meanwhile would be stale.
            var source = _source = new ScreenSource(_device, _context, monitors, plan);
            Trace.Mark("capture started");
            // The overlay closed when the area was sent: give the compositor a moment from then so that it is not in
            // the first frame, taking pictures meanwhile so that the pool keeps the newest. The first one may take
            // longer; time starts with it.
            long now = Stopwatch.GetTimestamp(), settled = _chosenAt + Stopwatch.Frequency * 15 / 100, until = now + Stopwatch.Frequency * 2;
            while (true)
            {
                source.Update();
                now = Stopwatch.GetTimestamp();
                if (source.Lost || now >= until || (source.HasPicture && now >= settled)) break;
                if (Win32.WaitForSingleObject(_stop, 5) == 0) return;
            }
            if (!source.HasPicture) throw new InvalidOperationException(Strings.ScreenUnreadable);
            End = RecordingEnd.Saved;
            Capture(source, plan);
            if (End == RecordingEnd.Saved && _stopReason is { } reason) End = reason;
        }
        finally
        {
            Trace.Mark("frames done");
            if (_sound != null)
            {
                _sound.Finish(_videoEnd);
                Issues |= _sound.Issues;
            }
            int hr = _writer.Finish();
            _writer.Dispose();
            Trace.Mark($"finished: 0x{hr:X8}");
            // A file without a single frame is of no use, also when the tray app is not there to clean up.
            if (StartedAt == 0) TryDelete(_path);
            // The fragments written before still play.
            if (hr < 0 && End == RecordingEnd.Saved) End = IsDiskFull(new ComException(hr, "")) ? RecordingEnd.DiskFull : RecordingEnd.CutShort;
        }
    }

    /// <summary>Hardware encoding of textures first; then frames in memory, with a hardware or the software encoder.</summary>
    private Mp4Writer OpenWriter(VideoPlan plan, bool onGpu)
    {
        Exception? last = null;
        (nint, bool)[] attempts = onGpu ? [(_device, true), (0, true), (0, false)] : [(0, true), (0, false)];
        foreach (var (device, hardware) in attempts)
        {
            try
            {
                var writer = new Mp4Writer(_path, plan.Width, plan.Height, _fps, audio: _sound?.HasSound == true, device, hardware);
                Trace.Mark($"encoder: {writer.Encoder} ({(writer.HardwareEncoder ? "hardware" : "software")}, frames {(writer.OnGpu ? "on the GPU" : "in memory")})");
                return writer;
            }
            catch (ComException ex)
            {
                Trace.Mark($"writer failed: {ex.Message}");
                last = ex;
                TryDelete(_path);
            }
        }
        throw last!;
    }

    private static void TryDelete(string path)
    {
        try { File.Delete(path); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
    }

    private void Capture(ScreenSource source, VideoPlan plan)
    {
        var clock = new FrameClock(_fps);
        // A high-resolution timer keeps the slots even; Windows before 10 1803 only has the 15.6 ms one.
        nint timer = Win32.CreateWaitableTimerExW(0, 0, 2, 0x1F0003);
        if (timer == 0) timer = Win32.CreateWaitableTimerExW(0, 0, 0, 0x1F0003);
        nint* events = stackalloc nint[] { _stop, timer };
        long start = Stopwatch.GetTimestamp(), written = 0;
        try
        {
            while (true)
            {
                long elapsed = (long)((Stopwatch.GetTimestamp() - start) * (10_000_000.0 / Stopwatch.Frequency));
                long slot = clock.Due(elapsed, out long wait);
                if (slot < 0)
                {
                    long due = -wait;
                    Win32.SetWaitableTimer(timer, due, 0, 0, 0, 0);
                    if (Win32.WaitForMultipleObjects(2, events, 0, 0xFFFFFFFF) == 0) break;
                    continue;
                }
                if (Win32.WaitForSingleObject(_stop, 0) == 0) break;
                source.Update();
                if (source.Lost) { End = RecordingEnd.DisplayChanged; break; }
                nint frame = _writer.NewFrame();
                if (frame == 0) { clock.Miss(); continue; }
                try
                {
                    if (_writer.OnGpu)
                    {
                        nint texture = _writer.TextureOf(frame, out uint subresource);
                        source.CopyTo(texture, subresource);
                        Com.Release(texture);
                    }
                    else _writer.Fill(frame, source.ReadTo);
                    _writer.WriteFrame(frame, slot);
                }
                catch (ComException ex) when (written == 0 && _writer.OnGpu)
                {
                    // Some drivers accept the textures but fail on the first one: start again with frames in memory.
                    Trace.Mark($"textures refused: {ex.Message}");
                    _writer.Dispose();
                    TryDelete(_path);
                    _writer = OpenWriter(plan, onGpu: false);
                    (start, clock) = (Stopwatch.GetTimestamp(), new FrameClock(_fps));
                    continue;
                }
                if (written++ == 0)
                {
                    // Sound starts with the first frame, on the same clock.
                    _sound?.Start(start, _writer);
                    Volatile.Write(ref _started, start);
                    Started();
                }
                if (written % (_fps * 2) == 0 && FreeSpace() < MinFreeBytes) { End = RecordingEnd.DiskFull; break; }
            }
        }
        finally
        {
            Win32.CloseHandle(timer);
            _videoEnd = clock.TimeOf(clock.Next);
            Trace.Mark($"{written} frames, {clock.Skipped} slots skipped of {clock.Next}");
        }
    }
}
