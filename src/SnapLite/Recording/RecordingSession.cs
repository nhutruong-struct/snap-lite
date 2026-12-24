using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// One recording, on its own thread: prepares the GPU and Media Foundation as soon as it is created, waits for the
/// area, then takes a frame at every slot of the frame rate until it is stopped. Pauses are left out of the video.
/// </summary>
internal sealed unsafe class RecordingSession
{
    /// <summary>Below this much free space the recording stops, so that the end of the file can still be written.</summary>
    public static long MinFreeBytes { get; set; } = 200L << 20;
    private const int NotImplemented = unchecked((int)0x80004001); // E_NOTIMPL

    /// <summary>As expected before the user has chosen, then as chosen.</summary>
    private RecordingSetup _setup;
    private AudioCapture? _sound;
    private long _videoEnd;
    private readonly Action _ended;
    private readonly nint _start = Win32.CreateEventW(0, 1, 0, 0), _stop = Win32.CreateEventW(0, 1, 0, 0),
        _pauseChanged = Win32.CreateEventW(0, 0, 0, 0);
    private RectI _area;
    private string _path = "";
    private nint _device, _context;
    private long _chosenAt, _startsAt;
    private volatile RecordingClock? _clock;
    /// <summary>One of the two, for a video or for a GIF.</summary>
    private Mp4Writer? _writer;
    private GifWriter? _gif;
    private volatile bool _discard;
    private ScreenSource? _source;
    private Thread? _warmUp;

    private readonly Thread _thread;
    private RecordingEnd? _stopReason;

