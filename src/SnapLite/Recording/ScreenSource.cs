using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// Captures the monitors under the recorded area with Windows.Graphics.Capture, one capture each because a capture
/// item covers a single monitor, and keeps the latest picture of the area, put together, cropped and scaled, in a
/// texture. Slots from windows.graphics.capture.h; IInspectable adds three after IUnknown.
/// </summary>
internal sealed unsafe class ScreenSource : IDisposable
{
    private static readonly Guid s_itemInterop = new("3628E81B-3CAC-4C60-B7F4-23CE0E0C3356");
    private static readonly Guid s_item = new("79c3f95b-31f7-4ec2-a464-632ef5d30760");
    private static readonly Guid s_poolStatics2 = new("589b103f-6bbc-5df5-a991-02e28b3b66d5");
    private static readonly Guid s_session2 = new("2c39ae40-7d2e-5044-804e-8b6799d4cf9e");
    private static readonly Guid s_session3 = new("f2cdd966-22ae-5ea1-9596-3a289344c3be");
    private static readonly Guid s_dxgiAccess = new("A9B3D012-3DF2-4EE3-B8D1-8695F457D3C1");

    /// <summary>One monitor's capture and the part of the area it shows.</summary>
    private sealed class Monitor
    {
        public nint Item, Pool, Session;
        public long Size;     // the monitor's size as SizeInt32
        public RectI Box;     // the part of the area, in the monitor's texture
        public PointI At;     // where that part goes in the area
        public bool Seen;
    }

    private readonly nint _device, _context;
    private readonly VideoPlan _plan;
    private readonly bool _pointer;
    private readonly FramePainter _painter;
    private readonly List<Monitor> _monitors = [];
    private readonly PictureScaler? _scaler;
    private nint _winrtDevice, _current, _frame, _staging;

    /// <summary>A monitor changed size or went away; the recording has to end.</summary>
    public bool Lost { get; private set; }
    /// <summary>Every monitor has delivered a picture.</summary>
    public bool HasPicture { get; private set; }

    /// <param name="monitors">The monitors the plan's source overlaps, with their bounds in screen pixels.</param>
    /// <param name="pointer">Whether the mouse pointer is in the pictures.</param>
    /// <param name="path">Its way, to draw it at its place in every frame; without one, Windows draws it whenever the screen is refreshed.</param>
    /// <param name="rings">The clicks to mark, if any.</param>
    /// <param name="stamp">Where the date and time go, if at all.</param>
    public ScreenSource(nint device, nint context, IReadOnlyList<(nint Handle, RectI Bounds)> monitors, VideoPlan plan, bool pointer, PointerPath? path = null, ClickRings? rings = null,
        Imaging.StampPlace stamp = default)
    {
        (_device, _context, _plan, _pointer) = (device, context, plan, pointer && path == null);
        try
        {
            _current = Direct3D.CreateTexture(device, TextureDesc.Bgra(plan.Width, plan.Height));
            if (plan.IsEnlarged || plan.IsReduced) _scaler = new PictureScaler(device, plan, _current);
            float scale = Win32.GetDpiForMonitor(monitors[0].Handle, 0, out uint dpi, out _) == 0 ? dpi / 96f : 1;
            _painter = new FramePainter(device, plan, _current, pointer ? path : null, rings, scale, stamp);
            // Parts of the area that no monitor shows (monitors of different sizes side by side) stay black.
            Direct3D.Clear(device, context, Whole);

            _winrtDevice = Direct3D.WinRtDevice(device);
            for (int i = 0; i < monitors.Count; i++)
            {
                if (Part(plan.Source, monitors[i].Bounds) is not var (box, at)) continue;
                var m = new Monitor { Box = box, At = at };
                _monitors.Add(m);
                Start(m, monitors[i].Handle);
            }
            if (_monitors.Count == 0) throw new InvalidOperationException(Strings.ScreenUnreadable);
        }
        catch
        {
            Dispose();
            throw;
        }
    }

    /// <summary>
    /// The part of the area a monitor shows, as a box in that monitor's picture and the place it goes in the area;
    /// null if the monitor shows none of it.
    /// </summary>
    internal static (RectI Box, PointI At)? Part(RectI area, RectI monitor)
    {
        var part = area.Intersect(monitor);
        return part.IsEmpty ? null : (part.Offset(-monitor.L, -monitor.T), new PointI(part.L - area.L, part.T - area.T));
    }

    /// <summary>Where the monitors' pictures are put together: the video itself, or the picture to draw at another size.</summary>
    private nint Whole => _scaler?.Picture ?? _current;

