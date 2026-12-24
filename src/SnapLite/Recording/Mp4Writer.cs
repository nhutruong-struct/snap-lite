using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// Writes H.264 video and AAC audio into a fragmented MP4 with Media Foundation's sink writer.
/// Video frames come from a fixed pool: either Direct3D textures that go to a hardware encoder without leaving the
/// GPU, or system memory. Methods may be called from the video and the audio thread at the same time.
/// </summary>
internal sealed unsafe class Mp4Writer : IDisposable
{
    public const int AudioRate = 48000, AudioChannels = 2, PoolSize = 6;
    /// <summary>
    /// Out of 100. Text is within 1 dB of what 90 gives, while a moving picture takes a fifth of the space (4 against
    /// 21 Mbit/s at 1080p30).
    /// </summary>
    private const uint Quality = 80;

    private readonly Lock _lock = new();
    private nint _writer, _allocator, _manager;
    private readonly uint _video, _audio;
    private readonly FrameClock _clock;
    private readonly string _path;
    /// <summary>Frames that stay for more than one slot, where Media Foundation does not see to it.</summary>
    private readonly List<(long Frame, int Slots)> _stays = [];
    private long _frames;
    private bool _finished, _complete;

    public int Width { get; }
    public int Height { get; }
    public bool HasAudio { get; }
    /// <summary>Whether frames are Direct3D textures (see <see cref="TextureOf"/>) rather than memory.</summary>
    public bool OnGpu => _manager != 0;
    private Guid PixelFormat => OnGpu ? Mf.FormatArgb32 : Mf.FormatRgb32;
    public string Encoder { get; private set; } = "";
    public bool HardwareEncoder { get; private set; }

    /// <param name="device">A Direct3D 11 device for frames on the GPU, or 0 for frames in memory.</param>
    /// <param name="allowHardware">Whether a hardware encoder may be used.</param>
    public Mp4Writer(string path, int width, int height, int fps, bool audio, nint device, bool allowHardware)
    {
        (Width, Height, HasAudio, _clock, _path) = (width, height, audio, new FrameClock(fps), path);
        nint attributes = 0, output = 0, input = 0, encoding = 0;
        try
        {
            attributes = Mf.CreateAttributes(4);
            Mf.SetUInt32(attributes, Mf.EnableHardwareTransforms, allowHardware ? 1u : 0u);
            Mf.SetGuid(attributes, Mf.ContainerType, Mf.ContainerFragmentedMp4);
            // Memory is bounded by the frame pool instead: a writer that blocks would stall the capture.
            Mf.SetUInt32(attributes, Mf.DisableThrottling, 1);
            // No B-frames: they delay every picture by two frames, and fragmented MP4 has no edit list to undo that,
            // so the picture would come 67 ms after the sound.
            Mf.SetUInt32(attributes, Mf.LowLatency, 1);
            if (device != 0)
            {
                Com.Check(Mf.MFCreateDXGIDeviceManager(out uint token, out _manager), "MFCreateDXGIDeviceManager");
                Com.Check(Com.Call(_manager, 7, device, (nint)token), "ResetDevice");
                Mf.SetUnknown(attributes, Mf.SinkWriterD3DManager, _manager);
            }
            Com.Check(Mf.MFCreateSinkWriterFromURL(path, 0, attributes, out _writer), "MFCreateSinkWriterFromURL");

            output = Mf.CreateMediaType();
            Mf.SetGuid(output, Mf.MajorType, Mf.MediaTypeVideo);
            Mf.SetGuid(output, Mf.Subtype, Mf.FormatH264);
            Mf.SetUInt32(output, Mf.AvgBitrate, VideoPlan.Bitrate(width, height, fps));
            SetVideoShape(output, width, height, fps);
            Mf.SetUInt32(output, Mf.Mpeg2Profile, 100); // High
            // Players guess the colours of a file that does not name them, and not all guess the same.
            Mf.SetUInt32(output, Mf.YuvMatrix, 1); // BT.709, as are the next two
            Mf.SetUInt32(output, Mf.Primaries, 2);
            Mf.SetUInt32(output, Mf.TransferFunction, 5);
            Mf.SetUInt32(output, Mf.NominalRange, 2); // 16-235
            _video = AddStream(output);

            input = Mf.CreateMediaType();
            Mf.SetGuid(input, Mf.MajorType, Mf.MediaTypeVideo);
            Mf.SetGuid(input, Mf.Subtype, PixelFormat);
            SetVideoShape(input, width, height, fps);
            Mf.SetUInt32(input, Mf.DefaultStride, (uint)(width * 4)); // top-down rows
            Mf.SetUInt32(input, Mf.AllSamplesIndependent, 1);
            // The same quality for every picture. With a bit rate to keep instead, text turned blurry whenever the
            // screen changed and took seconds to get sharp again; that is left for encoders that offer nothing else.
            encoding = Mf.CreateAttributes(2);
            Mf.SetUInt32(encoding, Mf.RateControlMode, 3); // eAVEncCommonRateControlMode_Quality
            Mf.SetUInt32(encoding, Mf.EncoderQuality, Quality);
            if (Com.Call(_writer, 4, (nint)_video, input, encoding) < 0)
                Com.Check(Com.Call(_writer, 4, (nint)_video, input, 0), "SetInputMediaType video");

            if (audio)
            {
                Com.Release(ref output);
                output = AudioType(Mf.FormatAac, bytesPerSecond: 20000); // 160 kbit/s
                Mf.SetUInt32(output, Mf.AacPayloadType, 0);
                _audio = AddStream(output);
                Com.Release(ref input);
                input = AudioType(Mf.FormatPcm, bytesPerSecond: AudioRate * AudioChannels * 2);
                Mf.SetUInt32(input, Mf.AudioBlockAlignment, AudioChannels * 2);
                Com.Check(Com.Call(_writer, 4, (nint)_audio, input, 0), "SetInputMediaType audio");
            }
            Com.Check(Com.Call(_writer, 5), "BeginWriting");
            FindEncoder();
            CreatePool(width, height, fps);
        }
        catch
        {
            Dispose();
            throw;
        }
        finally
        {
            Com.Release(attributes);
            Com.Release(output);
            Com.Release(input);
            Com.Release(encoding);
        }
    }