    /// <param name="expected">What the user recorded with last, to prepare for: most likely it stays the same.</param>
    /// <param name="started">Called with the first frame.</param>
    /// <param name="ended">Called once the file is complete.</param>
    public RecordingSession(RecordingSetup expected, Action started, Action ended)
    {
        _setup = expected.Effective();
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
    /// <summary>How long the video is so far, without the pauses; null before the first frame.</summary>
    public TimeSpan? Elapsed => _clock is { } clock ? TimeSpan.FromTicks(clock.TimeAt(RecordingClock.Now)) : null;
    public bool IsPaused => _clock?.IsPaused == true;
    public string? Error { get; private set; }

    /// <param name="startsAt">When the countdown ends, on the clock of <see cref="RecordingClock.Now"/>.</param>
    public void Begin(RecordingRequest request, long startsAt)
    {
        (_area, _setup, _path, _chosenAt, _startsAt) = (request.Area, request.Setup.Effective(), request.Path, RecordingClock.Now, startsAt);
        Win32.SetEvent(_start);
    }

    /// <summary>Pauses, or goes on after a pause. False when nothing is being recorded yet or any more.</summary>
    public bool TogglePause()
    {
        if (_clock is not { } clock || Stopped) return false;
        if (clock.IsPaused) clock.Resume(RecordingClock.Now); else clock.Pause(RecordingClock.Now);
        Win32.SetEvent(_pauseChanged);
        return true;
    }

    public void Stop() => Win32.SetEvent(_stop);

    /// <summary>Stops and leaves no file behind.</summary>
    public void Discard()
    {
        _discard = true;
        Stop();
    }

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
            var expected = _setup;
            _sound = new AudioCapture(expected.SystemSound, expected.Microphone);
            Issues = _sound.Issues;
            // Not when the area is already there: the real encoder would only have to wait for it.
            if (!expected.Gif && Win32.WaitForSingleObject(_start, 0) != 0)
                (_warmUp = new Thread(WarmUp, 256 * 1024) { IsBackground = true }).Start();
            nint* events = stackalloc nint[] { _start, _stop };
            if (Win32.WaitForMultipleObjects(2, events, 0, 0xFFFFFFFF) != 0) return;
            if ((_setup.SystemSound, _setup.Microphone) != (expected.SystemSound, expected.Microphone))
            {
                _sound.Dispose();
                _sound = new AudioCapture(_setup.SystemSound, _setup.Microphone);
                Issues = _sound.Issues;
            }
            Record();
        }
        catch (Exception ex)
        {
            ErrorLog.Write(ex);
            Error = ex.Message;
            End = ex is DllNotFoundException or EntryPointNotFoundException ? RecordingEnd.NoMediaFoundation // its DLLs are missing
                : IsDiskFull(ex) ? RecordingEnd.DiskFull : _clock != null ? RecordingEnd.CutShort : RecordingEnd.Failed;
        }
        finally
        {
            if (_discard)
            {
                TryDelete(_path);
                End = RecordingEnd.NothingRecorded;
            }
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
            new Mp4Writer(path, 640, 360, 30, audio: true, _device, allowHardware: true).Dispose();
            Trace.Mark("encoder warmed up");
        }
        catch (Exception) { }
        TryDelete(path);
    }

    private bool IsDiskFull(Exception ex) =>
        (ex is ComException com ? com.Code : ex.HResult) is unchecked((int)0x80070070) or unchecked((int)0x80070027) || FreeSpace() < MinFreeBytes;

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
        if (_setup.Gif) plan = plan.ForGif();
        else if (plan.IsReduced) Issues |= RecordingIssues.Reduced;
        Trace.Mark($"area {plan.Source} on {monitors.Count} monitor(s), {_setup}");
        if (_setup.ClickSound) _sound!.Clicks = new MouseClicks(plan.Source);
        Directory.CreateDirectory(System.IO.Path.GetDirectoryName(_path)!);
        if (FreeSpace() < MinFreeBytes) { End = RecordingEnd.DiskFull; return; }

        // Two encoders are never opened at once on the device: the real one waits for the small one to close.
        while (!_setup.Gif && _warmUp?.Join(10) == false) if (Stopped) return;
        if (Stopped) return; // stopped while the area was on its way: no file at all
        if (_setup.Gif) _gif = new GifWriter(_path, plan.Width, plan.Height);
        else _writer = OpenWriter(ref plan, onGpu: true);
        try
        {
            if (Stopped) return;
            // Started after the encoder, which takes a while: pictures that arrive meanwhile would be stale.
            bool drawn = _setup.Pointer && PointerWatch.CanRead(monitors);
            using var pointer = drawn || _setup.ClickMark ? new PointerWatch(_setup.ClickMark ? new MouseClicks(plan.Source) : null) : null;
            var source = _source = new ScreenSource(_device, _context, monitors, plan, _setup.Pointer, drawn ? pointer?.Path : null, pointer?.Rings, _setup.Stamp);
            Trace.Mark($"capture started, pointer drawn by {(drawn ? "SnapLite" : _setup.Pointer ? "Windows" : "nobody")}");
            // Wait for the end of the countdown, taking pictures meanwhile so that the pool keeps the newest. Without
            // one, give the compositor a moment from when the area was sent, so that the overlay, which closed then,
            // is not in the first frame. The first picture may take longer; time starts with it.
            long now = RecordingClock.Now, settled = Math.Max(_chosenAt + RecordingClock.Second * 15 / 100, _startsAt);
            long until = Math.Max(now, settled) + RecordingClock.Second * 2;
            while (true)
            {
                source.Update();
                now = RecordingClock.Now;
                if (source.Lost || now >= until || (source.HasPicture && now >= settled)) break;
                if (Win32.WaitForSingleObject(_stop, 5) == 0) return;
            }
            if (!source.HasPicture) throw new InvalidOperationException(Strings.ScreenUnreadable);
            End = RecordingEnd.Saved;
            Capture(source, ref plan);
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
            int hr = _writer?.Finish() ?? 0;
            _writer?.Dispose();
            FinishGif();
            Trace.Mark($"finished: 0x{hr:X8}");
            // A file without a single frame is of no use, also when the tray app is not there to clean up. The end of
            // the countdown had come, but the recording was stopped before the frame.
            if (_clock == null)
            {
                TryDelete(_path);
                if (End is RecordingEnd.Saved or RecordingEnd.DisplayChanged) End = RecordingEnd.NothingRecorded;
            }
            // The fragments written before still play.
            if (hr < 0 && End == RecordingEnd.Saved) End = IsDiskFull(new ComException(hr, "")) ? RecordingEnd.DiskFull : RecordingEnd.CutShort;
        }
    }

    /// <summary>Writes the last picture and the end of the GIF; what was written before plays without them.</summary>
    private void FinishGif()
    {
        if (_gif == null) return;
        try { _gif.Finish(_videoEnd); }
        catch (IOException ex)
        {
            ErrorLog.Write(ex);
            if (End == RecordingEnd.Saved) End = IsDiskFull(ex) ? RecordingEnd.DiskFull : RecordingEnd.CutShort;
        }
        finally { _gif.Dispose(); }
    }

    /// <summary>
    /// Hardware encoding of textures first; then frames in memory, with a hardware or the software encoder. An area is
    /// enlarged only where that costs the processor nothing; <paramref name="plan"/> becomes the size in use.
    /// </summary>
    private Mp4Writer OpenWriter(ref VideoPlan plan, bool onGpu)
    {
        Exception? last = null;
        List<(nint Device, bool Hardware, VideoPlan Plan)> attempts = [];
        if (onGpu)
        {
            attempts.Add((_device, true, plan));
            if (plan.IsEnlarged) attempts.Add((_device, true, plan.NotEnlarged()));
            plan = plan.NotEnlarged();
        }
        attempts.AddRange([(0, true, plan), (0, false, plan)]);
        foreach (var (device, hardware, size) in attempts)
        {
            try
            {
                var writer = new Mp4Writer(_path, size.Width, size.Height, _setup.Fps, audio: _sound?.HasSound == true, device, hardware);
                Trace.Mark($"encoder: {writer.Encoder} ({(writer.HardwareEncoder ? "hardware" : "software")}, frames {(writer.OnGpu ? "on the GPU" : "in memory")}), video {size.Width}x{size.Height}");
                if (onGpu && size.IsEnlarged && !writer.HardwareEncoder)
                {
                    writer.Dispose();
                    TryDelete(_path);
                    continue;
                }
                plan = size;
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

    private void Capture(ScreenSource source, ref VideoPlan plan)
    {
        var slots = new FrameClock(_setup.Fps);
        var clock = new RecordingClock(RecordingClock.Now);
        // A high-resolution timer keeps the slots even; Windows before 10 1803 only has the 15.6 ms one.
        nint timer = Win32.CreateWaitableTimerExW(0, 0, 2, 0x1F0003);
        if (timer == 0) timer = Win32.CreateWaitableTimerExW(0, 0, 0, 0x1F0003);
        nint* events = stackalloc nint[] { _stop, timer }, pauseEvents = stackalloc nint[] { _stop, _pauseChanged };
        long written = 0, latest = 0, busy = 0;
        try
        {
            while (true)
            {
                if (clock.IsPaused)
                {
                    // Pictures are still taken, or the pool would hold an old one when the recording goes on.
                    if (Win32.WaitForMultipleObjects(2, pauseEvents, 0, 100) == 0) break;
                    source.Update();
                    if (source.Lost) { End = RecordingEnd.DisplayChanged; break; }
                    continue;
                }
                long now = RecordingClock.Now, time = clock.TimeAt(now);
                long wait = slots.Wait(time);
                nint frame = 0;
                if (wait == 0)
                {
                    if (Win32.WaitForSingleObject(_stop, 0) == 0) break;
                    source.Update();
                    if (source.Lost) { End = RecordingEnd.DisplayChanged; break; }
                    frame = _writer?.NewFrame() ?? 0;
                    if (frame == 0 && _writer != null)
                    {
                        // The encoder still holds them all. The slot stays due, to be made up for with the pointer
                        // where it was.
                        if (busy == 0) busy = now;
                        wait = RecordingClock.Second / 500;
                    }
                }
                if (wait > 0)
                {
                    long due = -wait;
                    Win32.SetWaitableTimer(timer, due, 0, 0, 0, 0);
                    if (Win32.WaitForMultipleObjects(2, events, 0, 0xFFFFFFFF) == 0) break;
                    continue;
                }
                if (busy != 0) Trace.Mark($"encoder was busy for {(now - busy) / 10_000} ms");
                busy = 0;
                var (slot, stays) = slots.Take(time);
                long late = time - slots.TimeOf(slot);
                latest = Math.Max(latest, late);
                try
                {
                    // Where it was when the frame was due, not when this thread got to it.
                    long moment = now - late;
                    if (_writer == null) _gif!.Write((rows, pitch) => source.PaintTo(rows, pitch, moment), slots.TimeOf(slot));
                    else if (_writer.OnGpu)
                    {
                        nint texture = _writer.TextureOf(frame, out uint subresource);
                        source.PaintTo(texture, subresource, moment);
                        Com.Release(texture);
                    }
                    else _writer.Fill(frame, (rows, pitch) => source.PaintTo(rows, pitch, moment));
                    _writer?.WriteFrame(frame, slot, stays);
                }
                catch (ComException ex) when (written == 0 && _writer?.OnGpu == true)
                {
                    // Some drivers accept the textures but fail on the first one: start again with frames in memory.
                    Trace.Mark($"textures refused: {ex.Message}");
                    _writer.Dispose();
                    TryDelete(_path);
                    _writer = OpenWriter(ref plan, onGpu: false);
                    (clock, slots) = (new RecordingClock(RecordingClock.Now), new FrameClock(_setup.Fps));
                    continue;
                }
                if (written++ == 0)
                {
                    // Sound starts with the first frame, on the same clock.
                    if (_writer != null) _sound?.Start(clock, _writer.WriteAudio);
                    _clock = clock;
                    Started();
                }
                if (written % (_setup.Fps * 2) == 0 && FreeSpace() < MinFreeBytes) { End = RecordingEnd.DiskFull; break; }
            }
        }
        finally
        {
            Win32.CloseHandle(timer);
            _videoEnd = slots.TimeOf(slots.Next);
            Trace.Mark($"{written} frames, {slots.Skipped} slots skipped of {slots.Next}, up to {latest / 10_000} ms late");
        }
    }
}
