using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.App;

/// <summary>A menu of Windows with icons, light or dark. Being a real menu, it works with the keyboard and screen readers.</summary>
internal sealed unsafe class PopupMenu : IDisposable
{
    private readonly nint _menu = Win32.CreatePopupMenu();
    private readonly List<nint> _icons = [];
    private readonly PointI _at;
    private readonly float _scale;

    /// <summary>A menu that opens at the mouse.</summary>
    public PopupMenu()
    {
        Win32.GetCursorPos(out _at);
        nint monitor = Win32.MonitorFromRect(RectI.Spanning(_at, _at), 2);
        _scale = Win32.GetDpiForMonitor(monitor, 0, out uint dpi, out _) == 0 ? dpi / 96f : 1;
    }

    /// <param name="text">The key shown on the right follows after a tab.</param>
    public void Add(int id, string text, Glyph? glyph = null, bool isChecked = false)
    {
        Win32.AppendMenuW(_menu, isChecked ? 0x8u : 0, id, text);
        if (glyph is not { } g) return;
        nint icon = IconBitmap(g, (int)(18 * _scale), Appearance.Colors.Text);
        if (icon == 0) return;
        _icons.Add(icon);
        const uint bitmap = 0x80;
        var info = new MenuItemInfo { Size = sizeof(MenuItemInfo), Mask = bitmap, Item = icon };
        Win32.SetMenuItemInfoW(_menu, (uint)id, 0, info);
    }

    public void AddSeparator() => Win32.AppendMenuW(_menu, 0x800, 0, null);

    public void SetDefault(int id) => Win32.SetMenuDefaultItem(_menu, (uint)id, 0);

    /// <summary>Waits for the user; returns what was chosen, or 0.</summary>
    public int Show(nint owner)
    {
        Appearance.ApplyToMenus();
        Win32.SetForegroundWindow(owner); // otherwise the menu does not close when clicking elsewhere
        return Win32.TrackPopupMenuEx(_menu, 0x100 | 0x2, _at.X, _at.Y, owner, 0);
    }

    /// <summary>
    /// A bitmap with premultiplied alpha, as menus want it. GDI+ is given none to draw on: what an icon looks like on
    /// black and on white tells how much it covers.
    /// </summary>
    internal static nint IconBitmap(Glyph glyph, int size, uint ink)
    {
        using var black = new Bitmap32(size, size);
        using var white = new Bitmap32(size, size);
        white.AsSurface().Fill(white.Bounds, 0xFFFFFFFF);
        foreach (var b in (ReadOnlySpan<Bitmap32>)[black, white])
        {
            using var g = new Graphics2D(b.AsSurface(), edgeAligned: true);
            Icons.Draw(g, glyph, b.Bounds, ink, size / 20f);
        }
        var bi = new BitmapInfoHeader { Size = sizeof(BitmapInfoHeader), Width = size, Height = -size, Planes = 1, BitCount = 32 };
        nint bitmap = Win32.CreateDIBSection(0, &bi, 0, out nint bits, 0, 0);
        if (bitmap == 0) return 0;
        for (int i = 0; i < size * size; i++)
        {
            uint onBlack = black.Bits[i] & 0xFFFFFF, onWhite = white.Bits[i] & 0xFFFFFF;
            uint alpha = 255 - ((onWhite >> 8 & 255) - (onBlack >> 8 & 255));
            ((uint*)bits)[i] = Math.Min(alpha, 255) << 24 | onBlack;
        }
        return bitmap;
    }

    public void Dispose()
    {
        Win32.DestroyMenu(_menu);
        foreach (nint icon in _icons) Win32.DeleteObject(icon);
    }
}

/// <summary>MENUITEMINFOW.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct MenuItemInfo
{
    public int Size;
    public uint Mask, Type, State, Id;
    public nint SubMenu, Checked, Unchecked, Data, Text;
    public uint Length;
    public nint Item;
}