    private uint AddStream(nint type)
    {
        uint index;
        Com.Check(((delegate* unmanaged<nint, nint, uint*, int>)Com.Slot(_writer, 3))(_writer, type, &index), "AddStream");
        return index;
    }

    private static void SetVideoShape(nint type, int width, int height, int fps)
    {
        Mf.SetUInt32(type, Mf.InterlaceMode, 2); // progressive
        Mf.SetPair(type, Mf.FrameSize, (uint)width, (uint)height);
        Mf.SetPair(type, Mf.FrameRate, (uint)fps, 1);
        Mf.SetPair(type, Mf.PixelAspectRatio, 1, 1);
    }

    private static nint AudioType(in Guid subtype, int bytesPerSecond)
    {
        nint type = Mf.CreateMediaType();
        Mf.SetGuid(type, Mf.MajorType, Mf.MediaTypeAudio);
        Mf.SetGuid(type, Mf.Subtype, subtype);
        Mf.SetUInt32(type, Mf.AudioBitsPerSample, 16);
        Mf.SetUInt32(type, Mf.AudioSampleRate, AudioRate);
        Mf.SetUInt32(type, Mf.AudioChannels, AudioChannels);
        Mf.SetUInt32(type, Mf.AudioBytesPerSecond, (uint)bytesPerSecond);
        return type;
    }

