# SnapLite: design notes

**Written for the versions in C#, up to 1.6.1.** Since 2.0.0 SnapLite is written in Rust. It does the same things in the same way, so what follows still holds, except where [`PLAN-RUST.md`](PLAN-RUST.md#decisions) says otherwise: GDI+ is gone, the two processes talk over a pipe, and there are a few libraries. The numbers here are those of the versions named beside them; those of 2.0.0 are in [its section 7](PLAN-RUST.md#7-numbers-that-must-hold). Files such as `Bar.cs` are at the tag [`v1.6.1`](https://github.com/nhutruong-struct/snap-lite/tree/v1.6.1).

A lightweight screenshot tool for Windows 10/11, with features similar to Lightshot but without sending anything over the network.

## Technical decisions

| Decision | Reason |
|---|---|
| C# .NET 10 Native AOT, calling Win32 directly (up to 1.6.1) | A single exe with no .NET installation. The first prototype was 1.5 MB and used 4 MB of private memory when idle. |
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

## Interface

- **Everything is drawn by the app, on plain windows.** No UI framework: that would be larger than the whole exe. Bars, icons and controls are drawn with GDI+, which is already loaded for the drawing tools, so they are sharp at every scale.
- **What floats over the screen is always dark, windows follow the theme.** A bar has to stand out from any picture and must not dazzle, so its colours are fixed (`Bar.cs`). The settings window and the menu are light or dark as Windows is, or as chosen in the settings (`Appearance.cs`).
- **One set of line icons** (`Icons.cs`), as paths on a 20×20 grid with round ends, used in the toolbars, the menu and the settings.
- **One toolbar, under the selection.** It used to be two, one beside and one below. Tools come first, then their colour and history, then what to do with the picture. Copying is what most captures end with, so its button is wide and says so in a word.
- **The settings window is made of real Windows controls** that are painted over (owner draw), and the menu is a real menu. So the Tab key, arrow keys and screen readers work as in every other window. Five pages with a list at the left keep every page short enough to need no scrolling. A chosen appearance or language is shown at once; closing the window without saving takes it back.
- **The date and time are part of the picture, not of the editing.** They are drawn last, over the drawings, on a dark plate that can be read on any background, at one of six places at the edge. The overlay shows them in the selection before it is copied. The time is that of the capture. They get smaller in a small picture and are left out where they could not be read. Off at first; the date is written as the language of the app does.
- **The magnifier is painted from the captured picture**, so the colour it names is the one that will be saved. It is part of the dirty-rectangle painting: moving the mouse repaints only where it was and where it is.
- **A pinned picture is a window with its own copy of the pixels.** To Windows all of it is a title bar, so dragging it, also to another monitor, comes for free. When the last one closes, the memory goes back.
- **Opening the exe always shows something.** A tray app that starts silently looks as if it had not started: Windows 11 puts new tray icons behind the `^` arrow, an app cannot take its own out of there, and notifications are swallowed by Do Not Disturb. So a start by hand opens a small window that says that SnapLite runs, which keys to press, where its icon is and that nothing has to be installed. It is one more page of the settings window, shown alone, so it costs 30 KB of exe and no code of its own for drawing. What is chosen in it counts at once. It can be turned off; opening the exe while it runs shows it all the same.
- **Starting with Windows stays silent.** The entry in the registry carries `--autostart`; entries of older versions get it the first time a newer exe runs.
- **A newer exe takes over from an older copy, after a question.** The hidden main window has the version in its title; without a number it is older than 1.5.0. The new process asks the old one to close as its own menu would, waits for the process to end (a recording is finished first), and only then reads the settings. The exe is never copied or moved: without a signature, an app that installs itself looks like malware to SmartScreen.
- **Capture in 5 seconds** waits with a timer in the tray app and shows a click-through countdown in the middle of the monitor with the mouse. It closes just before the capture, so it is not in the picture.

## Screen recording

Goal: record a region, a window's area or a monitor to MP4 (H.264, AAC) or GIF while staying as light as the screenshot part: no extra CPU or memory while idle, low CPU while recording, and a file that opens even if the recording ends badly.

### Design

