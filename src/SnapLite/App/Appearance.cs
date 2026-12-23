using SnapLite.Interop;

namespace SnapLite.App;

internal enum ThemeChoice { System, Light, Dark }

/// <summary>Colours of the settings window, as 0xAARRGGBB.</summary>
internal sealed record Palette(uint Page, uint Side, uint Card, uint Border, uint Field, uint FieldBorder, uint Text, uint TextDim, uint Accent, uint AccentHover, uint OnAccent,
    uint Hover, uint Track, uint SwitchOff)
{
    public static readonly Palette Light = new(Page: 0xFFF6F7F9, Side: 0xFFECEEF2, Card: 0xFFFFFFFF, Border: 0xFFE2E5EA, Field: 0xFFFFFFFF, FieldBorder: 0xFFCDD2DA,
        Text: 0xFF1B1E24, TextDim: 0xFF606A78, Accent: 0xFF0B857A, AccentHover: 0xFF0A766C, OnAccent: 0xFFFFFFFF, Hover: 0xFFE0E3E9, Track: 0xFFECEEF2, SwitchOff: 0xFF8A93A0);
    public static readonly Palette Dark = new(Page: 0xFF1E2128, Side: 0xFF181A20, Card: 0xFF282C35, Border: 0xFF363B46, Field: 0xFF1E2128, FieldBorder: 0xFF4A515E,
        Text: 0xFFF1F4F8, TextDim: 0xFFA3ACB9, Accent: 0xFF14B8A6, AccentHover: 0xFF22CDBA, OnAccent: 0xFF07211E, Hover: 0xFF2E333D, Track: 0xFF1E2128, SwitchOff: 0xFF7A8492);
}

/// <summary>Light or dark: as Windows is, or as the user prefers. What floats over the screen is always dark, see <see cref="Imaging.Bar"/>.</summary>
internal static unsafe class Appearance
{
    private const nint CurrentUser = unchecked((int)0x80000001);
    private const uint DarkTitleBar = 20, TitleBarColor = 35; // DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_CAPTION_COLOR

    public static ThemeChoice Choice { get; set; } = ThemeChoice.System;

    public static bool IsDark => Choice == ThemeChoice.Dark || (Choice == ThemeChoice.System && WindowsIsDark());

    public static Palette Colors => IsDark ? Palette.Dark : Palette.Light;

    /// <summary>Older versions of Windows have no dark menus.</summary>
    private static bool HasDarkMenus => OperatingSystem.IsWindowsVersionAtLeast(10, 0, 18362);
    public static uint MenuText => (IsDark && HasDarkMenus ? Palette.Dark : Palette.Light).Text;

    private static bool WindowsIsDark()
    {
        const uint dword = 0x10;
        int light = 1, bytes = 4;
        return Win32.RegGetValueW(CurrentUser, @"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme", dword, 0, (char*)&light, ref bytes) == 0 && light == 0;
    }

    /// <param name="colorRef">The colour of the title bar on Windows 11; older versions keep their own.</param>
    public static void ApplyToTitleBar(nint hwnd, uint colorRef)
    {
        int dark = IsDark ? 1 : 0;
        Win32.DwmSetWindowAttribute(hwnd, DarkTitleBar, &dark, sizeof(int));
        Win32.DwmSetWindowAttribute(hwnd, TitleBarColor, &colorRef, sizeof(uint));
    }

    /// <summary>
    /// Menus and file dialogs. Windows has no documented way to ask for dark menus; these two functions, which it
    /// exports by number only, are what its own programs use. Where they are missing, menus stay light.
    /// </summary>
    public static void ApplyToMenus()
    {
        const int setPreferredAppMode = 135, flushMenuThemes = 136, forceDark = 2, forceLight = 3;
        if (!HasDarkMenus) return; // the number meant something else before
        nint uxtheme = Win32.GetModuleHandleW("uxtheme.dll");
        var set = (delegate* unmanaged<int, int>)Win32.GetProcAddress(uxtheme, setPreferredAppMode);
        var flush = (delegate* unmanaged<void>)Win32.GetProcAddress(uxtheme, flushMenuThemes);
        if (set == null || flush == null) return;
        set(IsDark ? forceDark : forceLight);
        flush();
    }
}
