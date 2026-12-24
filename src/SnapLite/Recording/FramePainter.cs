using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// Draws the latest picture into a frame of the video on the GPU, and the mouse pointer, the marks of its clicks and
/// the time over it: every frame has the pointer in its own place, however rarely the screen itself is refreshed.
/// A plain copy of the picture will not do, although it looks the same: with NVIDIA's encoder, a frame that was copied
/// showed what was drawn into the picture after the copy, in most frames of the first 200 ms.
/// </summary>
internal sealed unsafe class FramePainter : IDisposable
{
    /// <summary>All animated pointers that come with Windows change this often.</summary>
    private const long StepTime = RecordingClock.Second / 20;
    private const int MaxSteps = 64;

    private readonly nint _device;
    private readonly VideoPlan _plan;
    private readonly PointerPath? _path;
    private readonly ClickRings? _rings;
    private readonly nint _context, _picture, _vertex, _pixel, _pointer, _exact, _sampler, _blending;
    /// <summary>The ring of a click, once for every step of its way.</summary>
    private readonly List<nint> _ring = [];
    private readonly int _ringSize;
    private readonly Stamp _stamp;
    private readonly float _scale; // of the monitor, in the video
    /// <summary>What to add to a moment for the time of day, in the same 100 ns units.</summary>
    private readonly long _timeOfDay = DateTime.Now.Ticks - RecordingClock.Now;
    private long _second;
    private nint _stamped;

    /// <summary>The pointer as it looks on black and on white, once for every step of its animation.</summary>
    private readonly List<(nint OnBlack, nint OnWhite)> _steps = [];
    private nint _cursor;
    private PointI _hotspot;
    private int _width, _height; // in the video

    /// <param name="picture">A texture of the video's size.</param>
    /// <param name="path">The way of the pointer, if it is to be drawn.</param>
    /// <param name="rings">The clicks, if they are to be marked.</param>
    /// <param name="screenScale">Of the monitor: 1.5 for 150 %.</param>
    /// <param name="stamp">Where the date and time go, if at all.</param>
    public FramePainter(nint device, VideoPlan plan, nint picture, PointerPath? path, ClickRings? rings = null, float screenScale = 1,
        StampPlace stamp = StampPlace.None)
    {
        (_device, _plan, _path, _rings, _stamp) = (device, plan, path, rings, new Stamp(stamp));
        _scale = screenScale * ScaleX; // after the plan, which it depends on
        try
        {
            _picture = Direct3D.CreateView(device, picture);
            _vertex = Direct3D.CreateShader(device, 12, ScaleShaders.Vertex);
            _pixel = Direct3D.CreateShader(device, 15, ScaleShaders.Pixel);
            _pointer = Direct3D.CreateShader(device, 15, ScaleShaders.Pointer);
            _exact = Direct3D.CreateSampler(device, smooth: false);
            _sampler = Direct3D.CreateSampler(device, smooth: plan.IsReduced);
            _context = Com.Get(device, 27, 0, "CreateDeferredContext");
            _blending = Direct3D.CreateBlending(device);
            if (rings == null) return;
            _ringSize = ClickRings.SizeOf(_scale);
            var pixels = new uint[_ringSize * _ringSize];
            for (int step = 0; step < ClickRings.Steps; step++)
            {
                ClickRings.Draw(pixels, _ringSize, step, _scale);
                fixed (uint* p = pixels) _ring.Add(View(p, _ringSize, _ringSize));
            }
        }
        catch
        {
            Dispose();
            throw;
        }
    }

    private float ScaleX => (float)_plan.Width / _plan.Source.Width;
    private float ScaleY => (float)_plan.Height / _plan.Source.Height;

    /// <param name="frame">A render-target texture of the video's size, or an array of them.</param>
    /// <param name="moment">When the pointer was where it is drawn, on the clock of <see cref="RecordingClock.Now"/>.</param>
    public void Paint(nint context, nint frame, uint slice, long moment)
    {
        nint target = Direct3D.CreateTargetView(_device, frame, slice);
        Direct3D.DrawOver(_context, target, new RectI(0, 0, _plan.Width, _plan.Height), [_picture], _exact, _vertex, _pixel);
        if (_path?.For(moment) is var (x, y, cursor))
        {
            if (cursor != _cursor) Load(cursor);
            if (_steps.Count > 0)
            {
                var place = RectI.FromSize(
                    (int)MathF.Round((x - _hotspot.X - _plan.Source.L) * ScaleX),
                    (int)MathF.Round((y - _hotspot.Y - _plan.Source.T) * ScaleY), _width, _height);
                var (onBlack, onWhite) = _steps[(int)(moment / StepTime % _steps.Count)];
                Direct3D.DrawOver(_context, target, place, [_picture, onBlack, onWhite], _sampler, _vertex, _pointer);
            }
        }
        DrawRings(target, moment);
        DrawTime(target, moment);
        Com.Release(target);
        // As one call: Media Foundation uses the same device from its own threads and must not come between.
        nint commands = Com.Get(_context, 114, 0, "FinishCommandList");
        Direct3D.Execute(context, commands);
        Com.Release(commands);
    }

