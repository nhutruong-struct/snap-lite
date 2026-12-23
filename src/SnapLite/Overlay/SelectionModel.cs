namespace SnapLite.Overlay;

[Flags]
internal enum HitZone { None = 0, Left = 1, Top = 2, Right = 4, Bottom = 8, Inside = 16 }

/// <summary>The selected rectangle and how mouse drags and arrow keys change it.</summary>
internal sealed class SelectionModel(RectI bounds)
{
    // A new selection starts a little later than the smallest one allowed, because a click often wobbles by a few pixels.
    private const int MinSize = 3, StartSize = 6;
    private enum Drag { None, New, Move, Resize }

    private Drag _drag;
    private RectI _start;
    private PointI _anchor;
    private HitZone _zone;

    public RectI Rect { get; private set; }
    public bool HasSelection => !Rect.IsEmpty;
    public bool IsDragging => _drag != Drag.None;
    /// <summary>Whether the drag sets where an edge goes, rather than moving the whole rectangle.</summary>
    public bool IsShaping => _drag is Drag.New or Drag.Resize;

    /// <param name="p">Point to test.</param>
    /// <param name="outer">How far outside the border still counts as the border.</param>
    /// <param name="inner">How far inside the border still counts as the border.</param>
    public HitZone HitTest(PointI p, int outer, int inner)
    {
        if (!HasSelection || !Rect.Inflate(outer).Contains(p)) return HitZone.None;
        // On a tiny selection the borders must leave room to grab the middle.
        int ix = Math.Min(inner, Rect.Width / 4), iy = Math.Min(inner, Rect.Height / 4);
        var zone = HitZone.None;
        if (p.X < Rect.L + ix) zone |= HitZone.Left; else if (p.X >= Rect.R - ix) zone |= HitZone.Right;
        if (p.Y < Rect.T + iy) zone |= HitZone.Top; else if (p.Y >= Rect.B - iy) zone |= HitZone.Bottom;
        return zone == HitZone.None ? HitZone.Inside : zone;
    }

    public void BeginNew(PointI p) => Begin(Drag.New, p, HitZone.None);
    public void BeginMove(PointI p) => Begin(Drag.Move, p, HitZone.Inside);
    public void BeginResize(PointI p, HitZone zone) => Begin(Drag.Resize, p, zone);

    private void Begin(Drag drag, PointI p, HitZone zone)
    {
        _drag = drag;
        _start = Rect;
        _anchor = bounds.Clamp(p);
        _zone = zone;
    }

    public void DragTo(PointI p)
    {
        p = bounds.Clamp(p);
        int dx = p.X - _anchor.X, dy = p.Y - _anchor.Y;
        switch (_drag)
        {
            case Drag.New:
                var r = RectI.Spanning(_anchor, p);
                // Keep the old selection until the drag is clearly not just a click.
                if (Rect != _start || (r.Width >= StartSize && r.Height >= StartSize)) Rect = r;
                break;
            case Drag.Move:
                Rect = Moved(_start, dx, dy);
                break;
            case Drag.Resize:
                int l = _start.L, t = _start.T, right = _start.R, b = _start.B;
                if (_zone.HasFlag(HitZone.Left)) l += dx;
                if (_zone.HasFlag(HitZone.Right)) right += dx;
                if (_zone.HasFlag(HitZone.Top)) t += dy;
                if (_zone.HasFlag(HitZone.Bottom)) b += dy;
                // Dragging past the opposite edge flips the rectangle.
                Rect = new RectI(Math.Min(l, right), Math.Min(t, b), Math.Max(l, right), Math.Max(t, b)).Intersect(bounds);
                break;
        }
    }

    public void EndDrag()
    {
        if (_drag != Drag.None && (Rect.Width < MinSize || Rect.Height < MinSize)) Rect = _start;
        _drag = Drag.None;
    }

    public void Clear() => Rect = default;

    public void Set(RectI r) => Rect = r.Intersect(bounds);

    public void Nudge(int dx, int dy) => Rect = Moved(Rect, dx, dy);

    public void Grow(int dx, int dy) => Rect = new RectI(Rect.L, Rect.T,
        Math.Clamp(Rect.R + dx, Rect.L + MinSize, bounds.R), Math.Clamp(Rect.B + dy, Rect.T + MinSize, bounds.B));

    private RectI Moved(RectI r, int dx, int dy) => r.Offset(
        Math.Clamp(dx, bounds.L - r.L, bounds.R - r.R), Math.Clamp(dy, bounds.T - r.T, bounds.B - r.B));
}