    /// <summary>Names the encoder the sink writer picked, for the trace and the design notes.</summary>
    private void FindEncoder()
    {
        nint ex = Com.Query(_writer, Mf.IidSinkWriterEx);
        if (ex == 0) return;
        for (uint i = 0; ; i++)
        {
            Guid category;
            nint transform;
            if (((delegate* unmanaged<nint, uint, uint, Guid*, nint*, int>)Com.Slot(ex, 14))(ex, _video, i, &category, &transform) != 0) break;
            if (category == Mf.CategoryVideoEncoder)
            {
                nint attributes;
                if (Com.Call(transform, 8, (nint)(&attributes)) == 0 && attributes != 0)
                {
                    HardwareEncoder = Mf.GetString(attributes, Mf.TransformHardwareUrl) != null;
                    Encoder = Mf.GetString(attributes, Mf.TransformFriendlyName) ?? (HardwareEncoder ? "hardware" : "software");
                    Com.Release(attributes);
                }
                else Encoder = "software";
            }
            Com.Release(transform);
        }
        Com.Release(ex);
    }

    private void CreatePool(int width, int height, int fps)
    {
        Com.Check(Mf.MFCreateVideoSampleAllocatorEx(Mf.IidSampleAllocatorEx, out _allocator), "MFCreateVideoSampleAllocatorEx");
        if (_manager != 0) Com.Check(Com.Call(_allocator, 3, _manager), "SetDirectXManager");
        nint attributes = Mf.CreateAttributes(1), type = Mf.CreateMediaType();
        try
        {
            // Copied into by the capture and read by the video processor that converts to NV12.
            if (_manager != 0) Mf.SetUInt32(attributes, Mf.AllocatorBindFlags, 0x8 | 0x20);
            Mf.SetGuid(type, Mf.MajorType, Mf.MediaTypeVideo);
            Mf.SetGuid(type, Mf.Subtype, PixelFormat);
            SetVideoShape(type, width, height, fps);
            Mf.SetUInt32(type, Mf.DefaultStride, (uint)(width * 4));
            Com.Check(((delegate* unmanaged<nint, uint, uint, nint, nint, int>)Com.Slot(_allocator, 7))(_allocator, 2, PoolSize, attributes, type), "InitializeSampleAllocatorEx");
        }
        finally
        {
            Com.Release(attributes);
            Com.Release(type);
        }
    }

    /// <summary>A frame from the pool to fill, or 0 when every frame is still with the encoder.</summary>
    public nint NewFrame()
    {
        nint sample;
        int hr = ((delegate* unmanaged<nint, nint*, int>)Com.Slot(_allocator, 6))(_allocator, &sample);
        if (hr == Mf.SamplerAllocatorEmpty) return 0;
        Com.Check(hr, "AllocateSample");
        return sample;
    }

    /// <summary>
    /// The Direct3D texture of a frame on the GPU, which the caller releases, and which slice of it is the frame:
    /// the pool may keep all its frames in one texture array.
    /// </summary>
    public nint TextureOf(nint frame, out uint subresource)
    {
        nint buffer = Mf.BufferOf(frame), dxgi = Com.Query(buffer, Mf.IidDxgiBuffer), texture;
        // Pooled buffers come back with no length, and the sink writer refuses an empty one.
        uint length;
        if (((delegate* unmanaged<nint, uint*, int>)Com.Slot(buffer, 7))(buffer, &length) == 0) Com.Call(buffer, 6, (nint)length);
        Com.Release(buffer);
        var iid = Direct3D.IidTexture2D;
        int hr = ((delegate* unmanaged<nint, Guid*, nint*, int>)Com.Slot(dxgi, 3))(dxgi, &iid, &texture);
        uint index = 0;
        if (hr == 0) ((delegate* unmanaged<nint, uint*, int>)Com.Slot(dxgi, 4))(dxgi, &index);
        subresource = index;
        Com.Release(dxgi);
        Com.Check(hr, "IMFDXGIBuffer.GetResource");
        return texture;
    }

