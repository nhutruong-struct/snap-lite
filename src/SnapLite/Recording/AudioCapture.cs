using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// Records the sound the computer plays (WASAPI loopback) and the microphone, each when asked, in 48 kHz stereo
/// float that Windows converts to, and gives it to the writer on the video's clock. The sound of mouse clicks can be
/// mixed in. A source that cannot be used is reported in <see cref="Issues"/> and the recording goes on without it.
/// </summary>
internal sealed unsafe class AudioCapture : IDisposable
{
    private const int Render = 0, CaptureFlow = 1, ConsoleRole = 0, ClsctxAll = 0x17;
    private const uint Loopback = 0x00020000, AutoConvertPcm = 0x80000000, SrcDefaultQuality = 0x08000000;
    private const uint Silent = 0x2;
    private const int NotFound = unchecked((int)0x80070490), AccessDenied = unchecked((int)0x80070005);
    private const int DeviceInvalidated = unchecked((int)0x88890004);
    /// <summary>Sound is taken this long after it was recorded, so that what is still on its way is not cut off.</summary>
    private const long Margin = 2_000_000;

    private static readonly Guid s_enumeratorClass = new("BCDE0395-E52F-467C-8E3D-C4579291692E");
    private static readonly Guid s_enumerator = new("A95664D2-9614-4F35-A746-DE8DB63617E6");
    private static readonly Guid s_audioClient = new("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2");
    private static readonly Guid s_captureClient = new("C8ADBD64-E71E-48a0-A4DE-185C395CD317");
    private static readonly Guid s_ieeeFloat = new("00000003-0000-0010-8000-00aa00389b71");

    /// <summary>Takes interleaved 16-bit stereo samples and the time at which they start, in 100 ns units.</summary>
    public delegate void WriteSamples(ReadOnlySpan<short> samples, long time);

    private sealed class Source(int flow)
    {
        public readonly int Flow = flow;
        public nint Client, Capture;
        public long Packets, NextRetry, NextCheck;
        /// <summary>The default device the stream was opened on.</summary>
        public string? Device;
    }

    private readonly List<Source> _sources = [];
    private readonly float[] _click = MouseClicks.Sound();
    private AudioMixer _mixer = null!;
    private readonly short[] _chunk = new short[AudioMixer.Rate / 10 * AudioMixer.Channels];
    private Thread? _thread;
    private volatile bool _stop;
    private RecordingClock _clock = null!;
    private WriteSamples _write = null!;

    public RecordingIssues Issues { get; private set; }
    /// <summary>Set before the start to have the clicks heard.</summary>
    public MouseClicks? Clicks { get; set; }
    public bool HasSound => _sources.Count > 0 || Clicks != null;

    /// <summary>Opens the sources that were asked for, ready to start. Call on a thread with COM.</summary>
    public AudioCapture(bool system, bool microphone)
    {
        if (system) TryAdd(Render, RecordingIssues.NoSpeakers, RecordingIssues.NoSpeakers);
        if (microphone) TryAdd(CaptureFlow, RecordingIssues.NoMicrophone, RecordingIssues.MicrophoneBlocked);
    }

    private void TryAdd(int flow, RecordingIssues missing, RecordingIssues denied)
    {
        var source = new Source(flow);
        int hr = Open(source);
        Trace.Mark($"audio {(flow == Render ? "of the computer" : "of the microphone")}: 0x{hr:X8}");
        if (hr >= 0) _sources.Add(source);
        else Issues |= hr == NotFound ? missing : hr == AccessDenied ? denied : RecordingIssues.AudioFailed;
    }

