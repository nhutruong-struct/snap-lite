using System.Runtime.InteropServices;
using SnapLite.Interop;

namespace SnapLite.Imaging;

internal enum ImageFormat { Png, Jpg }

/// <summary>A 24-bit copy of part of a capture, so it can be encoded after the capture is freed.</summary>
internal sealed unsafe class PixelCopy : IDisposable
{
    private byte* _data;

    public PixelCopy(Bitmap32 source, RectI area)
    {
        Width = area.Width;
        Height = area.Height;
        Stride = (Width * 3 + 3) & ~3;
        _data = (byte*)NativeMemory.Alloc((nuint)Stride * (nuint)Height);
        Win32.GdiFlush();
        for (int y = 0; y < Height; y++)
        {
            uint* s = source.Bits + (long)(area.T + y) * source.Width + area.L;
            byte* d = _data + (long)y * Stride;
            for (int x = 0; x < Width; x++, d += 3)
            {
                uint c = s[x];
                d[0] = (byte)c; d[1] = (byte)(c >> 8); d[2] = (byte)(c >> 16);
            }
        }
    }

    public int Width { get; }
    public int Height { get; }
    public int Stride { get; }
    public byte* Data => _data;

    public void Dispose()
    {
        NativeMemory.Free(_data);
        _data = null;
    }
}

internal static unsafe class ImageExport
{
    private static readonly Guid s_png = new("557cf406-1a04-11d3-9a73-0000f81ef32e");
    private static readonly Guid s_jpg = new("557cf401-1a04-11d3-9a73-0000f81ef32e");
    private static readonly Guid s_quality = new("1d5be4b5-fa4a-452d-9cdd-5db35105e7eb");

    [StructLayout(LayoutKind.Sequential)]
    private struct EncoderParameters { public uint Count; private readonly uint _pad; public Guid Id; public uint Values, Type; public int* Value; }

    public static string Extension(ImageFormat format) => format == ImageFormat.Jpg ? ".jpg" : ".png";

    public static ImageFormat FormatOf(string path, ImageFormat fallback) => Path.GetExtension(path).ToLowerInvariant() switch
    {
        ".jpg" or ".jpeg" => ImageFormat.Jpg,
        ".png" => ImageFormat.Png,
        _ => fallback,
    };

    // Names already given out: a second capture in the same second must not reuse one that is still being written.
    private static readonly HashSet<string> s_usedNames = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>A file name in <paramref name="folder"/> that does not exist yet and was not returned before.</summary>
    public static string NewFilePath(string folder, ImageFormat format, DateTime time) => NewFilePath(folder, Extension(format), time);

    /// <param name="ext">With the dot, such as ".mp4".</param>
    public static string NewFilePath(string folder, string ext, DateTime time)
    {
        string stem = Path.Combine(folder, $"SnapLite_{time:yyyy-MM-dd_HH-mm-ss}"), path = stem + ext;
        for (int i = 2; File.Exists(path) || s_usedNames.Contains(path); i++) path = $"{stem}_{i}{ext}";
        s_usedNames.Add(path);
        return path;
    }

    /// <summary>Writes to a temporary file first, so a failed save never leaves half an image or damages an existing one.</summary>
    public static void Save(PixelCopy pixels, string path, ImageFormat format, int jpegQuality)
    {
        GdiPlus.EnsureStarted();
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        string temp = path + ".tmp";
        GdiPlus.GdipCreateBitmapFromScan0(pixels.Width, pixels.Height, pixels.Stride, GdiPlus.Format24Rgb, pixels.Data, out nint image);
        int status;
        if (format == ImageFormat.Jpg)
        {
            var parameters = new EncoderParameters { Count = 1, Id = s_quality, Values = 1, Type = 4, Value = &jpegQuality };
            status = GdiPlus.GdipSaveImageToFile(image, temp, s_jpg, &parameters);
        }
        else status = GdiPlus.GdipSaveImageToFile(image, temp, s_png, null);
        GdiPlus.GdipDisposeImage(image);
        if (status != 0)
        {
            File.Delete(temp);
            throw new IOException(Strings.EncodeFailed(status));
        }
        File.Move(temp, path, overwrite: true);
    }

    /// <summary>Puts the area on the clipboard as CF_DIB; Windows derives the other bitmap formats from it.</summary>
    public static bool CopyToClipboard(nint owner, Bitmap32 source, RectI area) => SetClipboard(owner, 8, CreateDib(source, area));

    public static bool CopyToClipboard(nint owner, string text)
    {
        nint memory = Win32.GlobalAlloc(2, (nuint)(text.Length + 1) * 2);
        if (memory != 0)
        {
            var chars = new Span<char>((void*)Win32.GlobalLock(memory), text.Length + 1);
            text.CopyTo(chars);
            chars[^1] = '\0';
            Win32.GlobalUnlock(memory);
        }
        return SetClipboard(owner, 13, memory); // CF_UNICODETEXT
    }

    /// <summary>Gives the memory to the clipboard, or frees it when that fails.</summary>
    private static bool SetClipboard(nint owner, uint format, nint memory)
    {
        if (memory == 0) return false;
        // Another program (clipboard history, Remote Desktop) can hold the clipboard for a moment.
        for (int attempt = 0; attempt < 15; attempt++)
        {
            if (Win32.OpenClipboard(owner) != 0)
            {
                Win32.EmptyClipboard();
                bool ok = Win32.SetClipboardData(format, memory) != 0;
                Win32.CloseClipboard();
                if (!ok) Win32.GlobalFree(memory);
                return ok;
            }
            Thread.Sleep(20);
        }
        Win32.GlobalFree(memory);
        return false;
    }

    private static nint CreateDib(Bitmap32 source, RectI area)
    {
        int w = area.Width, h = area.Height;
        nint memory = Win32.GlobalAlloc(2, (nuint)sizeof(BitmapInfoHeader) + (nuint)w * 4 * (nuint)h);
        if (memory == 0) return 0;
        Win32.GdiFlush();
        byte* p = (byte*)Win32.GlobalLock(memory);
        *(BitmapInfoHeader*)p = new BitmapInfoHeader { Size = sizeof(BitmapInfoHeader), Width = w, Height = h, Planes = 1, BitCount = 32, SizeImage = w * 4 * h };
        uint* dst = (uint*)(p + sizeof(BitmapInfoHeader));
        for (int y = 0; y < h; y++)
        {
            uint* s = source.Bits + (long)(area.B - 1 - y) * source.Width + area.L, d = dst + (long)y * w;
            // Opaque alpha: some programs treat a zero alpha byte as fully transparent.
            for (int x = 0; x < w; x++) d[x] = s[x] | 0xFF000000;
        }
        Win32.GlobalUnlock(memory);
        return memory;
    }
}