- **A separate recorder process.** Choosing *record* opens the usual overlay and, once it is on screen, starts `SnapLite.exe --record`. That process prepares the GPU, Media Foundation and the audio devices while the user is still choosing, then opens the encoder for the size that was chosen and records it. When it exits, all of its memory goes back to Windows, so the tray app stays at its idle size, and a crash while recording cannot take the tray app down. The two processes talk with window messages; the recorder also watches the tray app and stops properly if it disappears.
- **Frames stay on the GPU.** Windows.Graphics.Capture delivers the monitor as a Direct3D texture. The chosen area is copied (and drawn at another size when that is needed, see below) into a texture that keeps the latest picture. For every frame it is drawn into a texture from a fixed pool, with the mouse pointer over it, and that goes straight to Media Foundation's sink writer. The sink writer converts it to NV12 on the GPU and feeds the hardware encoder (Intel Quick Sync, NVIDIA NVENC, AMD VCE). If the textures are refused, the frames are read back into memory for the same encoder, and without a hardware encoder the Microsoft software encoder is used.
- **The GPU that shows the screen.** The Direct3D device is created on the adapter whose output is the monitor under the mouse (where the overlay opens), else on the one that uses the least power. On a laptop the integrated GPU drives the built-in screen, so recording it does not wake the discrete GPU and its fan, and pictures never cross between GPUs.
- **Pool frames are ARGB32.** Media Foundation's `RGB32` is `B8G8R8X8` on the GPU, and Direct3D silently refuses to copy the captured `B8G8R8A8` pictures into it: every frame came out black. The pool and the sink writer's input use `ARGB32` (`B8G8R8A8`) on the GPU; frames in memory stay `RGB32`. A test copies a picture into a pool texture and decodes the file to check it.
- **Constant quality, not a constant bit rate.** The sink writer's default keeps a bit rate, and spends too little on the picture right after the screen changed: text turned blurry whenever a page was switched and got sharp only over the next second or two. The encoder is asked for `eAVEncCommonRateControlMode_Quality` instead (see *Sharpness, measured*). An encoder that refuses it gets 0.2 bit per pixel and frame. The file names its colours (BT.709, 16–235), because players guess otherwise and do not all guess the same.
- **At least Full HD.** An area smaller than 1920×1080 is enlarged by a whole number until one side reaches that: 640×360 becomes 1920×1080, 1280×720 becomes 2560×1440. Every pixel is repeated as it is. A player that fills the screen then has little left to blur, and coloured text keeps its edges, because H.264 stores one colour for every 2×2 pixels. It is done only where the pictures stay on the GPU and a hardware encoder takes them; elsewhere the video has the size of the area.
- **Reduced no more than needed.** Areas over 4096×2304 are drawn at the largest size that fits (5120×2626 becomes 4096×2100), blending 2×2 pixels; what is more than twice too large is halved with mipmaps first. Both ways use one small shader (`Scale.hlsl`, compiled in advance by `tools/compile-shaders.py`). The commands are recorded once in a command list and run with one call per picture, because Media Foundation uses the same device context from its own threads.
- **Frames are drawn, not copied.** With NVIDIA's encoder, a frame filled with `CopySubresourceRegion` showed what was drawn into the source *after* the copy, in most frames of the first 200 ms, although reading the frame back gave the right picture. Waiting for the GPU after each copy cured it, and so does drawing the picture into the frame, which costs no wait. A test encodes a moving pointer and checks every decoded frame.
- **The pointer has its own place in every frame.** Windows draws the pointer into a captured picture only when the screen is refreshed, over Remote Desktop some 30 times a second and at irregular distances, so it stood still in half of the frames of a 60 fps video and jumped in the others. SnapLite reads its place 250 times a second instead, on a thread of its own, and draws it into each frame where it was 83 ms before that frame was due. By then the next place is known, so it moves evenly between the two. That alone was not enough: a place is heard of some milliseconds after the hand was there, never the same number of them, so the speed changed at every place. In a recording of a real hand over Remote Desktop, each step was 32% off those around it. The pointer is therefore at the mean of its way over 100 ms. It is 33 ms later than with straight lines alone, and at the usual speed of a hand about 6 pixels off its way. What it looks like is read once per pointer, on black and on white, which covers transparent and inverting pointers, and step by step for animated ones. Windows still draws the pointer when the one an app can read has another size than the one on the screen: on a monitor with another scale than the main one, and when the user has made the pointer larger.
- **No B-frames.** `MF_LOW_LATENCY` is set: with B-frames the encoder delays every picture by two frames, and fragmented MP4 has no edit list to undo that, so the picture came 67 ms after the sound.
- **Constant frame rate on one clock.** Frames are taken on a high-resolution timer at 30 or 60 per second and stamped with their slot on the QueryPerformanceCounter clock. A screen that did not change is drawn again from the last picture. A slot that is late, because the thread was not scheduled in time or the encoder held all frames of the pool, is not given up: it is filled as soon as there is a frame, with the newest picture and the pointer where it was when the slot was due. When more than a tenth of a second is missing, every other slot gets a frame and the one before it stays for two; an encoder that is too slow for good gets fewer still. The trace counts the slots without a frame of their own and names the times when the encoder was busy.
- **Audio on the same clock.** WASAPI loopback (system sound) and the microphone are captured as 48 kHz stereo float, which Windows converts to from the device format (`AUTOCONVERTPCM`). Every packet carries its QueryPerformanceCounter time; a mixer places it on a timeline at that time. Packets within 20 ms of where the previous one ended are taken as following on, so jitter makes no clicks; silence (loopback sends nothing while nothing plays) and gaps are filled with zeros; sound for a time already written is dropped. So sound cannot drift away from the picture: it is re-placed at its true time whenever it is more than 20 ms off. The mix is encoded as AAC. A device that disappears mid-recording is reopened as the new default device. Picking other speakers or plugging in headphones does not move a stream that was opened on a device (Microsoft's *Stream routing*: apps using WASAPI directly route streams themselves), so the default device's id is checked about once a second and the stream is opened again on the new one; up to a second of sound can be missing at the switch.
- **Every selection of the overlay can be recorded.** Choosing what to record is the screenshot overlay itself, with every way of selecting (region, part of an app, window, monitor with or without the taskbar, all monitors); only the action at the end differs. A capture item covers one monitor, so an area across monitors is captured on each of them and the parts are copied side by side into one texture; corners that no monitor shows stay black.
- **Set up where the area is chosen.** Once an area is selected, a bar next to it shows what goes into the video (computer sound, microphone, pointer, click ring, click sound, countdown, frame rate, format), as icons of one size, each with a key. What an icon does and what is chosen is said in its tooltip, which appears at once and changes with every click; the seconds, the frame rate and GIF also stand inside their icons, so the bar can be read without pointing at it. The choices are kept in the settings, and sent to the recorder with the area. The recorder opens the sound devices of the last recording in advance and reopens them only if the choice changed.
- **A countdown that hides the preparation.** The countdown starts when the area is chosen, so the encoder and the capture open while it runs, and the first frame comes when it ends. It is drawn by a click-through window that is left out of captures and closes 0.1 s before the end.
- **The bar while recording is the bar before it, continued.** Same place, same height, icons of the same size with their words in tooltips, so nothing jumps or changes its look when recording begins. It lies over what is being recorded or next to it, so it has a handle of six dots that says that it can be dragged; to Windows everything but the buttons is a title bar. Dropped beyond an edge or on the taskbar it comes back, because it is needed again to stop. It comes where the record button was, so presses are ignored for its first 0.5 s: a double-click there would cancel the recording.
- **Pausing cuts time out.** `RecordingClock` gives every moment its place in the video, without the pauses. The frame slots and the sound both use it, so they stay together; sound that arrives for a paused moment is dropped. The capture goes on during a pause, so that the first picture after it is a new one. Nothing is written meanwhile, and the file needs no editing afterwards.
- **Click sounds are made, not recorded.** The sound thread looks at the mouse buttons every 10 ms (`GetAsyncKeyState`, no hook) and mixes in a short synthesized click for clicks inside the area that are not on SnapLite's own windows. It works without any sound device.
- **Click rings are drawn into the frames.** The thread that follows the pointer also looks at the buttons, every 4 ms. A ring grows and fades for 0.45 s at the place of the click, drawn on the GPU over the pointer and as late as the pointer (83 ms), so the two stay together. Its 24 steps are textures made once at the start.
- **GIF is written while recording too.** SnapLite has a writer of its own (`GifWriter.cs`), because how large such a file gets depends on choices that the encoders of Windows leave to the app. For every frame, only the smallest rectangle that changed is stored, and pixels in it that did not change are transparent, which packs best. Each part has its own 255 colours: the exact ones when there are no more than that, else the best ones by median cut. A frame without changes only makes the one before it stay longer. It records 15 frames per second at the size of the area, reduced to Full HD at most. Every part is flushed when it is complete, so a recording that is cut short still plays.
- **Discarding asks in a dialog, with the warning sound of Windows.** It used to be a second press on a button that had changed its text, which was easy to miss. The recording is paused while it asks, so neither the time that takes nor the sound is in the video, and the window is left out of captures like the bar. Enter and `Esc` keep the video, and the second half of a double-click is no answer. The pause shortcut goes on, the stop shortcut saves.
- **The clock in the video is drawn on the GPU.** Its picture is made again only when the second changes and is laid over every frame with the pointer, so the time also runs while the screen stands still. It shows the date and time of the day rather than the length of the video, which every player shows.
- **The file is shown at the end.** `SHOpenFolderAndSelectItems` selects it in the folder's open window if there is one. It runs on its own thread, because Explorer can take a second.
- **Feedback from the moment the area is chosen.** The bar appears next to the area at once, saying *Preparing…*, and the tray icon turns red; without a countdown the time starts with the first frame, usually within 1.5 s (see the measurements). Stopping meanwhile closes the recorder and leaves no file.
- **A small encoder opened while choosing.** The first encoder a process opens loads the DLLs of Media Foundation and the driver (0.7–1.2 s here). While the area is chosen, the recorder opens and closes a 640×360 one on its own thread; the real one then takes about 0.3 s. It is skipped when the area is already there, the real encoder waits for it rather than opening beside it on the same device, and stopping does not wait for it.
- **The screen stays on.** While recording, the recorder asks Windows to keep the display and the computer awake (`SetThreadExecutionState`), so a long recording with nobody at the mouse is not cut short by sleep or by a screen that turns off and changes the display.
- **Recording again at once.** Pressing the record shortcut right after cancelling uses the recorder that is still getting ready; while the last one is closing or saving, the overlay opens as soon as it is gone.
- **The video is ready when recording stops.** Frames and sound are encoded while recording, so there is nothing to render afterwards: stopping writes the last fragment, and the recorder tells the tray app at once. Closing the capture, the sound devices, Direct3D and Media Foundation (70–960 ms here) happens after that, before the process exits.
- **The first frame waits for the overlay, not for the encoder.** The overlay closes when the area is sent; the 150 ms that keep it out of the first frame are counted from then, so they have usually passed by the time the encoder is open and the capture has started.
- **Fragmented MP4.** The file is written as a moov header followed by fragments, so everything up to the last complete fragment stays playable if the recorder is killed, the disk fills up or the computer loses power.
- **How long a frame stays is put right at the end.** The fragments have only the lengths of their frames, not their times. When slots got no frame, a hardware encoder and Media Foundation got the length before the hole right in some places and wrong in others (`SendStreamTick` does not help), and everything after a wrong one played too early: a recording of 6.9 s lost 0.8 s of picture that way, and the sound came late from then on. `Mp4Lengths.cs` writes the length of every frame into the finished file, and the right times into its index. It has nothing to do when no slot was left out. With frames in memory Media Foundation repeats a frame instead, so nothing has to be done.
- **Bounded memory.** Pools have a fixed size (6 frames, a 4 s audio timeline). The sink writer does not block (`MF_SINK_WRITER_DISABLE_THROTTLING`), so a slow encoder cannot stall the capture; instead an empty pool means that the next frame waits, never more memory.
- **What ends a recording properly:** the stop button, the shortcut, the tray menu, exiting SnapLite (it waits up to 10 s for the file), signing out or shutting down (`WM_ENDSESSION`: the recorder answers only once the file is complete), a display change or an unplugged monitor, less than 200 MB free on the disk (checked every 2 s, so the end of the file can still be written), or the tray app being killed (the recorder notices within 0.5 s). In each case the writer is finalized and the user is told why it stopped. An error after frames were written also finishes the file and says where it is.
- **Fragmented MP4, the trade-off.** A file whose recorder was killed has every complete fragment but no total duration; players that read fragmented MP4 (Windows Media Player and Films & TV, VLC, browsers) play it, while some older editors import only plain MP4 or cannot seek in it. Re-saving it with any editor fixes that. A recording that ends normally has its duration and seeks normally.

### Capture API, measured

1920×1080 area of a test window on a 5120×2626 Remote Desktop session (Windows 11 build 26300, i7-9850H, Intel UHD 630 + Quadro T2000), 90 frames, time until the pixels are in CPU memory:

| API | Per frame | CPU at 30 fps | Notes |
|---|---|---|---|
| GDI `BitBlt` | 64 ms average, 80 ms p95 | 24% of a core | Too slow for 30 fps here. |
| DXGI Desktop Duplication | – | – | `AcquireNextFrame` returns `DXGI_ERROR_ACCESS_LOST` every time, even right after `DuplicateOutput`. Also leaves out the mouse pointer. |
| Windows.Graphics.Capture | 5.3 ms average, 12 ms p95 | 8–11% of a core | Includes reading back to the CPU, which the hardware path does not need. Honours `WDA_EXCLUDEFROMCAPTURE` (the recording bar stays out of the video) and draws the pointer. The yellow border can be turned off on this build. |

Windows.Graphics.Capture is used. Preparing it took 1.9–2.4 s, mostly creating the Direct3D device (1.3 s) over Remote Desktop, which is why the recorder starts while the overlay is open. In one process, Direct3D and the capture kept 23 MB of private memory after everything was released (15.5 → 71 → 39 MB); the separate process makes that irrelevant. The 127 MB that DXGI kept in the 1.0.0 measurement could not be measured again because duplication no longer works in this session.

### Recording, measured

Recorder process with the NVIDIA hardware encoder, frames on the GPU, 1920×1080 area of an animated test window on the same Remote Desktop session. CPU and memory are of the recorder process, sampled every second.

| Item | Target | Measured |
|---|---|---|
| Exe size | ≤ 2,400,000 bytes (was 2,200,000 before the new interface) | 1.6.1: 2,387,456 bytes (1.6.0: 2,387,968; 1.5.0: 2,334,208; 1.4.0: 2,304,000; 1.3.0: 2,161,664; 1.2.0: 1,858,560) |
| Private memory of the tray app when idle, before any recording | ≤ 5 MB | 1.5.0: 3.34–3.56 MB when started with Windows, 4.50–4.74 MB after the start window was closed (1.4.0: 3.33–3.50 MB, 4.50–4.56 MB after its settings were closed). After a capture both keep 5.3–5.5 MB |
| Key press to visible overlay | ≤ 5 ms slower than 1.2.0 | Not measurable to 5 ms here: end to end, both versions took 144–839 ms in interleaved runs, varying with the load on the shared machine. The code on that path did not change; the first paint of the overlay at 5120×2626, measured alone, took 6.1–11.4 ms (minimum) against 7.5–10.3 ms for 1.2.0. |
| Frames dropped, 1080p at 30 fps | ≤ 1% | 0 in five 30 s recordings with sound (905, 905, 904, 904, 901 frames), 0 of 452 (15 s); at 60 fps 0 of 606 |
| CPU while recording | low | 4.4–6.0% of one core without sound, 8.7–8.9% with sound (0.4–0.7% of the 12-thread CPU) |
| Memory while recording | must not grow | 150–197 MB private, 87–105 MB working set, flat after the first seconds (30 s: 179 → 197 MB by 10 s, then 197 MB to the end). Most of it is the NVIDIA driver and encoder; it all goes back to Windows when the recorder exits. The tray app does not grow. |
| Recorder ready to take an area | before the overlay closes | 0.4–1.0 s after launch |
| Area chosen to first frame | – | 0.5–2.3 s, mostly opening the encoder (0.4–1.4 s; after the small one, when the area came 3 s after launch, 0.16–0.45 s; the first recording with a newly built exe took 4–27 s in all three tries, while Direct3D made a new shader cache for that exe in `%LOCALAPPDATA%\D3DSCache`, and a copy of an exe already run did not; once it took 6.9 s for no known reason) and starting the capture (0.1–0.8 s); from the capture starting to the first frame 64–204 ms, 189–483 ms when the 150 ms were counted from the capture starting. Slower when the shared machine is busy |
| Stop while preparing | no file | Bar shown before the first frame; stopped 0.74 s later, while Direct3D was still being created, and no file was left |
| Stop to file complete | as fast as possible | 24–235 ms until the tray app is told, against 443–1251 ms when the recorder closed everything first (interleaved runs); the last sound and the end of the file take about 30 ms. The recorder exits 0.14–0.8 s after the stop. |
| Sound against picture | no drift | A tone written at 1.000 s decodes at 1.0001 s, with the hardware and the software encoder. Audio timestamps come from the same clock as the frames. |
| Larger videos | no skipped frames | 640×360 enlarged to 1920×1080 at 30 fps, 1800×1000 enlarged to 3600×2000 at 60 fps and a 3840×1906 screen at 30 fps: 0 of 212, 425 and 211 frames skipped; 166, 372 and 274 MB private memory |
| Pointer moving at an even speed, 60 fps over Remote Desktop | even steps | Stands still in 0% of the frames, steps vary by 6–8%, against 47–55% and 96–125% when Windows draws it; at 30 fps 0% and 4–5%, against 17% and 62%. 0 of 302 frames skipped |
| Pointer whose places come up to 14 ms late, as from a real hand, 60 fps | even steps | Steps vary by 4%, against 28% with straight lines alone (1.5.0) |
| Encoder overloaded: a 3840×1906 screen at 60 fps while four other 4K videos are encoded on the same card | everything stays in its place | The pointer is at most 4 ms off its time and never moves more than 2.2 times its usual step, against 1.6 s and 25 times (225 pixels in one frame) in 1.5.0. With sound, picture and sound end 11 ms apart, against 0.7 s. 27–42% of the slots had no frame of their own. The picture under the pointer can be up to 0.4 s newer than its time while it lasts. When the recording is stopped during the overload, the last 0.3 s can be missing |
| A video played back inside a Remote Desktop session at 3840×1810 | – | Never smooth, whatever the file is like: the session showed 26 pictures a second of a 60 fps video and 21 of the same one at 30 fps, at uneven distances (steps vary by 43% and 48%). Windows limits such sessions to about 30 frames a second (`DWMFRAMEINTERVAL`). Judge how smooth a recording is by its frames or on the computer one sits at |
| GIF, 640×360, a clock that changes in every frame | – | 92 pictures in 6.1 s, 147 KB; 93 MB private memory, 1.1 s of CPU for the whole recording |
| File size | – | 0.7–1.0 Mbit/s in those three with little moving, 5.8 Mbit/s for a page of text that scrolls, 4.1 Mbit/s for a panning photo with film grain (all 1080p30); detail that changes everywhere at once has no upper limit |

The rows on CPU and memory while recording were measured before the constant quality and the larger videos.

### Sharpness, measured

A page of 15–21 px text in several colours at 1080p30: still, scrolling 16 px a frame, then replaced by a dark page. Every decoded frame is compared with the original; the numbers are the signal-to-noise ratio of the brightness in dB, higher is better. Below about 37 dB text looks smeared.

| Encoder | Rate control | Start | Scrolling | First 3 frames after the page changed | Worst frame | File |
|---|---|---|---|---|---|---|
| NVIDIA | bit rate, 6.2 Mbit/s (before) | 36.2 | 39.3 | 36.1 | 35.8 | 2839 KB |
| NVIDIA | quality 80 (now) | 40.9 | 40.8 | 42.1 | 39.4 | 3079 KB |
| Intel | bit rate, 6.2 Mbit/s (before) | 37.7 | 39.7 | 28.3 | 25.5 | 3223 KB |
| Intel | quality 80 (now) | 40.3 | 40.1 | 41.8 | 39.1 | 1708 KB |
| Microsoft, software | bit rate, 6.2 Mbit/s (before) | 40.4 | 38.9 | 41.7 | 36.7 | 3887 KB |
| Microsoft, software | quality 80 (now) | 41.7 | 41.5 | 43.0 | 40.0 | 3734 KB |

Quality 90 gave 1–2 dB more on text, but five times the size for the panning photo (20.6 against 4.1 Mbit/s). Asking for a peak-limited or unconstrained variable bit rate made the sink writer drop the NVIDIA encoder for a Microsoft one, and failed with the software encoder. Counting colour as well, everything stays at 30–33 dB whatever the settings: that is 4:2:0, and what enlarging helps with (34–36 dB at 2×).

Tried and not kept, measured the same way: opening a throw-away encoder while the user chooses made the real one open 0.1–0.7 s sooner, but starting the capture got slower by about as much and the first frame came no sooner (and a cancelled recorder would have to wait for it); a capture pool of one picture instead of two left memory where it was (161–188 MB both ways); `DOTNET_GCgen0size` and `DOTNET_GCConserveMemory` did not lower the tray app's idle memory (3.37–3.38 MB).

Endings checked on this machine, each file read back with Media Foundation:

| Ending | Result |
|---|---|
| Stop | Complete file, duration written |
| Stop after a pause of 3 s | The pictures before and after the pause follow each other directly; clicks are heard where they were made, those during the pause are not |
| Discard, answered with *Discard the video* | No file |
| Discard, answered with *Resume* after about 2 s | Complete file without those 2 s, the dialog and its sound |
| Recorder killed after 8 s | 225 frames (7.5 s) and the sound up to there play; no total duration |
| Tray app gone | The recorder stopped within 0.5 s; complete file |
| Display change (`WM_DISPLAYCHANGE` sent to the recorder) | Stopped, reported as such; complete file |
| Shutdown (`WM_QUERYENDSESSION`, `WM_ENDSESSION`, then the process killed at once, as Windows does) | `WM_ENDSESSION` returned after 0.66 s; complete file |
| Disk full, a real resolution change or unplugged monitor, exiting from the tray menu | Not tested here: the disk could not be filled safely, the shared session's resolution was not changed, and the tray app's menu needs a person. They use the same stop path as above. |

## Scope

- **Included:** region, window and full-screen capture (with or without the taskbar), adjustable selection, the same area as last time, a magnifier with the colour code, capture after 5 seconds, pen, line, arrow, rectangle, ellipse, highlighter, text, numbered steps, pixelate, colors, undo/redo, copy, save as PNG/JPG, pin to the screen, quick full-screen capture to a file and the clipboard, tray icon, configurable shortcuts, start with Windows, the date and time in pictures, light and dark appearance, Vietnamese/English/Japanese interface. Screen recording of a region, a window's area or a monitor to MP4 (H.264 and AAC) at 30 or 60 fps or to GIF, with a countdown, pauses and discarding, and a choice of the pointer, click rings, the computer's sound, the microphone, click sounds and a running date and time.
- **Not included here:** macOS and Linux. These notes are about the app on Windows, which calls the Windows APIs directly. What is different there is in [`PLAN-RUST.md`](PLAN-RUST.md) and [`PLAN-MACOS.md`](PLAN-MACOS.md).
- **Not included in recording:** choosing the bitrate, a separate track per sound source, following a window that moves, drawing on the video, a webcam picture. Showing pressed keys, because it would also show passwords.
- **Not included:** upload, social sharing, similar image search, printing. Copying text out of a picture, because the recognizer that comes with Windows does not know Vietnamese (`OcrEngine.IsLanguageSupported("vi-VN")` is false on Windows 11 build 26300), and another one would have to be shipped with the app. Long screenshots were left out too, until 2.0.0 found [a way that works in every app](PLAN-RUST.md#12-what-is-new-in-200-beside-the-port): the user scrolls, and SnapLite only looks.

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
- A recording keeps the area chosen at the start; a window that moves or resizes is not followed.
- An area across several monitors has not been recorded on a real multi-monitor setup yet; only the way it is put together is tested.
- Any change of the display configuration (resolution, scaling, a monitor plugged in or out) ends the recording, which is then saved.
- Areas larger than 4096×2304 are reduced to fit. Over Remote Desktop the screen is composed about 30 times a second, so 60 fps repeats every other picture there; only the pointer moves in every frame.
- The computer's sound, the microphone and click sounds are mixed into one track.
- The pointer is drawn as often as the screen is refreshed, no smoother, on a monitor with another scale than the main one and when it has been made larger in the Windows settings.
- Click sounds are looked for every 10 ms, click rings every 4 ms; a click shorter than that can be missed. Clicks in a window that runs as administrator may not be seen.
- A GIF has 256 colours at most in each part, so photos and films show bands, and their files are very large.
- A pinned picture is not updated, and it is in later captures and recordings like any other window.
- On Windows 10 before version 2104 Windows draws a yellow frame around the recorded monitor; it cannot be turned off there.
