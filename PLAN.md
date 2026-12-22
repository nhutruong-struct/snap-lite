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

## Screen recording

Goal: record a region, a window's area or a monitor to MP4 (H.264, AAC) while staying as light as the screenshot part: no extra CPU or memory while idle, low CPU while recording, and a file that opens even if the recording ends badly.

### Design

- **A separate recorder process.** Choosing *record* opens the usual overlay and, once it is on screen, starts `SnapLite.exe --record`. That process prepares the GPU, the encoder and the audio devices while the user is still choosing, then records what was chosen. When it exits, all of its memory goes back to Windows, so the tray app stays at its idle size, and a crash while recording cannot take the tray app down. The two processes talk with window messages; the recorder also watches the tray app and stops properly if it disappears.
- **Frames stay on the GPU.** Windows.Graphics.Capture delivers the monitor as a Direct3D texture. The chosen area is copied (and halved when it is too large for H.264) into a texture from a fixed pool, which goes straight to Media Foundation's sink writer. The sink writer converts it to NV12 on the GPU and feeds the hardware encoder (Intel Quick Sync, NVIDIA NVENC, AMD VCE). Without a hardware encoder the frames are read back and the Microsoft software encoder is used.
- **Constant frame rate on one clock.** Frames are taken on a high-resolution timer at 30 or 60 per second and stamped with their slot on the QueryPerformanceCounter clock. A screen that did not change is sent again as a GPU copy of the last frame. A slot that cannot be filled in time (the pool is full because the encoder is behind) is skipped and counted.
- **Audio on the same clock.** WASAPI loopback (system sound) and the microphone are captured as 48 kHz stereo. Every packet carries its QueryPerformanceCounter time; a mixer places it on a timeline at that time, so silence (loopback sends nothing while nothing plays), gaps and clock drift never move sound away from the picture. The mix is encoded as AAC.
- **Fragmented MP4.** The file is written as a moov header followed by fragments, so everything up to the last complete fragment stays playable if the recorder is killed, the disk fills up or the computer loses power.
- **Bounded memory.** Pools have a fixed size (frames, audio timeline), and the sink writer does not queue: a full pool means a skipped frame, never more memory.
- **What ends a recording properly:** the stop button, the shortcut, the tray menu, exiting SnapLite, signing out or shutting down (`WM_ENDSESSION`), a display change or an unplugged monitor, a full disk, or the tray app being killed. In each case the writer is finalized and the user is told why it stopped.

### Capture API, measured

1920×1080 area of a test window on a 5120×2626 Remote Desktop session (Windows 11 build 26300, i7-9850H, Intel UHD 630 + Quadro T2000), 90 frames, time until the pixels are in CPU memory:

| API | Per frame | CPU at 30 fps | Notes |
|---|---|---|---|
| GDI `BitBlt` | 64 ms average, 80 ms p95 | 24% of a core | Too slow for 30 fps here. |
| DXGI Desktop Duplication | – | – | `AcquireNextFrame` returns `DXGI_ERROR_ACCESS_LOST` every time, even right after `DuplicateOutput`. Also leaves out the mouse pointer. |
| Windows.Graphics.Capture | 5.3 ms average, 12 ms p95 | 8–11% of a core | Includes reading back to the CPU, which the hardware path does not need. Honours `WDA_EXCLUDEFROMCAPTURE` (the recording bar stays out of the video) and draws the pointer. The yellow border can be turned off on this build. |

Windows.Graphics.Capture is used. Preparing it took 1.9–2.4 s, mostly creating the Direct3D device (1.3 s) over Remote Desktop, which is why the recorder starts while the overlay is open. In one process, Direct3D and the capture kept 23 MB of private memory after everything was released (15.5 → 71 → 39 MB); the separate process makes that irrelevant. The 127 MB that DXGI kept in the 1.0.0 measurement could not be measured again because duplication no longer works in this session.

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
