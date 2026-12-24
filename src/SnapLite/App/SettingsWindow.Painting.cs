using System.Runtime.InteropServices;
using SnapLite.Imaging;
using SnapLite.Interop;

namespace SnapLite.App;

// How the window and its controls look.
internal static unsafe partial class SettingsWindow
{
    private static nint s_pageBrush, s_cardBrush, s_fieldBrush;

    /// <summary>Takes over the colours: when the window opens, when another appearance is chosen, and when Windows changes between light and dark.</summary>
    private static void ApplyTheme()
    {
        var p = Appearance.Colors;
        foreach (nint brush in (ReadOnlySpan<nint>)[s_pageBrush, s_cardBrush, s_fieldBrush]) if (brush != 0) Win32.DeleteObject(brush);
        (s_pageBrush, s_cardBrush, s_fieldBrush) = (Win32.CreateSolidBrush(Win32.ColorRef(p.Page)), Win32.CreateSolidBrush(Win32.ColorRef(p.Card)), Win32.CreateSolidBrush(Win32.ColorRef(p.Field)));
        Appearance.ApplyToTitleBar(s_hwnd, Win32.ColorRef(IsStart ? p.Page : p.Side));
        Appearance.ApplyToMenus();
        foreach (var c in s_controls) Win32.InvalidateRect(c.Hwnd, new RectI(0, 0, 1 << 14, 1 << 14), 1);
        Repaint(new RectI(0, 0, Width, Height));
    }

    /// <param name="r">In 96-dpi pixels.</param>
    private static void Repaint(RectI r) => Win32.InvalidateRect(s_hwnd, Scale(r, s_dpi), 0);

    private static void Paint(nint hwnd)
    {
        nint dc = Win32.BeginPaint(hwnd, out var ps);
        Win32.GetClientRect(hwnd, out var client);
        var p = Appearance.Colors;
        using (var buffer = new Bitmap32(Math.Max(1, client.Width), Math.Max(1, client.Height)))
        {
            var s = buffer.AsSurface();
            s.Fill(client, p.Page);
            if (!IsStart) s.Fill(client with { R = Scale(NavWidth, s_dpi) }, p.Side);
            int thin = Math.Max(1, Scale(1, s_dpi));
            using (var g = new Graphics2D(s, edgeAligned: true))
            {
                foreach (var card in s_cards) if (card.Page == s_page) g.RoundRect(Scale(card.Rect, s_dpi), Scale(8, s_dpi), p.Card, p.Border);
                nint focus = Win32.GetFocus();
                foreach (var c in s_controls)
                {
                    if (c.Kind is not (Kind.Field or Kind.Key) || c.Page != s_page) continue;
                    var r = Scale(c.Rect, s_dpi);
                    int border = c.Hwnd == focus ? 2 * thin : thin, radius = Scale(6, s_dpi);
                    g.RoundRect(r, radius, c.Hwnd == focus ? p.Accent : p.FieldBorder);
                    g.RoundRect(r.Inflate(-border), Math.Max(1, radius - border), p.Field);
                }
                foreach (var (glyph, rect) in s_icons) Icons.Draw(g, glyph, Scale(rect, s_dpi), p.TextDim, Scale(18, s_dpi) / 20f);
            }
            foreach (var card in s_cards)
                for (int y = card.Rect.T + card.Row; card.Page == s_page && y < card.Rect.B; y += card.Row)
                    s.Fill(RectI.FromSize(Scale(Inner, s_dpi), Scale(y, s_dpi), Scale(InnerRight, s_dpi) - Scale(Inner, s_dpi), thin), p.Border);
            if (IsStart || s_page == (int)SettingsPage.About)
            {
                int size = Scale(IsStart ? StartIconSize : IconSize, s_dpi);
                nint icon = Win32.LoadAppIcon(size);
                Win32.DrawIconEx(buffer.Hdc, Scale(Left, s_dpi), Scale(IsStart ? StartIconTop : IconTop, s_dpi), icon, size, size, 0, 0, 3);
                Win32.DestroyIcon(icon);
            }
            buffer.CopyTo(dc, client);
        }
        Win32.EndPaint(hwnd, ps);
    }