    /// <summary>The default device of a flow and its id, which changes when the user picks other speakers or plugs in headphones.</summary>
    private static int DefaultDevice(int flow, out nint device, out string? id)
    {
        (device, id) = (0, null);
        int hr = Win32.CoCreateInstance(s_enumeratorClass, 0, ClsctxAll, s_enumerator, out nint enumerator);
        if (hr < 0) return hr;
        nint found;
        hr = ((delegate* unmanaged<nint, int, int, nint*, int>)Com.Slot(enumerator, 4))(enumerator, flow, ConsoleRole, &found);
        Com.Release(enumerator);
        if (hr < 0) return hr;
        if (found == 0) return NotFound;
        char* text;
        if (((delegate* unmanaged<nint, char**, int>)Com.Slot(found, 5))(found, &text) >= 0 && text != null) // GetId
        {
            id = new string(text);
            Win32.CoTaskMemFree((nint)text);
        }
        device = found;
        return 0;
    }

    private static int Open(Source source)
    {
        nint device = 0;
        try
        {
            int hr = DefaultDevice(source.Flow, out device, out source.Device);
            if (hr < 0) return hr;
            var iid = s_audioClient;
            nint client;
            hr = ((delegate* unmanaged<nint, Guid*, uint, nint, nint*, int>)Com.Slot(device, 3))(device, &iid, ClsctxAll, 0, &client);
            if (hr < 0) return hr;
            source.Client = client;
            // WAVEFORMATEXTENSIBLE, packed: 48 kHz stereo 32-bit float; Windows converts from whatever the device uses.
            byte* format = stackalloc byte[40];
            *(ushort*)format = 0xFFFE;
            *(ushort*)(format + 2) = AudioMixer.Channels;
            *(uint*)(format + 4) = AudioMixer.Rate;
            *(uint*)(format + 8) = AudioMixer.Rate * AudioMixer.Channels * 4;
            *(ushort*)(format + 12) = AudioMixer.Channels * 4;
            *(ushort*)(format + 14) = 32;
            *(ushort*)(format + 16) = 22;
            *(ushort*)(format + 18) = 32;
            *(uint*)(format + 20) = 0x3; // front left and right
            *(Guid*)(format + 24) = s_ieeeFloat;
            uint flags = AutoConvertPcm | SrcDefaultQuality | (source.Flow == Render ? Loopback : 0);
            hr = ((delegate* unmanaged<nint, int, uint, long, long, byte*, Guid*, int>)Com.Slot(client, 3))(client, 0, flags, 2_000_000, 0, format, null);
            if (hr < 0) return hr;
            iid = s_captureClient;
            nint capture;
            hr = ((delegate* unmanaged<nint, Guid*, nint*, int>)Com.Slot(client, 14))(client, &iid, &capture);
            if (hr < 0) return hr;
            source.Capture = capture;
            return 0;
        }
        finally
        {
            Com.Release(device);
            if (source.Capture == 0) Com.Release(ref source.Client);
        }
    }

    /// <summary>Starts recording, with the first video frame.</summary>
    public void Start(RecordingClock clock, WriteSamples write)
    {
        if (!HasSound || _thread != null) return;
        (_clock, _write, _mixer) = (clock, write, new AudioMixer(_sources.Count + (Clicks != null ? 1 : 0)));
        Clicks?.Poll(); // a button that is down already is not a click in the video
        foreach (var s in _sources) Com.Call(s.Client, 10);
        _thread = new Thread(Run, 256 * 1024) { Name = "Sound" };
        _thread.Start();
    }

    /// <summary>Stops and writes the sound up to the end of the video, silence where there was none.</summary>
    public void Finish(long videoEnd)
    {
        if (_thread == null) return;
        _stop = true;
        _thread.Join();
        _thread = null;
        Attempt(Read);
        Attempt(() => Write(AudioMixer.FrameAt(videoEnd))); // silence at least, where reading failed
        foreach (var s in _sources) if (s.Client != 0) Com.Call(s.Client, 11);
        Trace.Mark($"sound: {string.Join(", ", _sources.Select(s => s.Packets))} packets, {_mixer.Dropped} frames dropped, {_mixer.Taken} written");
    }

    private void Run()
    {
        Win32.CoInitializeEx(0, 0);
        Attempt(() =>
        {
            while (!_stop)
            {
                Thread.Sleep(10);
                AddClick();
                Read();
                Write(AudioMixer.FrameAt(_clock.TimeAt(RecordingClock.Now - Margin)));
            }
        });
    }

