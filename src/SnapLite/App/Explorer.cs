using SnapLite.Interop;

namespace SnapLite.App;

/// <summary>Opens folders in File Explorer, and web pages in the browser.</summary>
internal static unsafe class Explorer
{
    public static void OpenFolder(string folder)
    {
        Directory.CreateDirectory(folder);
        Win32.ShellExecuteW(0, null, folder, null, null, 1);
    }

    /// <summary>The app itself never uses the network; this hands a page to the browser when the user asks for it.</summary>
    public static void OpenPage(string url) => Win32.ShellExecuteW(0, null, url, null, null, 1);

    /// <summary>
    /// Opens the folder of a file with the file selected, in the window that shows this folder already if there is
    /// one. On its own thread, because Explorer can take a second to answer and the shortcuts must keep working.
    /// </summary>
    public static void ShowFile(string path)
    {
        path = Path.GetFullPath(path); // Explorer does not understand forward slashes
        Win32.LetOthersComeToFront();
        var thread = new Thread(() =>
        {
            nint item = Win32.ILCreateFromPathW(path);
            int hr = item == 0 ? -1 : Win32.SHOpenFolderAndSelectItems(item, 0, 0, 0);
            Win32.ILFree(item);
            if (hr < 0) Win32.ShellExecuteW(0, null, "explorer.exe", $"/select,\"{path}\"", null, 1);
        }, 256 * 1024) { IsBackground = true };
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
    }
}
