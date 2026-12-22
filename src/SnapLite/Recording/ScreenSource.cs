using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// Captures one monitor with Windows.Graphics.Capture and keeps the latest picture of the recorded area, already
/// cropped and scaled, in a texture. Slots from windows.graphics.capture.h; IInspectable adds three after IUnknown.
/// </summary>
internal sealed unsafe class ScreenSource : IDisposable
{
    private static readonly Guid s_itemInterop = new("3628E81B-3CAC-4C60-B7F4-23CE0E0C3356");
    private static readonly Guid s_item = new("79c3f95b-31f7-4ec2-a464-632ef5d30760");
    private static readonly Guid s_poolStatics2 = new("589b103f-6bbc-5df5-a991-02e28b3b66d5");
    private static readonly Guid s_session2 = new("2c39ae40-7d2e-5044-804e-8b6799d4cf9e");
    private static readonly Guid s_session3 = new("f2cdd966-22ae-5ea1-9596-3a289344c3be");
    private static readonly Guid s_dxgiAccess = new("A9B3D012-3DF2-4EE3-B8D1-8695F457D3C1");

    private readonly nint _device, _context;
    private readonly VideoPlan _plan;
    private readonly RectI _box; // the recorded area in the monitor's texture
    private readonly long _size; // the monitor's size as SizeInt32
    private nint _winrtDevice, _item, _pool, _session, _current, _mips, _mipsView, _staging;

    /// <summary>The monitor changed size or went away; the recording has to end.</summary>
    public bool Lost { get; private set; }
    public bool HasPicture { get; private set; }

    /// <param name="monitorBounds">The monitor in screen pixels; the plan's source lies inside it.</param>
    public ScreenSource(nint device, nint context, nint monitor, RectI monitorBounds, VideoPlan plan)
    {
        (_device, _context, _plan) = (device, context, plan);
        _box = plan.Source.Offset(-monitorBounds.L, -monitorBounds.T);
        try
        {
            _current = Direct3D.CreateTexture(device, TextureDesc.Bgra(plan.Width, plan.Height));
            if (plan.Halvings > 0)
            {
                var desc = TextureDesc.Bgra(plan.Source.Width, plan.Source.Height);
                desc.MipLevels = (uint)plan.Halvings + 1;
                desc.Misc = Direct3D.GenerateMipsFlag;
                _mips = Direct3D.CreateTexture(device, desc);
                _mipsView = Direct3D.CreateView(device, _mips);
            }

            _winrtDevice = Direct3D.WinRtDevice(device);
            nint interop = Com.Factory("Windows.Graphics.Capture.GraphicsCaptureItem", s_itemInterop);
            nint item;
            var iid = s_item;
            int hr = ((delegate* unmanaged<nint, nint, Guid*, nint*, int>)Com.Slot(interop, 4))(interop, monitor, &iid, &item); // CreateForMonitor
            Com.Release(interop);
            Com.Check(hr, "CreateForMonitor");
            _item = item;
            long size;
            Com.Check(((delegate* unmanaged<nint, long*, int>)Com.Slot(_item, 7))(_item, &size), "get_Size");
            _size = size;

            nint statics = Com.Factory("Windows.Graphics.Capture.Direct3D11CaptureFramePool", s_poolStatics2);
            nint pool;
            hr = ((delegate* unmanaged<nint, nint, int, int, long, nint*, int>)Com.Slot(statics, 6))(statics, _winrtDevice, (int)Direct3D.Bgra, 2, _size, &pool); // CreateFreeThreaded
            Com.Release(statics);
            Com.Check(hr, "CreateFreeThreaded");
            _pool = pool;
            _session = Com.Get(_pool, 10, _item, "CreateCaptureSession");

            nint session2 = Com.Query(_session, s_session2);
            if (session2 != 0)
            {
                Com.Call(session2, 7, 1); // put_IsCursorCaptureEnabled
                Com.Release(session2);
            }
            // Without this, Windows draws a yellow frame around the monitor while recording. Older builds lack it.
            nint session3 = Com.Query(_session, s_session3);
            if (session3 != 0)
            {
                Com.Call(session3, 7, 0); // put_IsBorderRequired
                Com.Release(session3);
            }
            Com.Check(Com.Call(_session, 6), "StartCapture");
        }
        catch
        {
            Dispose();
            throw;
        }
    }

    /// <summary>Takes the newest picture Windows has delivered, if any. Returns whether there was one.</summary>
    public bool Update()
    {
        nint latest = 0;
        while (true)
        {
            nint frame;
            if (((delegate* unmanaged<nint, nint*, int>)Com.Slot(_pool, 7))(_pool, &frame) != 0 || frame == 0) break; // TryGetNextFrame
            Com.Close(ref latest);
            latest = frame;
        }
        if (latest == 0) return false;
        try
        {
            long contentSize;
            Com.Check(((delegate* unmanaged<nint, long*, int>)Com.Slot(latest, 8))(latest, &contentSize), "get_ContentSize");
            if (contentSize != _size)
            {
                Lost = true;
                return false;
            }
            nint surface = Com.Get(latest, 6, "get_Surface"), access = Com.Query(surface, s_dxgiAccess), texture;
            var iid = Direct3D.IidTexture2D;
            int hr = ((delegate* unmanaged<nint, Guid*, nint*, int>)Com.Slot(access, 3))(access, &iid, &texture);
            Com.Release(access);
            Com.Release(surface);
            Com.Check(hr, "GetInterface");
            if (_plan.Halvings == 0) Direct3D.CopyRegion(_context, _current, 0, texture, 0, _box);
            else
            {
                Direct3D.CopyRegion(_context, _mips, 0, texture, 0, _box);
                Direct3D.GenerateMips(_context, _mipsView);
                Direct3D.CopyRegion(_context, _current, 0, _mips, (uint)_plan.Halvings, null);
            }
            Com.Release(texture);
            HasPicture = true;
            return true;
        }
        finally { Com.Close(ref latest); }
    }

    /// <summary>Copies the latest picture into a texture of the video's size.</summary>
    /// <summary>Copies the latest picture into one slice of a texture of the same size.</summary>
    public void CopyTo(nint texture, uint subresource) => Direct3D.CopyRegion(_context, texture, subresource, _current, 0, null);

    /// <summary>Reads the latest picture back into memory, for encoders that cannot take textures.</summary>
    public void ReadTo(byte* rows, int pitch)
    {
        if (_staging == 0)
        {
            var desc = TextureDesc.Bgra(_plan.Width, _plan.Height);
            (desc.Usage, desc.BindFlags, desc.CpuAccess) = (Direct3D.UsageStaging, 0, Direct3D.CpuRead);
            _staging = Direct3D.CreateTexture(_device, desc);
        }
        Direct3D.Copy(_context, _staging, _current);
        byte* source = Direct3D.Map(_context, _staging, out int sourcePitch);
        try
        {
            for (int y = 0; y < _plan.Height; y++) Buffer.MemoryCopy(source + (long)y * sourcePitch, rows + (long)y * pitch, pitch, _plan.Width * 4);
        }
        finally { Direct3D.Unmap(_context, _staging); }
    }

    public void Dispose()
    {
        Com.Close(ref _session);
        Com.Close(ref _pool);
        Com.Release(ref _item);
        Com.Release(ref _winrtDevice);
        Com.Release(ref _staging);
        Com.Release(ref _mipsView);
        Com.Release(ref _mips);
        Com.Release(ref _current);
    }
}
