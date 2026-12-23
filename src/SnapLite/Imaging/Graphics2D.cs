using System.Runtime.InteropServices;

namespace SnapLite.Imaging;

internal static unsafe partial class GdiPlus
{
    public const int Format32Rgb = 0x00022009, Format24Rgb = 0x00021808;
    private static nuint s_token;

    [StructLayout(LayoutKind.Sequential)]
    private struct StartupInput { public uint Version; public nint DebugCallback; public int NoThread, NoCodecs; }

    public static void EnsureStarted()
    {
        if (s_token != 0) return;
        var input = new StartupInput { Version = 1 };
        int status = GdiplusStartup(out s_token, &input, 0);
        if (status != 0) throw new InvalidOperationException(Strings.GdiPlusFailed(status));
    }

    [LibraryImport("gdiplus")] private static partial int GdiplusStartup(out nuint token, StartupInput* input, nint output);
    [LibraryImport("gdiplus")] public static partial int GdipCreateBitmapFromScan0(int w, int h, int stride, int format, void* scan0, out nint bitmap);
    [LibraryImport("gdiplus")] public static partial int GdipGetImageGraphicsContext(nint image, out nint graphics);
    [LibraryImport("gdiplus")] public static partial int GdipDeleteGraphics(nint graphics);
    [LibraryImport("gdiplus")] public static partial int GdipDisposeImage(nint image);
    [LibraryImport("gdiplus", StringMarshalling = StringMarshalling.Utf16)] public static partial int GdipSaveImageToFile(nint image, string file, in Guid encoder, void* parameters);
    [LibraryImport("gdiplus")] public static partial int GdipSetSmoothingMode(nint g, int mode);
    [LibraryImport("gdiplus")] public static partial int GdipSetPixelOffsetMode(nint g, int mode);
    [LibraryImport("gdiplus")] public static partial int GdipTranslateWorldTransform(nint g, float dx, float dy, int order);
    [LibraryImport("gdiplus")] public static partial int GdipCreatePen1(uint argb, float width, int unit, out nint pen);
    [LibraryImport("gdiplus")] public static partial int GdipSetPenLineCap197819(nint pen, int start, int end, int dash);
    [LibraryImport("gdiplus")] public static partial int GdipSetPenLineJoin(nint pen, int join);
    [LibraryImport("gdiplus")] public static partial int GdipDeletePen(nint pen);
    [LibraryImport("gdiplus")] public static partial int GdipCreateSolidFill(uint argb, out nint brush);
    [LibraryImport("gdiplus")] public static partial int GdipDeleteBrush(nint brush);
    [LibraryImport("gdiplus")] public static partial int GdipDrawLines(nint g, nint pen, PointF* points, int count);
    [LibraryImport("gdiplus")] public static partial int GdipDrawBeziers(nint g, nint pen, PointF* points, int count);
    [LibraryImport("gdiplus")] public static partial int GdipDrawPolygon(nint g, nint pen, PointF* points, int count);
    [LibraryImport("gdiplus")] public static partial int GdipFillPolygon(nint g, nint brush, PointF* points, int count, int mode);
    [LibraryImport("gdiplus")] public static partial int GdipDrawRectangle(nint g, nint pen, float x, float y, float w, float h);
    [LibraryImport("gdiplus")] public static partial int GdipDrawArc(nint g, nint pen, float x, float y, float w, float h, float start, float sweep);
    [LibraryImport("gdiplus")] public static partial int GdipFillEllipse(nint g, nint brush, float x, float y, float w, float h);
    [LibraryImport("gdiplus")] public static partial int GdipDrawEllipse(nint g, nint pen, float x, float y, float w, float h);
    [LibraryImport("gdiplus")] public static partial int GdipCreatePath(int mode, out nint path);
    [LibraryImport("gdiplus")] public static partial int GdipDeletePath(nint path);
    [LibraryImport("gdiplus")] public static partial int GdipAddPathArc(nint path, float x, float y, float w, float h, float start, float sweep);
    [LibraryImport("gdiplus")] public static partial int GdipClosePathFigure(nint path);
    [LibraryImport("gdiplus")] public static partial int GdipFillPath(nint g, nint brush, nint path);
    [LibraryImport("gdiplus")] public static partial int GdipDrawPath(nint g, nint pen, nint path);
}

