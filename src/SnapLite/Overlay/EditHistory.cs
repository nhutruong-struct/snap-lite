using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.Overlay;

/// <summary>
/// Draws shapes straight into the image and keeps the pixels they covered, so undo is a copy
/// and repainting stays fast however many shapes there are.
/// </summary>
internal sealed unsafe class EditHistory(Bitmap32 image, long maxBytes = 256L << 20)
{
    private readonly record struct Entry(Shape Shape, RectI Area, uint[] Before);

    private readonly List<Entry> _done = [];
    private readonly Stack<Shape> _undone = new();
    private long _bytes;
    private int _droppedStep;

    public bool CanUndo => _done.Count > 0;
    public bool CanRedo => _undone.Count > 0;
    /// <summary>The highest number drawn with the step tool so far, or 0.</summary>
    public int LastStep => Math.Max(_droppedStep, _done.Max(e => (e.Shape as StepShape)?.Number) ?? 0);

    /// <summary>Draws the shape and returns the changed area.</summary>
    public RectI Apply(Shape shape)
    {
        _undone.Clear();
        return Commit(shape);
    }

    public RectI Undo()
    {
        if (_done.Count == 0) return default;
        var e = _done[^1];
        _done.RemoveAt(_done.Count - 1);
        _bytes -= e.Before.LongLength * 4;
        _undone.Push(e.Shape);
        CopyPixels(e.Area, e.Before, restore: true);
        return e.Area;
    }

    public RectI Redo() => _undone.TryPop(out var shape) ? Commit(shape) : default;

    private RectI Commit(Shape shape)
    {
        var area = shape.Bounds.Intersect(image.Bounds);
        if (area.IsEmpty) return default;
        var before = new uint[(long)area.Width * area.Height];
        CopyPixels(area, before, restore: false);
        shape.Draw(image.AsSurface().Clip(area));
        _done.Add(new Entry(shape, area, before));
        _bytes += before.LongLength * 4;
        while (_bytes > maxBytes && _done.Count > 1)
        {
            _bytes -= _done[0].Before.LongLength * 4;
            if (_done[0].Shape is StepShape step) _droppedStep = Math.Max(_droppedStep, step.Number); // it stays in the picture
            _done.RemoveAt(0);
        }
        return area;
    }

    private void CopyPixels(RectI area, uint[] buffer, bool restore)
    {
        Win32.GdiFlush();
        for (int y = 0; y < area.Height; y++)
        {
            var row = new Span<uint>(image.Bits + (long)(area.T + y) * image.Width + area.L, area.Width);
            var saved = buffer.AsSpan(y * area.Width, area.Width);
            if (restore) saved.CopyTo(row); else row.CopyTo(saved);
        }
    }
}