    /// <summary>Gives access to the pixels of a frame in memory: top-down rows of BGRA.</summary>
    public void Fill(nint frame, FillPixels fill)
    {
        nint buffer = Mf.BufferOf(frame), buffer2d = Com.Query(buffer, Mf.Iid2DBuffer);
        try
        {
            if (buffer2d != 0)
            {
                byte* scan0;
                int pitch;
                Com.Check(((delegate* unmanaged<nint, byte**, int*, int>)Com.Slot(buffer2d, 3))(buffer2d, &scan0, &pitch), "Lock2D");
                try { fill(scan0, pitch); }
                finally { Com.Call(buffer2d, 4); }
            }
            else
            {
                byte* data;
                uint max;
                Com.Check(((delegate* unmanaged<nint, byte**, uint*, uint*, int>)Com.Slot(buffer, 3))(buffer, &data, &max, null), "Lock");
                try { fill(data, Width * 4); }
                finally { Com.Call(buffer, 4); }
            }
            Com.Call(buffer, 6, (nint)(Width * 4 * Height)); // SetCurrentLength: pooled buffers come back empty
        }
        finally
        {
            Com.Release(buffer2d);
            Com.Release(buffer);
        }
    }

    public delegate void FillPixels(byte* rows, int pitch);

    /// <summary>Writes a frame from <see cref="NewFrame"/> into a slot and releases it.</summary>
    /// <param name="slots">
    /// How many slots it stays. With frames in memory, Media Foundation repeats it as often; with textures, the lengths
    /// in the file are put right at the end.
    /// </param>
    public void WriteFrame(nint frame, long slot, int slots = 1)
    {
        try
        {
            Mf.SetSampleTime(frame, _clock.TimeOf(slot), _clock.TimeOf(slot + slots) - _clock.TimeOf(slot));
            lock (_lock)
            {
                if (_finished) return;
                Com.Check(Com.Call(_writer, 6, (nint)_video, frame), "WriteSample video");
                if (slots > 1 && OnGpu) _stays.Add((_frames, slots));
                _frames++;
            }
        }
        finally { Com.Release(frame); }
    }

    /// <summary>Writes interleaved 16-bit stereo samples that start at <paramref name="time"/> (100 ns units).</summary>
    public void WriteAudio(ReadOnlySpan<short> samples, long time)
    {
        if (!HasAudio || samples.IsEmpty) return;
        int bytes = samples.Length * 2;
        Com.Check(Mf.MFCreateMemoryBuffer((uint)bytes, out nint buffer), "MFCreateMemoryBuffer");
        nint sample = 0;
        try
        {
            byte* data;
            Com.Check(((delegate* unmanaged<nint, byte**, uint*, uint*, int>)Com.Slot(buffer, 3))(buffer, &data, null, null), "Lock");
            samples.CopyTo(new Span<short>(data, samples.Length));
            Com.Call(buffer, 4);
            Com.Call(buffer, 6, (nint)bytes);
            Com.Check(Mf.MFCreateSample(out sample), "MFCreateSample");
            Com.Check(Com.Call(sample, 42, buffer), "AddBuffer");
            long frames = samples.Length / AudioChannels;
            Mf.SetSampleTime(sample, time, frames * 10_000_000 / AudioRate);
            lock (_lock) if (!_finished) Com.Check(Com.Call(_writer, 6, (nint)_audio, sample), "WriteSample audio");
        }
        finally
        {
            Com.Release(sample);
            Com.Release(buffer);
        }
    }

    /// <summary>Writes what is still in the encoders and closes the file. Returns the error, or 0.</summary>
    public int Finish()
    {
        lock (_lock)
        {
            if (_finished) return 0;
            _finished = true;
            int hr = Com.Call(_writer, 11);
            _complete = hr >= 0;
            return hr;
        }
    }

    public void Dispose()
    {
        lock (_lock)
        {
            _finished = true;
            if (_allocator != 0) Com.Call(_allocator, 4); // UninitializeSampleAllocator
            Com.Release(ref _allocator);
            Com.Release(ref _writer); // closes the file
            Com.Release(ref _manager);
            if (!_complete || _stays.Count == 0) return;
            _complete = false;
            try { Mp4Lengths.Apply(_path, _video + 1, _clock.Fps, _stays); }
            catch (Exception ex) { ErrorLog.Write(ex); } // it plays without
        }
    }
}