    private void Start(Monitor m, nint monitor)
    {
        nint interop = Com.Factory("Windows.Graphics.Capture.GraphicsCaptureItem", s_itemInterop);
        nint item;
        var iid = s_item;
        int hr = ((delegate* unmanaged<nint, nint, Guid*, nint*, int>)Com.Slot(interop, 4))(interop, monitor, &iid, &item); // CreateForMonitor
        Com.Release(interop);
        Com.Check(hr, "CreateForMonitor");
        m.Item = item;
        long size;
        Com.Check(((delegate* unmanaged<nint, long*, int>)Com.Slot(m.Item, 7))(m.Item, &size), "get_Size");
        m.Size = size;

        nint statics = Com.Factory("Windows.Graphics.Capture.Direct3D11CaptureFramePool", s_poolStatics2);
        nint pool;
        hr = ((delegate* unmanaged<nint, nint, int, int, long, nint*, int>)Com.Slot(statics, 6))(statics, _winrtDevice, (int)Direct3D.Bgra, 2, m.Size, &pool); // CreateFreeThreaded
        Com.Release(statics);
        Com.Check(hr, "CreateFreeThreaded");
        m.Pool = pool;
        m.Session = Com.Get(m.Pool, 10, m.Item, "CreateCaptureSession");

        nint session2 = Com.Query(m.Session, s_session2);
        if (session2 != 0)
        {
            Com.Call(session2, 7, _pointer ? 1 : 0); // put_IsCursorCaptureEnabled
            Com.Release(session2);
        }
        // Without this, Windows draws a yellow frame around the monitor while recording. Older builds lack it.
        nint session3 = Com.Query(m.Session, s_session3);
        if (session3 != 0)
        {
            Com.Call(session3, 7, 0); // put_IsBorderRequired
            Com.Release(session3);
        }
        Com.Check(Com.Call(m.Session, 6), "StartCapture");
    }

    /// <summary>Takes the newest picture each monitor has delivered, if any. Returns whether there was one.</summary>
    public bool Update()
    {
        bool changed = false;
        foreach (var m in _monitors) changed |= Update(m);
        if (Lost || !changed) return false;
        _scaler?.Run(_context);
        HasPicture = _monitors.TrueForAll(m => m.Seen);
        return true;
    }

    private bool Update(Monitor m)
    {
        nint latest = 0;
        while (true)
        {
            nint frame;
            if (((delegate* unmanaged<nint, nint*, int>)Com.Slot(m.Pool, 7))(m.Pool, &frame) != 0 || frame == 0) break; // TryGetNextFrame
            Com.Close(ref latest);
            latest = frame;
        }
        if (latest == 0) return false;
        try
        {
            long contentSize;
            Com.Check(((delegate* unmanaged<nint, long*, int>)Com.Slot(latest, 8))(latest, &contentSize), "get_ContentSize");
            if (contentSize != m.Size)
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
            Direct3D.CopyRegion(_context, Whole, 0, texture, 0, m.Box, m.At.X, m.At.Y);
            Com.Release(texture);
            m.Seen = true;
            return true;
        }
        finally { Com.Close(ref latest); }
    }

    /// <summary>
    /// Draws the latest picture into one slice of a texture of the same size, with the pointer where it was at a moment.
    /// </summary>
    public void PaintTo(nint texture, uint slice, long moment) => _painter.Paint(_context, texture, slice, moment);

    /// <summary>The same into memory, for encoders that cannot take textures.</summary>
    public void PaintTo(byte* rows, int pitch, long moment)
    {
        if (_staging == 0)
        {
            var desc = TextureDesc.Bgra(_plan.Width, _plan.Height);
            _frame = Direct3D.CreateTexture(_device, desc);
            (desc.Usage, desc.BindFlags, desc.CpuAccess) = (Direct3D.UsageStaging, 0, Direct3D.CpuRead);
            _staging = Direct3D.CreateTexture(_device, desc);
        }
        PaintTo(_frame, 0, moment);
        Direct3D.Copy(_context, _staging, _frame);
        byte* source = Direct3D.Map(_context, _staging, out int sourcePitch);
        try
        {
            for (int y = 0; y < _plan.Height; y++) Buffer.MemoryCopy(source + (long)y * sourcePitch, rows + (long)y * pitch, pitch, _plan.Width * 4);
        }
        finally { Direct3D.Unmap(_context, _staging); }
    }

    public void Dispose()
    {
        foreach (var m in _monitors)
        {
            Com.Close(ref m.Session);
            Com.Close(ref m.Pool);
            Com.Release(ref m.Item);
        }
        _monitors.Clear();
        Com.Release(ref _winrtDevice);
        Com.Release(ref _staging);
        Com.Release(ref _frame);
        _scaler?.Dispose();
        _painter?.Dispose();
        Com.Release(ref _current);
    }
}
