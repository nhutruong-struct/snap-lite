using System.Runtime.InteropServices;

[assembly: System.Runtime.CompilerServices.DisableRuntimeMarshalling]

namespace SnapLite.Interop;

[StructLayout(LayoutKind.Sequential)]
internal struct Msg { public nint Hwnd; public uint Message; public nint WParam, LParam; public uint Time; public PointI Pt; public uint Private; }

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct WndClassEx
{
    public int Size; public uint Style;
    public delegate* unmanaged<nint, uint, nint, nint, nint> WndProc;
    public int ClsExtra, WndExtra; public nint Instance, Icon, Cursor, Background; public char* MenuName, ClassName; public nint IconSm;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct PaintStruct { public nint Hdc; public int Erase; public RectI Paint; public int Restore, IncUpdate; public fixed byte Reserved[32]; }

[StructLayout(LayoutKind.Sequential)]
internal struct BitmapInfoHeader { public int Size, Width, Height; public short Planes, BitCount; public int Compression, SizeImage, XPels, YPels, ClrUsed, ClrImportant; }

[StructLayout(LayoutKind.Sequential)]
internal struct MonitorInfo { public int Size; public RectI Monitor, Work; public uint Flags; }

[StructLayout(LayoutKind.Sequential)]
internal struct CursorInfo { public int Size, Flags; public nint Cursor; public PointI Pos; }

[StructLayout(LayoutKind.Sequential)]
internal struct IconInfo { public int IsIcon, XHotspot, YHotspot; public nint Mask, Color; }

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct NotifyIconData
{
    public int Size; public nint Hwnd; public uint Id, Flags, CallbackMessage; public nint Icon;
    public fixed char Tip[128]; public uint State, StateMask; public fixed char Info[256]; public uint Version;
    public fixed char InfoTitle[64]; public uint InfoFlags; public Guid Item; public nint BalloonIcon;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct OpenFileName
{
    public int Size; public nint Owner, Instance; public char* Filter, CustomFilter; public int MaxCustFilter, FilterIndex;
    public char* File; public int MaxFile; public char* FileTitle; public int MaxFileTitle; public char* InitialDir, Title;
    public uint Flags; public short FileOffset, FileExtension; public char* DefExt; public nint CustData, Hook; public char* TemplateName;
    public nint Reserved; public int Reserved2; public uint FlagsEx;
}

[StructLayout(LayoutKind.Sequential)]
internal struct CompositionForm { public uint Style; public PointI Pos; public RectI Area; }

/// <summary>GUITHREADINFO.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct GuiThreadInfo { public int Size; public uint Flags; public nint Active, Focus, Capture, MenuOwner, MoveSize, Caret; public RectI CaretRect; }

/// <summary>An INPUT structure left all zero: a mouse event that does nothing.</summary>
[StructLayout(LayoutKind.Sequential, Size = 40)]
internal struct EmptyInput { private readonly ulong _type; }

[StructLayout(LayoutKind.Sequential)]
internal struct SizeI { public int W, H; }

/// <summary>STARTUPINFOW, of which only the size is set.</summary>
[StructLayout(LayoutKind.Sequential, Size = 104)]
internal struct StartupInfo { public int Size; }

[StructLayout(LayoutKind.Sequential)]
internal struct ProcessInformation { public nint Process, Thread; public uint ProcessId, ThreadId; }

[StructLayout(LayoutKind.Sequential)]
internal struct CopyData { public nint Data; public int Size; public nint Pointer; }

[StructLayout(LayoutKind.Sequential)]
internal struct TextMetric
{
    public int Height, Ascent, Descent, InternalLeading, ExternalLeading, AveCharWidth, MaxCharWidth, Weight, Overhang, AspectX, AspectY;
    public char First, Last, Default, Break; public byte Italic, Underlined, StruckOut, PitchAndFamily, CharSet;
}

internal static unsafe partial class Win32
{
    public const uint WM_DESTROY = 0x2, WM_SETFOCUS = 0x7, WM_KILLFOCUS = 0x8, WM_SETFONT = 0x30, WM_PAINT = 0xF, WM_CLOSE = 0x10, WM_ERASEBKGND = 0x14, WM_SETCURSOR = 0x20,
        WM_DISPLAYCHANGE = 0x7E, WM_NCHITTEST = 0x84, WM_NCMOUSEMOVE = 0xA0, WM_KEYDOWN = 0x100, WM_KEYUP = 0x101, WM_CHAR = 0x102, WM_SYSKEYDOWN = 0x104, WM_SYSKEYUP = 0x105,
        WM_IME_STARTCOMPOSITION = 0x10D, WM_COMMAND = 0x111, WM_TIMER = 0x113, WM_CTLCOLOREDIT = 0x133, WM_CTLCOLORBTN = 0x135, WM_CTLCOLORSTATIC = 0x138, WM_MOUSEMOVE = 0x200, WM_LBUTTONDOWN = 0x201,
        WM_LBUTTONUP = 0x202, WM_RBUTTONUP = 0x205, WM_NOTIFY = 0x4E, WM_SETTINGCHANGE = 0x1A, WM_MOUSEWHEEL = 0x20A, WM_CAPTURECHANGED = 0x215, WM_DPICHANGED = 0x2E0, WM_HOTKEY = 0x312,
        WM_QUERYENDSESSION = 0x11, WM_ENDSESSION = 0x16, WM_COPYDATA = 0x4A, WM_APP = 0x8000;
    public const uint WS_POPUP = 0x80000000, WS_CHILD = 0x40000000, WS_VISIBLE = 0x10000000, WS_CAPTION = 0xC00000, WS_SYSMENU = 0x80000,
        WS_TABSTOP = 0x10000, WS_CLIPCHILDREN = 0x2000000;
    public const uint WS_EX_TOPMOST = 0x8, WS_EX_TRANSPARENT = 0x20, WS_EX_TOOLWINDOW = 0x80, WS_EX_LAYERED = 0x80000, WS_EX_NOACTIVATE = 0x08000000;
    public const int GWL_EXSTYLE = -20;
    public const uint DWMWA_EXTENDED_FRAME_BOUNDS = 9, DWMWA_CLOAKED = 14;
    public const uint SRCCOPY = 0x00CC0020;
    public const nint HKEY_CURRENT_USER = unchecked((int)0x80000001);
    public const int SW_HIDE = 0, SW_SHOWNOACTIVATE = 4, SW_SHOW = 5, SW_SHOWNA = 8;
    public const nint HWND_TOPMOST = -1;
    public const uint SWP_NOSIZE = 0x1, SWP_NOMOVE = 0x2, SWP_NOZORDER = 0x4, SWP_NOACTIVATE = 0x10, SWP_SHOWWINDOW = 0x40;
    public const uint MB_ICONERROR = 0x10, MB_ICONWARNING = 0x30;
    public const uint MONITOR_DEFAULTTONEAREST = 2;
    public const int VK_BACK = 8, VK_TAB = 9, VK_RETURN = 13, VK_SHIFT = 16, VK_CONTROL = 17, VK_MENU = 18, VK_ESCAPE = 27, VK_END = 35, VK_HOME = 36,
        VK_LEFT = 37, VK_UP = 38, VK_RIGHT = 39, VK_DOWN = 40, VK_SNAPSHOT = 44, VK_DELETE = 46, VK_LWIN = 91, VK_RWIN = 92;

    // ---- user32
    [LibraryImport("user32")] public static partial int GetSystemMetrics(int index);
    [LibraryImport("user32")] public static partial nint GetDC(nint hwnd);
    [LibraryImport("user32")] public static partial int ReleaseDC(nint hwnd, nint dc);
    [LibraryImport("user32", SetLastError = true)] public static partial ushort RegisterClassExW(WndClassEx* wc);
    [LibraryImport("user32", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)]
    public static partial nint CreateWindowExW(uint exStyle, string cls, string? title, uint style, int x, int y, int w, int h, nint parent, nint menu, nint inst, nint param);
    [LibraryImport("user32")] public static partial nint DefWindowProcW(nint hwnd, uint msg, nint wp, nint lp);
    [LibraryImport("user32")] public static partial nint CallWindowProcW(nint proc, nint hwnd, uint msg, nint wp, nint lp);
    [LibraryImport("user32")] public static partial nint SetWindowLongPtrW(nint hwnd, int index, nint value);
    [LibraryImport("user32")] public static partial int DestroyWindow(nint hwnd);
    [LibraryImport("user32")] public static partial nint GetDlgItem(nint hwnd, int id);
    [LibraryImport("user32")] public static partial int IsChild(nint parent, nint hwnd);
    [LibraryImport("user32")] public static partial int ShowWindow(nint hwnd, int cmd);
    [LibraryImport("user32")] public static partial int SetWindowPos(nint hwnd, nint after, int x, int y, int w, int h, uint flags);
    [LibraryImport("user32")] public static partial int MoveWindow(nint hwnd, int x, int y, int w, int h, int repaint);
    [LibraryImport("user32")] public static partial int SetForegroundWindow(nint hwnd);
    [LibraryImport("user32")] public static partial nint GetForegroundWindow();
    [LibraryImport("user32")] public static partial int GetGUIThreadInfo(uint thread, ref GuiThreadInfo info);
    [LibraryImport("user32")] public static partial int GetMessageW(out Msg msg, nint hwnd, uint min, uint max);
    [LibraryImport("user32")] public static partial int TranslateMessage(in Msg msg);
    [LibraryImport("user32")] public static partial nint DispatchMessageW(in Msg msg);
    [LibraryImport("user32")] public static partial int IsDialogMessageW(nint dlg, in Msg msg);
    [LibraryImport("user32")] public static partial void PostQuitMessage(int code);
    [LibraryImport("user32")] public static partial int PostMessageW(nint hwnd, uint msg, nint wp, nint lp);
    [LibraryImport("user32")] public static partial nint SendMessageW(nint hwnd, uint msg, nint wp, nint lp);
    [LibraryImport("user32")] public static partial nint SendMessageTimeoutW(nint hwnd, uint msg, nint wp, nint lp, uint flags, uint ms, out nint result);
    [LibraryImport("user32")] public static partial int InvalidateRect(nint hwnd, in RectI rect, int erase);
    [LibraryImport("user32")] public static partial int UpdateWindow(nint hwnd);
    [LibraryImport("user32")] public static partial int GetUpdateRgn(nint hwnd, nint rgn, int erase);
    [LibraryImport("user32")] public static partial nint BeginPaint(nint hwnd, out PaintStruct ps);
    [LibraryImport("user32")] public static partial int EndPaint(nint hwnd, in PaintStruct ps);
    [LibraryImport("user32")] public static partial nint LoadCursorW(nint inst, nint id);
    [LibraryImport("user32")] public static partial nint LoadImageW(nint inst, nint id, uint type, int w, int h, uint flags);
    [LibraryImport("user32")] public static partial nint SetCursor(nint cursor);
    [LibraryImport("user32")] public static partial nint SetCapture(nint hwnd);
    [LibraryImport("user32")] public static partial int ReleaseCapture();
    [LibraryImport("user32")] public static partial short GetKeyState(int vk);
    [LibraryImport("user32")] public static partial short GetAsyncKeyState(int vk);
    [LibraryImport("user32", SetLastError = true)] public static partial int RegisterHotKey(nint hwnd, int id, uint mod, uint vk);
    [LibraryImport("user32")] public static partial int UnregisterHotKey(nint hwnd, int id);
    [LibraryImport("user32")] public static partial nuint SetTimer(nint hwnd, nuint id, uint ms, nint proc);
    [LibraryImport("user32")] public static partial int KillTimer(nint hwnd, nuint id);
    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)] public static partial nint FindWindowW(string cls, string? title);
    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)] public static partial uint RegisterWindowMessageW(string name);
    [LibraryImport("user32")] public static partial int AllowSetForegroundWindow(int pid);
    [LibraryImport("user32")] public static partial nint CreatePopupMenu();
    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)] public static partial int AppendMenuW(nint menu, uint flags, nint id, string? text);
    [LibraryImport("user32")] public static partial int SetMenuItemInfoW(nint menu, uint item, int byPos, in App.MenuItemInfo info);
    [LibraryImport("user32")] public static partial int SetMenuDefaultItem(nint menu, uint item, uint byPos);
    [LibraryImport("user32")] public static partial int TrackPopupMenuEx(nint menu, uint flags, int x, int y, nint hwnd, nint param);
    [LibraryImport("user32")] public static partial int DestroyMenu(nint menu);
    [LibraryImport("user32")] public static partial int GetCursorPos(out PointI pt);
    [LibraryImport("user32")] public static partial int GetCursorInfo(ref CursorInfo info);
    [LibraryImport("user32")] public static partial int GetIconInfo(nint icon, out IconInfo info);
    [LibraryImport("user32")] public static partial int DrawIconEx(nint dc, int x, int y, nint icon, int w, int h, uint step, nint brush, uint flags);
    [LibraryImport("user32")] public static partial nint MonitorFromRect(in RectI rect, uint flags);
    [LibraryImport("user32")] public static partial int EnumDisplayMonitors(nint dc, RectI* clip, delegate* unmanaged<nint, nint, RectI*, nint, int> visit, nint lp);
    [LibraryImport("user32")] public static partial int GetMonitorInfoW(nint monitor, ref MonitorInfo info);
    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)] public static partial int MessageBoxW(nint hwnd, string text, string caption, uint type);
    [LibraryImport("user32", SetLastError = true)] public static partial int OpenClipboard(nint hwnd);
    [LibraryImport("user32")] public static partial int CloseClipboard();
    [LibraryImport("user32")] public static partial int EmptyClipboard();
    [LibraryImport("user32", SetLastError = true)] public static partial nint SetClipboardData(uint format, nint mem);
    [LibraryImport("user32")] public static partial nint GetClipboardData(uint format);
    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)] public static partial int SetWindowTextW(nint hwnd, string text);
    [LibraryImport("user32")] public static partial int GetWindowTextW(nint hwnd, char* text, int max);
    [LibraryImport("user32")] public static partial int GetWindowTextLengthW(nint hwnd);
    [LibraryImport("user32")] public static partial nint SetFocus(nint hwnd);
    [LibraryImport("user32")] public static partial int EnableWindow(nint hwnd, int enable);
    [LibraryImport("user32")] public static partial int DestroyIcon(nint icon);
    [LibraryImport("user32")] public static partial nint GetFocus();
    [LibraryImport("user32")] public static partial int FillRect(nint dc, in RectI rect, nint brush);
    [LibraryImport("user32")] public static partial int GetClientRect(nint hwnd, out RectI rect);
    [LibraryImport("user32")] public static partial int GetWindowRect(nint hwnd, out RectI rect);
    [LibraryImport("user32")] public static partial nint WindowFromPoint(PointI p);
    [LibraryImport("user32")] public static partial int SetLayeredWindowAttributes(nint hwnd, uint key, byte alpha, uint flags);
    [LibraryImport("user32")] public static partial uint GetDpiForWindow(nint hwnd);
    [LibraryImport("user32")] public static partial uint GetDpiForSystem();
    [LibraryImport("user32")] public static partial int AdjustWindowRectExForDpi(ref RectI rect, uint style, int menu, uint exStyle, uint dpi);
    [LibraryImport("user32")] public static partial int GetDlgCtrlID(nint hwnd);
    [LibraryImport("user32")] public static partial int EnumWindows(delegate* unmanaged<nint, nint, int> visit, nint lp);
    [LibraryImport("user32")] public static partial int IsWindowVisible(nint hwnd);
    [LibraryImport("user32")] public static partial int IsIconic(nint hwnd);
    [LibraryImport("user32")] public static partial nint GetWindowLongPtrW(nint hwnd, int index);
    [LibraryImport("user32")] public static partial int GetClassNameW(nint hwnd, char* name, int max);
    [LibraryImport("dwmapi")] public static partial int DwmGetWindowAttribute(nint hwnd, uint attribute, void* value, int size);
    [LibraryImport("dwmapi")] public static partial int DwmSetWindowAttribute(nint hwnd, uint attribute, void* value, int size);
    [LibraryImport("user32")] public static partial uint SendInput(uint count, EmptyInput* inputs, int size);

    // ---- gdi32
    [LibraryImport("gdi32")] public static partial nint CreateCompatibleDC(nint dc);
    [LibraryImport("gdi32")] public static partial int DeleteDC(nint dc);
    [LibraryImport("gdi32")] public static partial int DeleteObject(nint obj);
    [LibraryImport("gdi32")] public static partial int GetObjectW(nint obj, int size, void* data);
    [LibraryImport("gdi32")] public static partial nint SelectObject(nint dc, nint obj);
    [LibraryImport("gdi32")] public static partial int GdiFlush();
    [LibraryImport("gdi32")] public static partial int BitBlt(nint dst, int x, int y, int w, int h, nint src, int sx, int sy, uint rop);
    [LibraryImport("gdi32")] public static partial int StretchBlt(nint dst, int x, int y, int w, int h, nint src, int sx, int sy, int sw, int sh, uint rop);
    [LibraryImport("gdi32")] public static partial int SetStretchBltMode(nint dc, int mode);
    [LibraryImport("gdi32")] public static partial nint CreateDIBSection(nint dc, BitmapInfoHeader* bi, uint usage, out nint bits, nint section, uint offset);
    [LibraryImport("gdi32")] public static partial nint CreateRectRgn(int l, int t, int r, int b);
    [LibraryImport("gdi32")] public static partial uint GetRegionData(nint rgn, uint size, byte* data);
    [LibraryImport("gdi32", StringMarshalling = StringMarshalling.Utf16)]
    public static partial nint CreateFontW(int h, int w, int esc, int orient, int weight, uint italic, uint underline, uint strike, uint charset, uint outPrec, uint clipPrec, uint quality, uint pitch, string face);
    [LibraryImport("gdi32")] public static partial nint CreateSolidBrush(uint color);
    [LibraryImport("gdi32")] public static partial int SetBkMode(nint dc, int mode);
    [LibraryImport("gdi32")] public static partial uint SetTextColor(nint dc, uint color);
    [LibraryImport("gdi32")] public static partial uint SetBkColor(nint dc, uint color);
    [LibraryImport("gdi32")] public static partial int TextOutW(nint dc, int x, int y, char* text, int len);
    [LibraryImport("gdi32")] public static partial int GetTextExtentPoint32W(nint dc, char* text, int len, out SizeI size);
    [LibraryImport("gdi32")] public static partial int GetTextMetricsW(nint dc, out TextMetric tm);
    [LibraryImport("gdi32")] public static partial int SaveDC(nint dc);
    [LibraryImport("gdi32")] public static partial int RestoreDC(nint dc, int saved);
    [LibraryImport("gdi32")] public static partial int IntersectClipRect(nint dc, int l, int t, int r, int b);

    // ---- others
    [LibraryImport("kernel32")] public static partial nint GetModuleHandleW(nint name);
    [LibraryImport("kernel32", StringMarshalling = StringMarshalling.Utf16)] public static partial nint GetModuleHandleW(string name);
    /// <param name="ordinal">The number of the function, for those without a name.</param>
    [LibraryImport("kernel32")] public static partial nint GetProcAddress(nint module, nint ordinal);
    [LibraryImport("kernel32")] public static partial nint GlobalAlloc(uint flags, nuint bytes);
    [LibraryImport("kernel32")] public static partial nint GlobalLock(nint mem);
    [LibraryImport("kernel32")] public static partial int GlobalUnlock(nint mem);
    [LibraryImport("kernel32")] public static partial nint GlobalFree(nint mem);
    [LibraryImport("kernel32")] public static partial int SetProcessWorkingSetSize(nint process, nint min, nint max);
    [LibraryImport("kernel32")] public static partial nint GetCurrentProcess();
    [LibraryImport("shcore")] public static partial int GetDpiForMonitor(nint monitor, int type, out uint dpiX, out uint dpiY);
    [LibraryImport("shell32")] public static partial int Shell_NotifyIconW(uint msg, NotifyIconData* data);
    [LibraryImport("shell32", StringMarshalling = StringMarshalling.Utf16)] public static partial nint ShellExecuteW(nint hwnd, string? verb, string file, string? args, string? dir, int show);
    [LibraryImport("shell32", StringMarshalling = StringMarshalling.Utf16)] public static partial nint ILCreateFromPathW(string path);
    [LibraryImport("shell32")] public static partial void ILFree(nint list);
    [LibraryImport("shell32")] public static partial int SHOpenFolderAndSelectItems(nint folder, uint count, nint items, uint flags);
    /// <param name="name">Nothing stops the sound that is playing.</param>
    [LibraryImport("winmm", StringMarshalling = StringMarshalling.Utf16)] public static partial int PlaySoundW(string? name, nint module, uint flags);
    [LibraryImport("comdlg32")] public static partial int GetSaveFileNameW(OpenFileName* ofn);
    [LibraryImport("ole32")] public static partial int OleInitialize(nint reserved);
    [LibraryImport("ole32")] public static partial int CoInitializeEx(nint reserved, uint model);
    [LibraryImport("ole32")] public static partial void CoUninitialize();
    [LibraryImport("ole32")] public static partial int CoCreateInstance(in Guid clsid, nint outer, uint context, in Guid iid, out nint obj);
    [LibraryImport("ole32")] public static partial void CoTaskMemFree(nint mem);
    [LibraryImport("comctl32")] public static partial int InitCommonControlsEx(in long sizeAndClasses);
    [LibraryImport("imm32")] public static partial nint ImmGetContext(nint hwnd);
    [LibraryImport("imm32")] public static partial int ImmReleaseContext(nint hwnd, nint imc);
    [LibraryImport("imm32")] public static partial int ImmSetCompositionWindow(nint imc, in CompositionForm form);
    [LibraryImport("imm32")] public static partial nint ImmAssociateContext(nint hwnd, nint imc);
    [LibraryImport("imm32")] public static partial int ImmAssociateContextEx(nint hwnd, nint imc, uint flags);
    [LibraryImport("advapi32", StringMarshalling = StringMarshalling.Utf16)] public static partial int RegGetValueW(nint key, string sub, string value, uint flags, nint type, char* data, ref int size);
    [LibraryImport("advapi32", StringMarshalling = StringMarshalling.Utf16)] public static partial int RegSetKeyValueW(nint key, string sub, string value, uint type, string data, int size);
    [LibraryImport("advapi32", StringMarshalling = StringMarshalling.Utf16)] public static partial int RegDeleteKeyValueW(nint key, string sub, string value);

    // ---- processes, events and timers, for recording
    [LibraryImport("kernel32")] public static partial nint CreateEventW(nint security, int manualReset, int initialState, nint name);
    [LibraryImport("kernel32")] public static partial int SetEvent(nint handle);
    [LibraryImport("kernel32")] public static partial int CloseHandle(nint handle);
    [LibraryImport("kernel32")] public static partial uint WaitForSingleObject(nint handle, uint ms);
    [LibraryImport("kernel32")] public static partial uint WaitForMultipleObjects(uint count, nint* handles, int all, uint ms);
    [LibraryImport("kernel32")] public static partial nint CreateWaitableTimerExW(nint security, nint name, uint flags, uint access);
    [LibraryImport("kernel32")] public static partial int SetWaitableTimer(nint timer, in long due, int period, nint routine, nint arg, int resume);
    [LibraryImport("kernel32")] public static partial nint OpenProcess(uint access, int inherit, uint pid);
    [LibraryImport("kernel32", SetLastError = true, StringMarshalling = StringMarshalling.Utf16)]
    public static partial int CreateProcessW(string? app, char* commandLine, nint processAttributes, nint threadAttributes, int inherit, uint flags, nint environment, string? folder, StartupInfo* startup, ProcessInformation* info);
    [LibraryImport("kernel32", StringMarshalling = StringMarshalling.Utf16)] public static partial int GetDiskFreeSpaceExW(string folder, out ulong available, nint total, nint free);
    [LibraryImport("user32")] public static partial uint GetWindowThreadProcessId(nint hwnd, out uint pid);
    [LibraryImport("user32")] public static partial int SetWindowDisplayAffinity(nint hwnd, uint affinity);
    [LibraryImport("kernel32")] public static partial uint SetThreadExecutionState(uint flags);
    [LibraryImport("kernel32")] public static partial int GetExitCodeProcess(nint process, out uint code);
    [LibraryImport("user32", StringMarshalling = StringMarshalling.Utf16)] public static partial int ShutdownBlockReasonCreate(nint hwnd, string reason);
    [LibraryImport("user32")] public static partial nint CreateIconIndirect(in IconInfo info);
    [LibraryImport("gdi32")] public static partial nint CreateBitmap(int width, int height, uint planes, uint bitCount, void* bits);

    public static bool IsDown(int vk) => GetKeyState(vk) < 0;
    public static int LoWord(nint v) => (short)(v & 0xFFFF);
    public static int HiWord(nint v) => (short)((v >> 16) & 0xFFFF);
    public static PointI PointFrom(nint lp) => new(LoWord(lp), HiWord(lp));
    /// <summary>A colour as GDI wants it, from 0xAARRGGBB.</summary>
    public static uint ColorRef(uint argb) => (argb & 0xFF) << 16 | argb & 0xFF00 | argb >> 16 & 0xFF;

    public static void RegisterClass(string name, delegate* unmanaged<nint, uint, nint, nint, nint> proc, nint icon = 0, uint style = 0)
    {
        fixed (char* n = name)
        {
            var wc = new WndClassEx
            {
                Size = sizeof(WndClassEx), WndProc = proc, Instance = GetModuleHandleW(0), ClassName = n,
                Style = style, Icon = icon, IconSm = icon, Cursor = LoadCursorW(0, 32512),
            };
            RegisterClassExW(&wc);
        }
    }

    public static string GetText(nint hwnd)
    {
        int len = GetWindowTextLengthW(hwnd);
        if (len <= 0) return "";
        var buffer = new char[len + 1];
        fixed (char* p = buffer) len = GetWindowTextW(hwnd, p, buffer.Length);
        return new string(buffer, 0, len);
    }

    /// <summary>
    /// Shows the window in front with the keyboard focus. Windows allows that only to the process behind the
    /// latest input, and a press caught by the PrtSc hook does not count. An empty mouse event does.
    /// </summary>
    public static void BringToFront(nint hwnd)
    {
        SendNothing();
        SetForegroundWindow(hwnd);
    }

    /// <summary>
    /// Closes a menu that is open in the app in front: while it is, Windows lets no other window come to the front, and
    /// keys go to the menu.
    /// </summary>
    public static void CloseOpenMenu()
    {
        const uint inMenu = 4 | 8 | 16, cancelMode = 0x1F, abortIfHung = 2;
        var info = new GuiThreadInfo { Size = sizeof(GuiThreadInfo) };
        if (GetGUIThreadInfo(0, ref info) != 0 && (info.Flags & inMenu) != 0 && info.MenuOwner != 0)
            SendMessageTimeoutW(info.MenuOwner, cancelMode, 0, 0, abortIfHung, 100, out _);
    }

    /// <summary>Turns the input method (IME) of a window on, or off where letters are shortcuts, not text.</summary>
    public static void EnableIme(nint hwnd, bool on)
    {
        const uint byDefault = 0x10;
        if (on) ImmAssociateContextEx(hwnd, 0, byDefault);
        else ImmAssociateContext(hwnd, 0);
    }

    /// <summary>Lets a window of another process, such as Explorer, come to the front on behalf of this one.</summary>
    public static void LetOthersComeToFront()
    {
        SendNothing();
        AllowSetForegroundWindow(-1);
    }

    private static void SendNothing()
    {
        var nothing = new EmptyInput();
        SendInput(1, &nothing, sizeof(EmptyInput));
    }

    /// <summary>Hands back memory that is not in use, before the app sits idle, possibly for hours.</summary>
    public static void TrimMemory() => SetProcessWorkingSetSize(GetCurrentProcess(), -1, -1);

    /// <summary>A timer exact to less than a millisecond; Windows before 10 1803 only has the 15.6 ms one.</summary>
    public static nint CreatePreciseTimer()
    {
        const uint highResolution = 2, allAccess = 0x1F0003;
        nint timer = CreateWaitableTimerExW(0, 0, highResolution, allAccess);
        return timer != 0 ? timer : CreateWaitableTimerExW(0, 0, 0, allAccess);
    }

    public static nint LoadAppIcon(int size) => LoadImageW(GetModuleHandleW(0), 32512, 1, size, size, 0);
}