    private void DrawRings(nint target, long moment)
    {
        Span<(PointI At, int Step)> rings = stackalloc (PointI, int)[8];
        int count = _rings?.For(moment, rings) ?? 0;
        if (count == 0) return;
        Direct3D.SetBlending(_context, _blending);
        foreach (var (at, step) in rings[..count])
        {
            // The middle of the pixel that was clicked.
            float x = (at.X + 0.5f - _plan.Source.L) * ScaleX, y = (at.Y + 0.5f - _plan.Source.T) * ScaleY;
            var place = RectI.FromSize((int)MathF.Round(x - _ringSize / 2f), (int)MathF.Round(y - _ringSize / 2f), _ringSize, _ringSize);
            Direct3D.DrawOver(_context, target, place, [_ring[step]], _exact, _vertex, _pixel);
        }
        Direct3D.SetBlending(_context, 0);
    }

    /// <summary>The time of day at that moment. Its picture is made anew once a second.</summary>
    private void DrawTime(nint target, long moment)
    {
        long second = (moment + _timeOfDay) / RecordingClock.Second;
        if (second != _second)
        {
            _second = second;
            _stamp.Time = new DateTime(second * RecordingClock.Second);
            if (_stamp.Fit(new RectI(0, 0, _plan.Width, _plan.Height), _scale))
            {
                Com.Release(ref _stamped);
                fixed (uint* p = _stamp.Pixels) _stamped = View(p, _stamp.Rect.Width, _stamp.Rect.Height);
            }
        }
        if (_stamp.Rect.IsEmpty) return;
        Direct3D.SetBlending(_context, _blending);
        Direct3D.DrawOver(_context, target, _stamp.Rect, [_stamped], _exact, _vertex, _pixel);
        Direct3D.SetBlending(_context, 0);
    }

    private nint View(uint* pixels, int w, int h)
    {
        nint texture = Direct3D.CreateTexture(_device, TextureDesc.Bgra(w, h), pixels, w * 4);
        try { return Direct3D.CreateView(_device, texture); }
        finally { Com.Release(texture); }
    }

    private void Load(nint cursor)
    {
        Unload();
        _cursor = cursor;
        // The pointer belongs to another app and may be gone by now; then there is none until the next one.
        if (Win32.GetIconInfo(cursor, out var icon) == 0) return;
        int* bitmap = stackalloc int[8]; // BITMAP: type, width, height, …
        // Without a colour bitmap, the mask holds two pictures, one above the other.
        bool known = Win32.GetObjectW(icon.Color != 0 ? icon.Color : icon.Mask, 32, bitmap) != 0;
        int w = bitmap[1], h = icon.Color != 0 ? bitmap[2] : bitmap[2] / 2;
        if (icon.Mask != 0) Win32.DeleteObject(icon.Mask);
        if (icon.Color != 0) Win32.DeleteObject(icon.Color);
        if (!known || w <= 0 || h <= 0) return;

        _hotspot = new PointI(icon.XHotspot, icon.YHotspot);
        (_width, _height) = (Math.Max(1, (int)MathF.Round(w * ScaleX)), Math.Max(1, (int)MathF.Round(h * ScaleY)));
        using var black = new Bitmap32(w, h);
        using var white = new Bitmap32(w, h);
        uint[] first = [];
        for (int step = 0; step < MaxSteps && Draw(black, 0xFF000000, step) && Draw(white, 0xFFFFFFFF, step); step++)
        {
            Win32.GdiFlush();
            // Windows draws a pointer that is not animated for any step.
            var pixels = new ReadOnlySpan<uint>(black.Bits, w * h);
            if (step == 0) first = pixels.ToArray();
            else if (step == 1 && pixels.SequenceEqual(first)) break;
            _steps.Add((View(black.Bits, w, h), View(white.Bits, w, h)));
        }

        bool Draw(Bitmap32 b, uint back, int step)
        {
            b.AsSurface().Fill(b.Bounds, back);
            return Win32.DrawIconEx(b.Hdc, 0, 0, cursor, 0, 0, (uint)step, 0, 3) != 0;
        }
    }

    private void Unload()
    {
        foreach (var (onBlack, onWhite) in _steps)
        {
            Com.Release(onBlack);
            Com.Release(onWhite);
        }
        _steps.Clear();
    }

    public void Dispose()
    {
        Unload();
        foreach (nint o in _ring) Com.Release(o);
        foreach (nint o in (ReadOnlySpan<nint>)[_stamped, _context, _picture, _vertex, _pixel, _pointer, _exact, _sampler, _blending]) Com.Release(o);
    }
}