/// <summary>Anti-aliased drawing onto a <see cref="Surface"/> in image coordinates. Colours are 0xAARRGGBB.</summary>
internal readonly unsafe ref struct Graphics2D
{
    private readonly nint _bitmap, _graphics;

    /// <param name="surface">Where to draw; drawing outside its area is clipped away.</param>
    /// <param name="edgeAligned">True when integer coordinates mean pixel edges (UI), false when they mean pixel centres (mouse positions).</param>
    public Graphics2D(Surface surface, bool edgeAligned)
    {
        GdiPlus.EnsureStarted();
        Interop.Win32.GdiFlush();
        var a = surface.Area;
        if (a.IsEmpty) return;
        GdiPlus.GdipCreateBitmapFromScan0(a.Width, a.Height, surface.Bitmap.Width * 4, GdiPlus.Format32Rgb, surface.At(a.L, a.T), out _bitmap);
        GdiPlus.GdipGetImageGraphicsContext(_bitmap, out _graphics);
        GdiPlus.GdipSetSmoothingMode(_graphics, 4);
        if (edgeAligned) GdiPlus.GdipSetPixelOffsetMode(_graphics, 4);
        GdiPlus.GdipTranslateWorldTransform(_graphics, -a.L, -a.T, 0);
    }

    public void Dispose()
    {
        if (_graphics != 0) GdiPlus.GdipDeleteGraphics(_graphics);
        if (_bitmap != 0) GdiPlus.GdipDisposeImage(_bitmap);
    }

    private static nint RoundPen(uint color, float width)
    {
        GdiPlus.GdipCreatePen1(color, width, 2, out nint pen);
        GdiPlus.GdipSetPenLineCap197819(pen, 2, 2, 0);
        GdiPlus.GdipSetPenLineJoin(pen, 2);
        return pen;
    }

    public void Lines(uint color, float width, params ReadOnlySpan<PointF> points)
    {
        nint pen = RoundPen(color, width);
        fixed (PointF* p = points) GdiPlus.GdipDrawLines(_graphics, pen, p, points.Length);
        GdiPlus.GdipDeletePen(pen);
    }

    public void Beziers(uint color, float width, ReadOnlySpan<PointF> points)
    {
        nint pen = RoundPen(color, width);
        fixed (PointF* p = points) GdiPlus.GdipDrawBeziers(_graphics, pen, p, points.Length);
        GdiPlus.GdipDeletePen(pen);
    }

    public void Polygon(uint color, float width, params ReadOnlySpan<PointF> points)
    {
        nint pen = RoundPen(color, width);
        fixed (PointF* p = points) GdiPlus.GdipDrawPolygon(_graphics, pen, p, points.Length);
        GdiPlus.GdipDeletePen(pen);
    }

    public void FillPolygon(uint color, params ReadOnlySpan<PointF> points)
    {
        GdiPlus.GdipCreateSolidFill(color, out nint brush);
        fixed (PointF* p = points) GdiPlus.GdipFillPolygon(_graphics, brush, p, points.Length, 0);
        GdiPlus.GdipDeleteBrush(brush);
    }

    public void Rectangle(uint color, float width, float x, float y, float w, float h)
    {
        GdiPlus.GdipCreatePen1(color, width, 2, out nint pen);
        GdiPlus.GdipDrawRectangle(_graphics, pen, x, y, w, h);
        GdiPlus.GdipDeletePen(pen);
    }

    public void Arc(uint color, float width, float x, float y, float w, float h, float start, float sweep)
    {
        nint pen = RoundPen(color, width);
        GdiPlus.GdipDrawArc(_graphics, pen, x, y, w, h, start, sweep);
        GdiPlus.GdipDeletePen(pen);
    }

    public void Ellipse(uint color, float width, float x, float y, float w, float h)
    {
        nint pen = RoundPen(color, width);
        GdiPlus.GdipDrawEllipse(_graphics, pen, x, y, w, h);
        GdiPlus.GdipDeletePen(pen);
    }

    public void FillEllipse(uint color, float x, float y, float w, float h)
    {
        GdiPlus.GdipCreateSolidFill(color, out nint brush);
        GdiPlus.GdipFillEllipse(_graphics, brush, x, y, w, h);
        GdiPlus.GdipDeleteBrush(brush);
    }

    private static nint RoundPath(float l, float t, float r, float b, float radius)
    {
        float d = Math.Min(radius * 2, Math.Min(r - l, b - t));
        GdiPlus.GdipCreatePath(0, out nint path);
        GdiPlus.GdipAddPathArc(path, l, t, d, d, 180, 90);
        GdiPlus.GdipAddPathArc(path, r - d, t, d, d, 270, 90);
        GdiPlus.GdipAddPathArc(path, r - d, b - d, d, d, 0, 90);
        GdiPlus.GdipAddPathArc(path, l, b - d, d, d, 90, 90);
        GdiPlus.GdipClosePathFigure(path);
        return path;
    }

    /// <summary>The outline of a rectangle with rounded corners.</summary>
    public void RoundFrame(uint color, float width, float x, float y, float w, float h, float radius)
    {
        nint path = RoundPath(x, y, x + w, y + h, radius);
        GdiPlus.GdipCreatePen1(color, width, 2, out nint pen);
        GdiPlus.GdipDrawPath(_graphics, pen, path);
        GdiPlus.GdipDeletePen(pen);
        GdiPlus.GdipDeletePath(path);
    }

    public void RoundRect(RectI r, float radius, uint fill, uint border = 0)
    {
        float inset = border != 0 ? 0.5f : 0;
        nint path = RoundPath(r.L + inset, r.T + inset, r.R - inset, r.B - inset, radius);
        GdiPlus.GdipCreateSolidFill(fill, out nint brush);
        GdiPlus.GdipFillPath(_graphics, brush, path);
        GdiPlus.GdipDeleteBrush(brush);
        if (border != 0)
        {
            GdiPlus.GdipCreatePen1(border, 1, 2, out nint pen);
            GdiPlus.GdipDrawPath(_graphics, pen, path);
            GdiPlus.GdipDeletePen(pen);
        }
        GdiPlus.GdipDeletePath(path);
    }
}
