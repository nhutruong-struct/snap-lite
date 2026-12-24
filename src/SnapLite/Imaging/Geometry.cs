using System.Runtime.InteropServices;

namespace SnapLite;

/// <summary>Same layout as Win32 POINT.</summary>
[StructLayout(LayoutKind.Sequential)]
internal readonly record struct PointI(int X, int Y);

[StructLayout(LayoutKind.Sequential)]
internal readonly record struct PointF(float X, float Y)
{
    public static implicit operator PointF(PointI p) => new(p.X, p.Y);
}

/// <summary>Same layout as Win32 RECT; right and bottom are exclusive.</summary>
[StructLayout(LayoutKind.Sequential)]
internal readonly record struct RectI(int L, int T, int R, int B)
{
    public int Width => R - L;
    public int Height => B - T;
    public bool IsEmpty => R <= L || B <= T;

    public static RectI FromSize(int x, int y, int w, int h) => new(x, y, x + w, y + h);

    /// <summary>Smallest rectangle containing both pixels.</summary>
    public static RectI Spanning(PointI a, PointI b) =>
        new(Math.Min(a.X, b.X), Math.Min(a.Y, b.Y), Math.Max(a.X, b.X) + 1, Math.Max(a.Y, b.Y) + 1);

    public bool Contains(PointI p) => p.X >= L && p.X < R && p.Y >= T && p.Y < B;
    public bool Contains(RectI r) => r.L >= L && r.R <= R && r.T >= T && r.B <= B;
    public RectI Inflate(int d) => new(L - d, T - d, R + d, B + d);
    public RectI Offset(int dx, int dy) => new(L + dx, T + dy, R + dx, B + dy);

    public RectI Intersect(RectI o)
    {
        var r = new RectI(Math.Max(L, o.L), Math.Max(T, o.T), Math.Min(R, o.R), Math.Min(B, o.B));
        return r.IsEmpty ? default : r;
    }

    public bool Intersects(RectI o) => !Intersect(o).IsEmpty;

    public RectI Union(RectI o) => IsEmpty ? o : o.IsEmpty ? this
        : new RectI(Math.Min(L, o.L), Math.Min(T, o.T), Math.Max(R, o.R), Math.Max(B, o.B));

    /// <summary>One of a given size in the middle of an area, moved so that all of it is within the bounds.</summary>
    public static RectI InMiddle(RectI area, RectI bounds, int w, int h) => FromSize(
        Math.Clamp(area.L + (area.Width - w) / 2, bounds.L, Math.Max(bounds.L, bounds.R - w)),
        Math.Clamp(area.T + (area.Height - h) / 2, bounds.T, Math.Max(bounds.T, bounds.B - h)), w, h);

    /// <summary>Parts of this rectangle that <paramref name="o"/> does not cover (at most four).</summary>
    public IEnumerable<RectI> Except(RectI o)
    {
        if (IsEmpty) yield break;
        var c = Intersect(o);
        if (c.IsEmpty) { yield return this; yield break; }
        if (T < c.T) yield return new RectI(L, T, R, c.T);
        if (c.B < B) yield return new RectI(L, c.B, R, B);
        if (L < c.L) yield return new RectI(L, c.T, c.L, c.B);
        if (c.R < R) yield return new RectI(c.R, c.T, R, c.B);
    }

    public PointI Clamp(PointI p) => new(Math.Clamp(p.X, L, R - 1), Math.Clamp(p.Y, T, B - 1));
}