    /// <summary>Whatever happens to the sound, the video goes on and is finished; the rest of the sound is silence.</summary>
    private void Attempt(Action step)
    {
        try { step(); }
        catch (Exception ex)
        {
            ErrorLog.Write(ex);
            Issues |= RecordingIssues.AudioFailed;
        }
    }

    /// <summary>Clicks are the last source of the mixer.</summary>
    private void AddClick()
    {
        if (Clicks?.Poll() == null || _clock.IsPaused) return;
        _mixer.Add(_sources.Count, AudioMixer.FrameAt(_clock.TimeAt(RecordingClock.Now)), _click);
    }

    private void Read()
    {
        for (int i = 0; i < _sources.Count; i++)
        {
            var s = _sources[i];
            if (s.Capture == 0 || DefaultChanged(s))
            {
                Reopen(s);
                continue;
            }
            while (true)
            {
                byte* data;
                uint frames, flags;
                long position, qpc;
                int hr = ((delegate* unmanaged<nint, byte**, uint*, uint*, long*, long*, int>)Com.Slot(s.Capture, 3))(s.Capture, &data, &frames, &flags, &position, &qpc);
                if (hr == DeviceInvalidated)
                {
                    // Unplugged, or the default device changed: carry on with the new default one.
                    Trace.Mark("audio device lost");
                    Close(s);
                    break;
                }
                Com.Check(hr, "IAudioCaptureClient.GetBuffer");
                if (hr != 0 || frames == 0) break; // AUDCLNT_S_BUFFER_EMPTY
                long at = AudioMixer.FrameAt(_clock.TimeAt(qpc));
                if (!_clock.WasPausedAt(qpc)) // else it is not part of the video
                {
                    if ((flags & Silent) != 0) AddSilence(i, at, (int)frames);
                    else _mixer.Add(i, at, new ReadOnlySpan<float>(data, (int)frames * AudioMixer.Channels));
                }
                Com.Call(s.Capture, 4, (nint)frames);
                s.Packets++;
            }
        }
    }

    private void AddSilence(int source, long at, int frames)
    {
        Span<float> zeros = stackalloc float[512 * AudioMixer.Channels];
        zeros.Clear();
        for (int done = 0; done < frames; done += 512)
            _mixer.Add(source, at + done, zeros[..(Math.Min(512, frames - done) * AudioMixer.Channels)]);
    }

    /// <summary>
    /// A stream opened on a device stays on it when the user picks another default one: Windows routes streams only
    /// for apps that activate the default device through ActivateAudioInterfaceAsync. So the default device is
    /// checked about once a second, and a change closes the stream to be opened again on the new one.
    /// </summary>
    private static bool DefaultChanged(Source s)
    {
        long now = RecordingClock.Now;
        if (now < s.NextCheck) return false;
        s.NextCheck = now + RecordingClock.Second;
        if (DefaultDevice(s.Flow, out nint device, out string? id) < 0 || id == s.Device)
        {
            Com.Release(device);
            return false;
        }
        Com.Release(device);
        Trace.Mark("default audio device changed");
        Close(s);
        s.NextRetry = 0;
        return true;
    }

    private void Reopen(Source s)
    {
        long now = RecordingClock.Now;
        if (now < s.NextRetry) return;
        s.NextRetry = now + RecordingClock.Second;
        if (Open(s) >= 0) Com.Call(s.Client, 10);
        else Close(s);
    }

    private void Write(long upTo)
    {
        while (true)
        {
            long from = _mixer.Taken;
            int frames = _mixer.Take(upTo, _chunk);
            if (frames == 0) return;
            _write(_chunk.AsSpan(0, frames * AudioMixer.Channels), AudioMixer.TimeOf(from));
        }
    }

    private static void Close(Source s)
    {
        Com.Release(ref s.Capture);
        if (s.Client != 0) Com.Call(s.Client, 11);
        Com.Release(ref s.Client);
    }

    public void Dispose()
    {
        _stop = true;
        _thread?.Join();
        foreach (var s in _sources) Close(s);
        _sources.Clear();
    }
}
