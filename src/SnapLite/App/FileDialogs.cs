using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.App;

internal static unsafe class FileDialogs
{
    /// <summary>Asks where to save. Returns null when the user cancels; <paramref name="format"/> follows the chosen type.</summary>
    public static string? SaveImage(nint owner, string suggestedPath, ref ImageFormat format)
    {
        string filter = $"{Strings.PngFiles} (*.png)\0*.png\0{Strings.JpgFiles} (*.jpg)\0*.jpg;*.jpeg\0\0";
        string? folder = Path.GetDirectoryName(suggestedPath);
        try { Directory.CreateDirectory(folder!); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            // For example an unplugged drive: let the dialog start in its own default folder.
            folder = null;
        }
        var file = new char[4096];
        // Without the extension, so that switching the type in the dialog gives the matching one.
        Path.GetFileNameWithoutExtension(suggestedPath).CopyTo(file);
        fixed (char* pFile = file, pFilter = filter, pFolder = folder, pExt = ImageExport.Extension(format)[1..])
        {
            var ofn = new OpenFileName
            {
                Size = sizeof(OpenFileName), Owner = owner, Filter = pFilter, FilterIndex = format == ImageFormat.Jpg ? 2 : 1,
                File = pFile, MaxFile = file.Length, InitialDir = pFolder, DefExt = pExt,
                Flags = 0x2 | 0x4 | 0x8 | 0x800 | 0x80000, // overwrite prompt, no read-only box, keep current dir, path must exist, explorer style
            };
            if (Win32.GetSaveFileNameW(&ofn) == 0) return null;
            string path = new(pFile);
            // Exiting the app ends the dialog as if a name had been chosen, but without the folder.
            if (!Path.IsPathFullyQualified(path)) return null;
            format = ImageExport.FormatOf(path, ofn.FilterIndex == 2 ? ImageFormat.Jpg : ImageFormat.Png);
            return path;
        }
    }

    public static string? PickFolder(nint owner)
    {
        var clsid = new Guid("DC1C5A9C-E88A-4DDE-A5A1-60F82A20AEF7");
        var iid = new Guid("D57C7288-D4AD-4768-BE02-9D969532D960");
        if (Win32.CoCreateInstance(clsid, 0, 1, iid, out nint dialog) != 0) return null;
        string? path = null;
        nint* vt = *(nint**)dialog;
        ((delegate* unmanaged<nint, uint, int>)vt[9])(dialog, 0x20 | 0x40); // SetOptions: pick folders, file system only
        if (((delegate* unmanaged<nint, nint, int>)vt[3])(dialog, owner) == 0) // Show
        {
            nint item;
            if (((delegate* unmanaged<nint, nint*, int>)vt[20])(dialog, &item) == 0) // GetResult
            {
                nint name;
                if (((delegate* unmanaged<nint, uint, nint*, int>)(*(nint**)item)[5])(item, 0x80058000, &name) == 0) // GetDisplayName
                {
                    path = Marshal.PtrToStringUni(name);
                    Win32.CoTaskMemFree(name);
                }
                Release(item);
            }
        }
        Release(dialog);
        return path;
    }

    private static void Release(nint obj) => ((delegate* unmanaged<nint, uint>)(*(nint**)obj)[2])(obj);
}