    private static bool IsOnCard(Control c)
    {
        foreach (var card in s_cards) if (card.Page == c.Page && card.Rect.Contains(c.Rect)) return true;
        return false;
    }

    /// <summary>Colours for the texts and boxes, which Windows draws.</summary>
    private static nint Background(nint dc, nint control)
    {
        var p = Appearance.Colors;
        var c = s_controls.Find(c => c.Hwnd == control);
        Win32.SetTextColor(dc, Win32.ColorRef(c?.Kind is Kind.Hint or Kind.Header ? p.TextDim : p.Text));
        var (color, brush) = c?.Kind switch
        {
            Kind.Field or Kind.Key => (p.Field, s_fieldBrush),
            _ => c != null && IsOnCard(c) ? (p.Card, s_cardBrush) : (p.Page, s_pageBrush),
        };
        Win32.SetBkColor(dc, Win32.ColorRef(color));
        return brush;
    }

    /// <summary>Draws a button, switch or choice instead of Windows. Returns whether it did.</summary>
    private static bool DrawControl(in CustomDraw info)
    {
        nint hwnd = info.Header.Hwnd;
        if (s_controls.Find(c => c.Hwnd == hwnd) is not { } c) return false;
        const int isChecked = 1, pressed = 4, focused = 8, hot = 0x200, styleIndex = -16, disabled = 0x08000000;
        int state = (int)Win32.SendMessageW(hwnd, 0xF2, 0, 0);
        bool on = (state & isChecked) != 0, hover = (state & (hot | pressed)) != 0, enabled = (Win32.GetWindowLongPtrW(hwnd, styleIndex) & disabled) == 0;
        var p = Appearance.Colors;
        Win32.GetClientRect(hwnd, out var r);
        if (r.IsEmpty) return true;
        int D(int v) => Scale(v, s_dpi);

        using var buffer = new Bitmap32(r.Width, r.Height);
        var s = buffer.AsSurface();
        s.Fill(r, c.Kind == Kind.Nav ? p.Side : IsOnCard(c) ? p.Card : p.Page);
        uint ink = enabled ? p.Text : p.SwitchOff;
        var text = r;
        bool centred = true;
        using (var g = new Graphics2D(s, edgeAligned: true))
        {
            switch (c.Kind)
            {
                case Kind.Button:
                    g.RoundRect(r, D(6), hover ? p.Hover : p.Card, p.FieldBorder);
                    break;
                case Kind.Primary:
                    g.RoundRect(r, D(6), hover ? p.AccentHover : p.Accent);
                    ink = p.OnAccent;
                    break;
                case Kind.Segment:
                    // One long track behind all choices: rounded only at its ends.
                    var track = new RectI(c.First ? 0 : -D(20), 0, c.Last ? r.R : r.R + D(20), r.B);
                    g.RoundRect(track, D(7), p.Track, p.Border);
                    if (on) g.RoundRect(r.Inflate(-D(2)), D(5), enabled ? p.Accent : p.Hover);
                    else if (hover && enabled) g.RoundRect(r.Inflate(-D(2)), D(5), p.Hover);
                    if (on && enabled) ink = p.OnAccent;
                    if (c.Place != StampPlace.None) DrawPlace(g, r, c.Place, ink);
                    break;
                case Kind.Switch:
                    var pill = RectI.FromSize(r.R - D(40), (r.Height - D(22)) / 2, D(40), D(22));
                    int knob = D(14);
                    if (on) g.RoundRect(pill, pill.Height / 2f, !enabled ? p.FieldBorder : hover ? p.AccentHover : p.Accent);
                    else
                    {
                        g.RoundRect(pill, pill.Height / 2f, enabled ? p.SwitchOff : p.FieldBorder);
                        g.RoundRect(pill.Inflate(-Math.Max(1, D(1))), pill.Height / 2f, hover && enabled ? p.Hover : p.Card);
                    }
                    g.FillEllipse(on ? p.OnAccent : enabled ? p.SwitchOff : p.FieldBorder, on ? pill.R - knob - D(4) : pill.L + D(4), pill.T + (pill.Height - knob) / 2f, knob, knob);
                    centred = false;
                    break;
                case Kind.Nav:
                    if (on || hover) g.RoundRect(r, D(6), on ? p.Card : p.Hover);
                    if (on) g.RoundRect(RectI.FromSize(0, r.Height / 4, D(3), r.Height / 2), D(1), p.Accent);
                    Icons.Draw(g, c.Icon, RectI.FromSize(D(10), 0, D(24), r.Height), on ? p.Accent : p.TextDim, D(18) / 20f);
                    text = r with { L = D(42) };
                    centred = false;
                    break;
            }
            // Only once the keyboard is used, as everywhere in Windows.
            if ((state & focused) != 0 && (Win32.SendMessageW(hwnd, QueryUiState, 0, 0) & 1) == 0)
                g.RoundFrame(c.Kind == Kind.Primary || (c.Kind == Kind.Segment && on) ? p.Text : p.Accent, D(2), D(1), D(1), r.Width - D(2), r.Height - D(2), D(5));
        }
        if (c.Place == StampPlace.None) DrawText(buffer.Hdc, Win32.GetText(hwnd), text, FontOf(c), ink, centred);
        buffer.CopyTo(info.Dc, r.Offset(info.Rect.L, info.Rect.T));
        return true;
    }

