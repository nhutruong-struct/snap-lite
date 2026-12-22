using System.Runtime.InteropServices;
using SnapLite.Interop;

namespace SnapLite.App;

/// <summary>
/// Catches the PrtSc key pressed without modifiers. Windows 11 gives that key to Snipping Tool even when an
/// app has registered it as a hotkey, so it has to be taken earlier, with a low-level keyboard hook.
/// Every other key is passed on untouched, and the hook exists only while plain PrtSc is wanted.
/// </summary>
/// <remarks>Runs on its own thread: a hook delays all typing while its thread is busy, and the main thread is busy when capturing.</remarks>
internal static unsafe partial class PrintScreenHook
{
    private const uint Quit = 0x12, AltDown = 0x20;

    [StructLayout(LayoutKind.Sequential)]
    private struct KeyInfo { public uint Key, ScanCode, Flags, Time; public nuint Extra; }

    [LibraryImport("user32", SetLastError = true)] private static partial nint SetWindowsHookExW(int type, delegate* unmanaged<int, nint, KeyInfo*, nint> proc, nint module, uint thread);
    [LibraryImport("user32")] private static partial int UnhookWindowsHookEx(nint hook);
    [LibraryImport("user32")] private static partial nint CallNextHookEx(nint hook, int code, nint wp, KeyInfo* info);
    [LibraryImport("user32")] private static partial short GetAsyncKeyState(int key);
    [LibraryImport("user32")] private static partial int PostThreadMessageW(uint thread, uint msg, nint wp, nint lp);
    [LibraryImport("kernel32")] private static partial uint GetCurrentThreadId();

    private sealed record Target(nint Hwnd, uint Message, nint WParam);

    private static volatile Target? s_target;
    private static Thread? s_thread;
    private static uint s_threadId;
    private static bool s_down;

    /// <summary>Posts the message to the window on every press of plain PrtSc. Returns false if Windows refuses the hook.</summary>
    public static bool Start(nint hwnd, uint message, nint wParam)
    {
        s_target = new Target(hwnd, message, wParam);
        if (s_thread != null) return true;

        nint hook = 0;
        using var ready = new ManualResetEventSlim();
        var thread = new Thread(() =>
        {
            s_threadId = GetCurrentThreadId();
            nint h = hook = SetWindowsHookExW(13, &OnKey, Win32.GetModuleHandleW(0), 0);
            ready.Set();
            if (h == 0) return;
            while (Win32.GetMessageW(out _, 0, 0, 0) > 0) { }
            UnhookWindowsHookEx(h);
        }, 64 * 1024) { IsBackground = true, Priority = ThreadPriority.AboveNormal };
        thread.Start();
        ready.Wait();
        if (hook == 0) return false;
        s_thread = thread;
        return true;
    }

    public static void Stop()
    {
        if (s_thread == null) return;
        PostThreadMessageW(s_threadId, Quit, 0, 0);
        s_thread.Join(1000);
        s_thread = null;
        s_target = null;
        s_down = false;
    }

    [UnmanagedCallersOnly]
    private static nint OnKey(int code, nint wp, KeyInfo* info)
    {
        if (code == 0 && info->Key == Win32.VK_SNAPSHOT)
        {
            bool press = (uint)wp is Win32.WM_KEYDOWN or Win32.WM_SYSKEYDOWN;
            if (press && !s_down && !HasModifier(info->Flags) && s_target is { } t)
            {
                s_down = true;
                Win32.PostMessageW(t.Hwnd, t.Message, t.WParam, 0);
                return 1;
            }
            // Swallow the repeats and the release that belong to a press we took.
            if (s_down)
            {
                if (!press) s_down = false;
                return 1;
            }
        }
        return CallNextHookEx(0, code, wp, info);
    }

    private static bool HasModifier(uint flags) =>
        (flags & AltDown) != 0
        || GetAsyncKeyState(Win32.VK_SHIFT) < 0 || GetAsyncKeyState(Win32.VK_CONTROL) < 0
        || GetAsyncKeyState(Win32.VK_LWIN) < 0 || GetAsyncKeyState(Win32.VK_RWIN) < 0;
}
