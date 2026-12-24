using SnapLite.Imaging;

namespace SnapLite.Overlay;

/// <summary>Something the user drew. Coordinates are image pixels.</summary>
internal abstract class Shape
{
    /// <summary>Every pixel the shape can touch.</summary>
    public abstract RectI Bounds { get; }
    public abstract void Draw(Surface s);
}

/// <summary>A shape that is stretched from one point to another while dragging.</summary>
internal abstract class DragShape(PointI start) : Shape
{
    public PointI Start { get; } = start;
    public PointI End { get; private set; } = start;

    /// <param name="p">Mouse position.</param>
    /// <param name="constrain">Shift is held: snap lines to 45° and make boxes square.</param>
    public void MoveEnd(PointI p, bool constrain) => End = constrain ? Constrain(p) : p;

    protected abstract PointI Constrain(PointI p);

    protected PointI SnapAngle(PointI p)
    {
        double dx = p.X - Start.X, dy = p.Y - Start.Y, length = Math.Sqrt(dx * dx + dy * dy);
        double angle = Math.Round(Math.Atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
        return new PointI(Start.X + (int)Math.Round(Math.Cos(angle) * length), Start.Y + (int)Math.Round(Math.Sin(angle) * length));
    }

    protected PointI SnapSquare(PointI p)
    {
        int dx = p.X - Start.X, dy = p.Y - Start.Y, side = Math.Max(Math.Abs(dx), Math.Abs(dy));
        return new PointI(Start.X + (dx < 0 ? -side : side), Start.Y + (dy < 0 ? -side : side));
    }
}

/// <summary>Freehand stroke; with a translucent colour it is the highlighter.</summary>
internal sealed class StrokeShape(PointI start, uint color, float width) : Shape
{
    private readonly List<PointI> _points = [start];
    private RectI _box = RectI.Spanning(start, start);

    public override RectI Bounds => _box.Inflate((int)(width / 2) + 2);

    /// <summary>Adds a point and returns the area that has to be repainted.</summary>
    public RectI Add(PointI p)
    {
        if (p == _points[^1]) return default;
        _points.Add(p);
        var changed = RectI.Spanning(p, p);
        _box = _box.Union(changed);
        // The curve near the end is reshaped by the new point, never further back than this.
        for (int i = Math.Max(0, _points.Count - 4); i < _points.Count; i++) changed = changed.Union(RectI.Spanning(_points[i], _points[i]));
        return changed.Inflate((int)(width / 2) + 2);
    }

    public override void Draw(Surface s)
    {
        using var g = new Graphics2D(s, edgeAligned: false);
        if (_points.Count == 1)
        {
            g.FillEllipse(color, _points[0].X - width / 2, _points[0].Y - width / 2, width, width);
            return;
        }
        // Quadratic curves through the midpoints: smooth, and never outside the points' own box.
        int n = _points.Count;
        var curve = new PointF[1 + 3 * n];
        int k = 0;
        PointF from = _points[0];
        curve[k++] = from;
        void Curve(PointF control, PointF to)
        {
            curve[k++] = new PointF(from.X + (control.X - from.X) * 2 / 3, from.Y + (control.Y - from.Y) * 2 / 3);
            curve[k++] = new PointF(to.X + (control.X - to.X) * 2 / 3, to.Y + (control.Y - to.Y) * 2 / 3);
            curve[k++] = from = to;
        }
        for (int i = 0; i < n - 1; i++)
        {
            PointF a = _points[i], b = _points[i + 1];
            Curve(a, new PointF((a.X + b.X) / 2, (a.Y + b.Y) / 2));
        }
        Curve(_points[^1], _points[^1]);
        g.Beziers(color, width, curve);
    }
}

internal sealed class LineShape(PointI start, uint color, float width, bool arrow) : DragShape(start)
{
    private float HeadLength => Math.Max(width * 4, 12);

    public override RectI Bounds => RectI.Spanning(Start, End).Inflate((int)(arrow ? HeadLength : width / 2) + 2);
    protected override PointI Constrain(PointI p) => SnapAngle(p);

    public override void Draw(Surface s)
    {
        using var g = new Graphics2D(s, edgeAligned: false);
        float dx = End.X - Start.X, dy = End.Y - Start.Y, length = MathF.Sqrt(dx * dx + dy * dy);
        if (!arrow || length < 1)
        {
            g.Lines(color, width, Start, End);
            return;
        }
        float ux = dx / length, uy = dy / length, head = Math.Min(HeadLength, length), half = head * 0.45f;
        float bx = End.X - ux * head, by = End.Y - uy * head;
        if (length > head) g.Lines(color, width, Start, new PointF(bx + ux * head * 0.3f, by + uy * head * 0.3f));
        g.FillPolygon(color, End, new PointF(bx - uy * half, by + ux * half), new PointF(bx + uy * half, by - ux * half));
    }
}

internal sealed class BoxShape(PointI start, uint color, float width) : DragShape(start)
{
    public override RectI Bounds => RectI.Spanning(Start, End).Inflate((int)(width / 2) + 2);
    protected override PointI Constrain(PointI p) => SnapSquare(p);