    /// <summary>A small picture with a mark where the date and time go.</summary>
    private static void DrawPlace(in Graphics2D g, RectI button, StampPlace place, uint ink)
    {
        float k = s_dpi / 96f, w = 20 * k, h = 14 * k, x = (button.Width - w) / 2, y = (button.Height - h) / 2;
        g.RoundFrame(ink, 1.25f * k, x, y, w, h, 2.5f * k);
        int markW = Scale(6, s_dpi), markH = Scale(3, s_dpi);
        float inset = 2.5f * k, room = w - 2 * inset - markW;
        float left = x + inset + ((int)place - 1) % 3 * room / 2, top = place <= StampPlace.TopRight ? y + inset : y + h - inset - markH;
        g.RoundRect(RectI.FromSize((int)MathF.Round(left), (int)MathF.Round(top), markW, markH), Math.Max(1, k), ink);
    }

    /// <summary>One line in the middle of the height; at the left, or in the middle of the width too.</summary>
    private static void DrawText(nint dc, string text, RectI r, nint font, uint color, bool centred)
    {
        nint old = Win32.SelectObject(dc, font);
        Win32.SetBkMode(dc, 1);
        Win32.SetTextColor(dc, Win32.ColorRef(color));
        fixed (char* c = text)
        {
            Win32.GetTextExtentPoint32W(dc, c, text.Length, out var size);
            Win32.TextOutW(dc, centred ? r.L + (r.Width - size.W) / 2 : r.L, TextPainter.Centre(dc, r.T, r.Height), c, text.Length);
        }
        Win32.SelectObject(dc, old);
    }

    private static Control? FieldAt(PointI p) => s_controls.Find(c => c.Kind == Kind.Field && c.Page == s_page && Scale(c.Rect, s_dpi).Contains(p));

    private static void RepaintField(nint box)
    {
        if (s_controls.Find(c => c.Hwnd == box) is { Kind: Kind.Field } field) Repaint(field.Rect);
    }
}

/// <summary>NMHDR.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct NotifyHeader { public nint Hwnd; public nuint Id; public int Code; }

/// <summary>NMCUSTOMDRAW.</summary>
[StructLayout(LayoutKind.Sequential)]
internal struct CustomDraw { public NotifyHeader Header; public uint Stage; public nint Dc; public RectI Rect; public nuint Item; public uint State; public nint Data; }
