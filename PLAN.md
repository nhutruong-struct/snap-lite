# SnapLite: design notes

A lightweight screenshot tool for Windows 10/11, with features similar to Lightshot but without sending anything over the network.

## Technical decisions

| Decision | Reason |
|---|---|
| C# .NET 10 Native AOT, calling Win32 directly | A single exe with no .NET installation. The first prototype was 1.5 MB and used 4 MB of private memory when idle. |
| Capture with GDI `BitBlt` instead of DXGI | Measured at 5120×2626 over Remote Desktop: DXGI 79–121 ms, GDI 101–149 ms. DXGI kept 127 MB of memory after being released, GDI kept 4 MB. |
| Dim the background while painting, band by band | Avoids keeping a second, darkened copy of the screen (54 MB at 5120×2626). |
| Draw shapes straight into the image and undo from saved pixels | Repainting does not slow down as shapes are added. |
| Catch plain `PrtSc` with a keyboard hook, use `RegisterHotKey` for everything else | Windows 11 opens Snipping Tool even when an app has registered `PrtSc` successfully (tested on build 26300). The hook runs only while the shortcut is plain `PrtSc`. |
| No parallel capture in strips | Only about 14% faster (154 → 132 ms), and the strips can be out of step when the screen is moving. |
| Pick windows by their position and crop the captured screen | What lights up is exactly what is saved, and it adds about 1 ms to a capture. Asking each window to draw itself would leave out what covers it, but some apps then come out black. |
| Find the parts of an app with UI Automation, on a background thread | Child windows alone are not enough: browsers and Electron apps draw everything in one window. The first answer takes 10–60 ms, later ones under 1 ms because the elements are kept. A hanging app cannot block the overlay. |
| Follow every layer under the mouse, and ask again during the first 2.5 seconds | Chromium windows have an empty layer on top of the real content, and build their element list only after the first question. |
| Suggest the smallest part of at least 160×100 | Suggesting the very smallest would pick single buttons and words. The wheel reaches those. |
| Without the taskbar means the monitor's work area | Windows reports it exactly for every taskbar size and position. With several monitors, a taskbar that ends up inside the picture is blanked. |
| Settings in `settings.ini` | No JSON library, so the exe is smaller. |
| All languages side by side in one source file | A missing translation is a compile error, and there are no resource files to ship. |

## Scope

- **Included:** region, window and full-screen capture (with or without the taskbar), adjustable selection, pen, line, arrow, rectangle, highlighter, text, pixelate, colors, undo/redo, copy, save as PNG/JPG, quick full-screen save, tray icon, configurable shortcuts, start with Windows, Vietnamese/English/Japanese interface.
- **Not included:** upload, social sharing, similar image search, printing.

## Performance

Measured with version 1.0.0 at 5120×2626 over Remote Desktop.

| Item | Target | Measured |
|---|---|---|
| Key press to visible overlay | under 150 ms | 143–196 ms, of which the Windows capture call takes 126–167 ms |
| Repaint while dragging a selection of about 4800×2400 | under 16 ms | 1.1–1.2 ms on average, 2.7 ms at most |
| Private memory when idle | under 10 MB | 3.5–4.8 MB |
| CPU when idle | 0% | 0 ms over 3 seconds |
| Exe size | under 5 MB | 1.7 MB |

## Known limitations

- DRM-protected content and some full-screen games are captured as black.
- Colors can be off on HDR displays.
- Apps that do not support UI Automation, or that run as administrator, can only be captured as a whole window.
- Asking a Chromium app for its parts switches on its accessibility support, which costs that app some extra work.
- A window that is partly covered is captured together with what covers it.
- An automatically hidden taskbar does not reduce the work area, so it stays in the picture if it is showing at that moment.
- While a window running as administrator is in front, Windows does not pass keys to the hook, so plain `PrtSc` may still open Snipping Tool.
- Not tested yet: several monitors with different scaling, and Windows 10.
