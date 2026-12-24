using System.Numerics;
using SnapLite.Interop;

namespace SnapLite.Imaging;

/// <summary>A top-down 32-bit DIB that both GDI and plain pointer code can write to.</summary>
internal sealed unsafe class Bitmap32 : IDisposable
{
    private nint _bitmap, _oldBitmap;

    public Bitmap32(int width, int height)
    {
        Width = width;
        Height = height;
        _bitmap = Create(width, height, out uint* bits);
        if (_bitmap == 0) throw new OutOfMemoryException(Strings.BitmapFailed(width, height));
        Bits = bits;
        Hdc = Win32.CreateCompatibleDC(0);
        _oldBitmap = Win32.SelectObject(Hdc, _bitmap);
    }

    /// <summary>Only the bitmap, for Windows to keep, such as the icon of a menu item. Returns 0 when there is no memory for it.</summary>
    public static nint Create(int width, int height, out uint* bits)
    {
        var bi = new BitmapInfoHeader { Size = sizeof(BitmapInfoHeader), Width = width, Height = -height, Planes = 1, BitCount = 32 };
        nint bitmap = Win32.CreateDIBSection(0, &bi, 0, out nint pixels, 0, 0);
        bits = (uint*)pixels;
        return bitmap;
    }

    public int Width { get; }
    public int Height { get; }
    public uint* Bits { get; private set; }
    public nint Hdc { get; private set; }
    public RectI Bounds => new(0, 0, Width, Height);

    /// <summary>Shows as much of the bitmap as fits, from its top left on, once GDI has drawn all of it.</summary>
    public void CopyTo(nint dc, RectI to)
    {
        Win32.GdiFlush();
        Win32.BitBlt(dc, to.L, to.T, to.Width, to.Height, Hdc, 0, 0, Win32.SRCCOPY);
    }

    /// <summary>The whole bitmap, addressed with its own top-left at <paramref name="origin"/>.</summary>
    public Surface AsSurface(PointI origin = default) => new(this, 0, 0, RectI.FromSize(origin.X, origin.Y, Width, Height));

    public void Dispose()
    {
        if (_bitmap == 0) return;
        Win32.SelectObject(Hdc, _oldBitmap);
        Win32.DeleteDC(Hdc);
        Win32.DeleteObject(_bitmap);
        _bitmap = 0;
        Bits = null;
        Hdc = 0;
    }
}

/// <summary>
/// A window onto a bitmap, addressed in image coordinates. Painting code uses it so the same
/// drawing calls work on the full image and on the small tiles used for repainting.
/// </summary>
internal readonly unsafe struct Surface(Bitmap32 bitmap, int bitmapX, int bitmapY, RectI area)
{
    public Bitmap32 Bitmap => bitmap;
    public int BitmapX => bitmapX;
    public int BitmapY => bitmapY;
    public RectI Area => area;

    public Surface Clip(RectI r)
    {
        var c = area.Intersect(r);
        return c.IsEmpty ? new Surface(bitmap, bitmapX, bitmapY, default)
            : new Surface(bitmap, bitmapX + c.L - area.L, bitmapY + c.T - area.T, c);
    }

    public uint* At(int x, int y) => bitmap.Bits + (long)(bitmapY + y - area.T) * bitmap.Width + bitmapX + x - area.L;

    public void Fill(RectI r, uint color)
    {
        r = r.Intersect(area);
        for (int y = r.T; y < r.B; y++) new Span<uint>(At(r.L, y), r.Width).Fill(color);
    }

    public void CopyFrom(Bitmap32 source)
    {
        for (int y = area.T; y < area.B; y++)
            new ReadOnlySpan<uint>(source.Bits + (long)y * source.Width + area.L, area.Width).CopyTo(new Span<uint>(At(area.L, y), area.Width));
    }

    /// <summary>Copies at half brightness, which is how everything outside the selection is shown.</summary>
    public void CopyDimmedFrom(Bitmap32 source)
    {
        var mask = new Vector<uint>(0x007F7F7F);
        for (int y = area.T; y < area.B; y++)
        {
            uint* s = source.Bits + (long)y * source.Width + area.L, d = At(area.L, y);
            int x = 0, w = area.Width;
            for (; x <= w - Vector<uint>.Count; x += Vector<uint>.Count)
                (Vector.ShiftRightLogical(Vector.Load(s + x), 1) & mask).Store(d + x);
            for (; x < w; x++) d[x] = (s[x] >> 1) & 0x007F7F7F;
        }
    }
}