    public override void Draw(Surface s)
    {
        using var g = new Graphics2D(s, edgeAligned: false);
        g.Rectangle(color, width, Math.Min(Start.X, End.X), Math.Min(Start.Y, End.Y), Math.Abs(End.X - Start.X), Math.Abs(End.Y - Start.Y));
    }
}

internal sealed class EllipseShape(PointI start, uint color, float width) : DragShape(start)
{
    public override RectI Bounds => RectI.Spanning(Start, End).Inflate((int)(width / 2) + 2);
    protected override PointI Constrain(PointI p) => SnapSquare(p);

    public override void Draw(Surface s)
    {
        using var g = new Graphics2D(s, edgeAligned: false);
        g.Ellipse(color, width, Math.Min(Start.X, End.X), Math.Min(Start.Y, End.Y), Math.Abs(End.X - Start.X), Math.Abs(End.Y - Start.Y));
    }
}

/// <summary>A number in a filled circle, to point out one step after the other.</summary>
internal sealed class StepShape(PointI center, int number, uint color, float radius) : Shape
{
    public PointI Center { get; set; } = center;
    public int Number => number;
    private float EdgeWidth => Math.Max(1.5f, radius / 9);

    public override RectI Bounds => RectI.Spanning(Center, Center).Inflate((int)(radius + EdgeWidth / 2) + 4);

    public override void Draw(Surface s)
    {
        // White on most colours, dark on the light ones.
        uint red = color >> 16 & 255, green = color >> 8 & 255, blue = color & 255;
        uint ink = red * 299 + green * 587 + blue * 114 > 170_000 ? 0xFF1B1E24 : 0xFFFFFFFF;
        using (var g = new Graphics2D(s, edgeAligned: false))
        {
            g.FillEllipse(color, Center.X - radius, Center.Y - radius, 2 * radius, 2 * radius);
            g.Ellipse(ink, EdgeWidth, Center.X - radius, Center.Y - radius, 2 * radius, 2 * radius);
        }
        string text = number.ToString();
        int size = (int)(radius * (number < 10 ? 1.2f : 1f)), w = TextPainter.MeasureWidth(text, size, typed: true);
        TextPainter.Draw(s, text, Center.X - w / 2, TextPainter.Centre(Center.Y, 0, size, typed: true), size, ink, typed: true);
    }
}

/// <summary>Replaces an area with large blocks of its average colour, to hide sensitive content.</summary>
internal sealed unsafe class PixelateShape(PointI start, Bitmap32 source, int block) : DragShape(start)
{
    public override RectI Bounds => RectI.Spanning(Start, End).Intersect(source.Bounds);
    protected override PointI Constrain(PointI p) => SnapSquare(p);

    public override void Draw(Surface s)
    {
        var area = Bounds;
        var visible = area.Intersect(s.Area);
        if (visible.IsEmpty) return;
        // Blocks sit on a fixed grid so they do not crawl while the area is being dragged.
        for (int y = visible.T / block * block; y < visible.B; y += block)
            for (int x = visible.L / block * block; x < visible.R; x += block)
            {
                var cell = RectI.FromSize(x, y, block, block).Intersect(area);
                if (!cell.IsEmpty) s.Fill(cell, Average(cell));
            }
    }

    private uint Average(RectI r)
    {
        uint red = 0, green = 0, blue = 0, count = (uint)(r.Width * r.Height);
        for (int y = r.T; y < r.B; y++)
        {
            uint* p = source.Bits + (long)y * source.Width + r.L;
            for (int x = 0; x < r.Width; x++) { uint c = p[x]; red += (c >> 16) & 255; green += (c >> 8) & 255; blue += c & 255; }
        }
        return red / count << 16 | green / count << 8 | blue / count;
    }
}

internal sealed class TextShape(PointI position, string text, uint color, int size) : Shape
{
    public override RectI Bounds
    {
        get
        {
            var (w, h) = TextPainter.Measure(text, size, typed: true);
            return RectI.FromSize(position.X, position.Y, w, h).Inflate(size / 4 + 2);
        }
    }

    public override void Draw(Surface s) => TextPainter.Draw(s, text, position.X, position.Y, size, color, typed: true);
}
