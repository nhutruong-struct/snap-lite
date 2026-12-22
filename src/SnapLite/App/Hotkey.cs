using SnapLite.Interop;

namespace SnapLite.App;

[Flags]
internal enum Modifiers : uint { None = 0, Alt = 1, Ctrl = 2, Shift = 4, Win = 8 }

/// <summary>A global shortcut. <c>Key == 0</c> means "not set".</summary>
internal readonly record struct Hotkey(Modifiers Modifiers, int Key)
{
    private static readonly (int Key, string Name)[] s_named =
    [
        (Win32.VK_SNAPSHOT, "PrtSc"), (45, "Insert"), (Win32.VK_DELETE, "Delete"), (Win32.VK_HOME, "Home"), (Win32.VK_END, "End"),
        (33, "PageUp"), (34, "PageDown"), (19, "Pause"), (145, "ScrollLock"), (32, "Space"),
    ];

    public bool IsSet => Key != 0;

    /// <summary>PrtSc on its own, which needs <see cref="PrintScreenHook"/> instead of a normal registration.</summary>
    public bool IsPlainPrintScreen => Key == Win32.VK_SNAPSHOT && Modifiers == Modifiers.None;

    private static string? KeyName(int key)
    {
        if (key is >= 'A' and <= 'Z' or >= '0' and <= '9') return ((char)key).ToString();
        if (key is >= 112 and <= 135) return $"F{key - 111}";
        foreach (var (k, name) in s_named) if (k == key) return name;
        return null;
    }

    /// <summary>Whether the combination is safe to take over globally: plain letters would make typing impossible.</summary>
    public bool IsUsable => KeyName(Key) != null
        && (Key is Win32.VK_SNAPSHOT or 19 or 145 or (>= 112 and <= 135) || (Modifiers & (Modifiers.Ctrl | Modifiers.Alt | Modifiers.Win)) != 0);

    public override string ToString()
    {
        if (!IsSet) return "";
        string text = "";
        if (Modifiers.HasFlag(Modifiers.Ctrl)) text += "Ctrl+";
        if (Modifiers.HasFlag(Modifiers.Shift)) text += "Shift+";
        if (Modifiers.HasFlag(Modifiers.Alt)) text += "Alt+";
        if (Modifiers.HasFlag(Modifiers.Win)) text += "Win+";
        return text + (KeyName(Key) ?? $"#{Key}");
    }

    /// <summary>Reads what <see cref="ToString"/> writes. An empty string is a valid "not set".</summary>
    public static bool TryParse(string text, out Hotkey hotkey)
    {
        hotkey = default;
        if (text.Length == 0) return true;
        var parts = text.Split('+');
        var modifiers = Modifiers.None;
        foreach (string part in parts[..^1])
        {
            if (!Enum.TryParse(part, ignoreCase: true, out Modifiers m) || m == Modifiers.None) return false;
            modifiers |= m;
        }
        for (int key = 1; key < 255; key++)
        {
            if (!string.Equals(KeyName(key), parts[^1], StringComparison.OrdinalIgnoreCase)) continue;
            hotkey = new Hotkey(modifiers, key);
            return hotkey.IsUsable;
        }
        return false;
    }
}
