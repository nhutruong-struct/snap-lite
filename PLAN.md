# SnapLite: design notes

How SnapLite 2.0.0 is built, why it is so, what was measured, and what is still open. For what it does and how to use it, see the [README](README.md).

These notes replace three files: the notes on the version in C#, the plan for Rust and the plan for macOS. What was planned, and the numbers of the trials before, are in [those files at the tag `v2.0.0`](https://github.com/nhutruong-struct/snap-lite/tree/v2.0.0). The code in C#, up to 1.6.1, is at the tag [`v1.6.1`](https://github.com/nhutruong-struct/snap-lite/tree/v1.6.1).

- [Structure](#structure)
- [What each system allows](#what-each-system-allows)
- [Interface](#interface)
- [Screen recording](#screen-recording)
- [Long screenshots and updates](#long-screenshots-and-updates)
- [Windows](#windows)
- [macOS](#macos)
- [Linux](#linux)
- [Numbers](#numbers)
- [Working on it](#working-on-it)
- [Not included](#not-included)
- [Still open](#still-open)
- [Known limitations](#known-limitations)

## Structure

One code base in Rust for Windows, macOS and Linux. What the app does is written once; each system gets a thin layer that calls its own APIs. No webview and no UI framework.

```
rust/crates/
  snaplite-core/           calls no system
    canvas, raster, pixels, geometry, icons, stamp, watermark, strings
    overlay/               controller, painter, selection, shapes, history, magnifier, bars, text editor
    recording/             flow, clock, frame plan, mixer, pointer path, click rings, GIF, MP4
    scroll/                joins the looks at a long page
    app/                   settings, shortcuts, theme, updates
  snaplite/                the app, and what is alike on several systems
    platform/windows/      Win32, GDI, Windows.Graphics.Capture, Direct3D, Media Foundation, WASAPI, UI Automation
    platform/macos/        AppKit, CoreText, ScreenCaptureKit, VideoToolbox, Accessibility
    platform/linux/        X11, D-Bus, portals, PipeWire, GStreamer, AT-SPI
  e2e/                     tries the real app with mouse and keyboard, the same scenarios on every system
```

| Decision | Reason |
|---|---|
| Rust everywhere, instead of C# on Windows and something else for the others | Every feature and fix is written once, and the APIs of all three systems can be called directly. |
| Two crates for the app, not one per system | The compiler leaves out the other systems' folders, and `snaplite-core` cannot call a system by accident because it depends on none. |
| Own layer for windows instead of `winit` or `tao` | `winit` [cannot place a window on Wayland](https://docs.rs/winit/latest/winit/window/struct.Window.html), which the bar and the pins need. `tao` brings GTK 3 on Linux. |
| No UI toolkit | The few figures found for apps with egui or Slint start at 5 MB of exe and 30 MB of memory ([egui](https://github.com/emilk/egui/issues/9062), [Slint](https://dev.to/trystan_sarrade/how-i-took-my-rust-gui-from-135-mb-to-30-mb-by-ditching-the-gpu-2i7d)). |
| Shapes filled by an own rasteriser of exact areas; only the outlines come from `tiny-skia-path` | A picture gets the same drawing on every system, which one set of tests can check. It writes straight into the pixels that the systems use, without a second picture for masks. |
| The overlay calls nobody | Its owner tells it what the user did, then fetches what to repaint, which pointer to show and what was asked for (copy, save, pin, …). So tests need no stand-in for a system, and messages that arrive in the middle of a call cannot find it half-changed. |
| Text by each system | Right Vietnamese and Japanese glyphs without shipping code for text. |
| PNG and JPG by Rust crates | Same files everywhere. PNG is 2 to 7 times as fast as with GDI+ (level 5 with `zlib-rs`). Which pixels are kept never changes, how they are written does: a palette of 1, 2, 4 or 8 bits for up to 256 colours (3 to 5 times smaller for flat interfaces), 8 bit grey, else colours. Text and flat colours get no filter, which is 14 to 23% smaller than Paeth at the same time; a picture whose neighbours are mostly equal is told from a photo by compressing a few strips both ways, everything else keeps Paeth. A JPG has optimized Huffman tables: the same pixels in 1.6 to 8.5% fewer bytes, in a third more time. Tried and left: filters per row (1% for a tenth more time), levels 7 to 9 (twice to ten times the time for 1 to 14%), progressive JPG (larger than baseline with optimized tables), 4:4:4 (a third more bytes). |
| Dim the background while painting, band by band | Avoids a second, darkened copy of the screen (54 MB at 5120×2626). |
| Draw shapes straight into the picture and undo from saved pixels | Repainting does not slow down as shapes are added. |
| Pick windows by their position and crop the captured screen | What lights up is exactly what is saved. Asking each window to draw itself would leave out what covers it, but some apps then come out black. |
| Suggest the smallest part of an app of at least 160×100 | Suggesting the very smallest would pick single buttons and words. The wheel reaches those. |
| Settings in `settings.ini`, the same names on every system | No library for it. Users of 1.6.1 keep their settings. |
| All languages side by side in one source file | A missing translation is a compile error, and there are no resource files to ship. |
| Few crates, versions pinned, licences and advisories checked by CI | Each one is a cost in size and trust. |

Beside the port, 2.0.0 brought:

| What | Where | How, and why so |
|---|---|---|
| Watermark | `watermark.rs` | One text for pictures and videos, slanted by 30° and repeated, so that cutting an edge off does not remove it. White with a thin dark edge, both faint: it shows on every background |
| Shortcut on the desktop | `platform/*/desktop_shortcut.rs` | `.lnk`, a symbolic link, or a `.desktop` file. Nothing of the user with the same name is ever replaced. Desktops that show no icons do not offer it |
| Last area | `app/settings.rs` | Kept in `settings.ini`, one for pictures and one for videos. Chosen with `R`, not by itself: most captures are of something else |
| Dashed lines through the mouse, and a plus where they meet | `overlay/crosshair.rs` | Only while an area is chosen. SnapLite paints the plus and hides the pointer of the system meanwhile: it looks the same everywhere and never leaves the lines |
| A ring as the pointer while drawing | `overlay/brush.rs` | A plus looked as if an area were chosen. The ring has the colour and the width of what a click would leave. SnapLite paints it, so it is the same on every system, and leaves it out at the tip of the arrow or the corner that is being drawn |
| Tick and cross | `overlay/shapes.rs` | Always green and red, whatever colour is chosen |
| Toolbar | `overlay/toolbar.rs`, `overlay/flyout.rs` | One row. Tools of a kind share a button that shows the one used last |
| Long screenshots | `scroll/` in the core, `scrolling.rs`, `platform/*/scroll_capture.rs` | The user scrolls; SnapLite only looks at the area about ten times a second. That needs no permission to control other apps and works in all of them |
| Updates | `app/update.rs` in the core, `update.rs`, `platform/*/replace.rs` | From a button on the page about the app, never by itself. See below |

## What each system allows

✔ all of it · ◐ with a difference · ✘ not possible

| Feature | Windows | macOS | Linux, X11 | Linux, KDE on Wayland | Linux, GNOME on Wayland |
|---|---|---|---|---|---|
| Overlay, region, drawing tools, magnifier | ✔ | ✔ | ✔ | ✔ | ✔ |
| Select a window with a click | ✔ | ✔ | ✔ | ✔ by a script inside KWin | ✘ GNOME tells no app where windows are |
| Select a part of an app | ✔ | ◐ after allowing Accessibility | ◐ not in browsers | ◐ not in browsers; Qt only while accessibility is on | ✘ |
| Long screenshots | ✔ | ✔ | ✔ | ✔ | ✘ every look at the screen flashes or asks |
| Shortcut | `PrtSc` | `⇧⌘2`; Macs have no `PrtSc` | `PrtSc` | `PrtSc` | ◐ from GNOME's own list or its portal, else bound by hand to `snaplite --capture` |
| First use | nothing to allow | ◐ Screen Recording, asked again from time to time | nothing to allow | ◐ possibly one question | ◐ one question for pictures, a picker for each recording |
| Pin to the screen | ✔ | ✔ | ✔ | ✔ through XWayland | ✔ through XWayland |
| MP4 | ✔ | ✔ | ◐ WebM without an encoder for H.264 | ◐ same | ◐ same |
| Recording bar left out of the video | ✔ | ✔ | ◐ kept beside the area; hidden for the full screen | ◐ same | ◐ same |
| Mouse pointer in pictures | ✔ | ✔ | ✔ | ✔ | ✘ only in videos |
| Rings and sounds for clicks | ✔ | ✔ | ✔ | ✘ no app hears of clicks elsewhere | ✘ same |

Sources: GNOME has [no layer-shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1), gives [window positions to portals only](https://github.com/GNOME/gnome-shell/blob/main/js/misc/introspect.js) and [dropped X11](https://www.theregister.com/2026/03/19/gnome_50/); KDE [hides the windows of the program that records](https://github.com/KDE/kwin/commit/5c5de388a), but not through the portal; a fresh Fedora has only [an empty stand-in for H.264](https://discussion.fedoraproject.org/t/confusion-about-ciscos-openh264/199050); macOS [no longer honours a window's wish not to be captured](https://developer.apple.com/documentation/appkit/nswindow/sharingtype-swift.enum/none), so the bar is left out with the content filter of our own stream.

## Interface

- **Everything is drawn by the app, on plain windows.** No UI framework: that would be larger than the whole exe. Bars, icons and controls are drawn by the same code as the shapes on a picture, so they are sharp at every scale and look the same on every system.
- **What floats over the screen is always dark, windows follow the theme.** A bar has to stand out from any picture and must not dazzle, so its colours are fixed (`bar.rs`). The settings window and the menu are light or dark as the system is, or as chosen in the settings (`appearance.rs`).
- **One set of line icons** (`icons.rs`), as paths on a 20×20 grid with round ends, used in the toolbars, the menu and the settings.
- **One toolbar, under the selection.** Tools come first, those of a kind behind one button that shows the one used last; then their colour and history, then what to do with the picture. Copying is what most captures end with, so its button is wide and says so in a word.
- **On Windows the settings window is made of real controls** that are painted over (owner draw), so the Tab key, arrow keys and screen readers work as in every other window. On macOS and Linux SnapLite draws it (`settings_view.rs`) from the same layout (`settings_layout.rs`). Five pages with a list at the left keep every page short enough to need no scrolling. A chosen appearance or language is shown at once; closing the window without saving takes it back.
- **The date and time are part of the picture, not of the editing.** They are drawn last, over the drawings, on a dark plate that can be read on any background, at one of six places at the edge. The overlay shows them in the selection before it is copied. The time is that of the capture. They get smaller in a small picture and are left out where they could not be read. Off at first; the date is written as the language of the app does.
- **The magnifier is painted from the captured picture**, so the colour it names is the one that will be saved. It is part of the dirty-rectangle painting: moving the mouse repaints only where it was and where it is.
- **The magnifier keeps out of the way.** It is above and to the right of the mouse at first: that is free before the first point, as the area is usually dragged down and to the right from there, and it stays free while that is done. Where the area or the edge of the monitor is in the way, it goes to another quadrant around the mouse. During a drag it stays there for as long as that is free, so that it does not jump to and fro while the drag is nearly straight. Where no place is free, as in a corner that the area is dragged into, it covers as little of the area as it can, never the mouse (`magnifier::place`).
- **Thin lines of whole pixels.** The frame of the area, and of what a click would select, is dashed: the accent colour with dark dashes between, so that one of the two shows on any picture. It is one pixel of the monitor wide up to 150 % and two at 200 %; the lines through the mouse and the plus are one pixel up to 300 %. Whole pixels stay sharp. The dashes keep to a grid of the image, so they stand still while an edge moves.
- **What was drawn can be chosen, moved and deleted.** A click on a mark chooses it, whatever tool is on; the topmost under the mouse wins, a box or an ellipse without a fill only at its line. A drag that begins on a mark draws, as people start arrows on boxes, except on the chosen mark, which it moves, and without a tool, where it moves any mark at once. While a mark is chosen, a click elsewhere only lets go of it, so that it stamps no number by mistake. The chosen mark has a light frame and a button that deletes it; Delete and Backspace do the same, the arrow keys move it by a pixel, with Shift by ten, Esc lets go. Frame and button are drawn on the screen only, never into the picture.
- **Marks stay pixels in the picture, and the picture as captured is kept where they changed it** (`history.rs`), in squares of 64 pixels. Moving, deleting and undo put those back where a mark was and draw again, from the bottom up, the marks that lie there, so that the marks below and above it, the highlighter and the pixelated parts look as if drawn in that order. Only where the mark was and is is drawn again, and of a large box only its sides: on a picture of 5120 × 2880, a box of 1600 × 1200 follows the mouse in 0.7 ms on average, with everything repainted (release build, on a Mac). What is kept is never more than one picture; beyond 256 MB the lowest marks become part of the picture and can no longer be undone. A deleted number of the step tool leaves the others as they are; the next one follows the highest that is left.
- **What is outside the round corners of a window is transparent.** Only when the selection is the window that was clicked, or a part of it that has one of its corners; an area drawn by hand is what the screen showed. The picture stays the captured one (see above), and only the corners are cut. macOS is asked for a picture of the window alone, whose alpha tells its corners, because they differ from app to app; that takes about 0.1 to 0.2 s and begins with the click, and a copy that is asked for earlier waits for it. Windows 11 rounds by 8 pixels (4 for small windows, at 100 %), but does not say when it leaves that out, as for a window beside an edge of the screen: there the edge has one colour up to the tip, and nothing is cut. Pixels at the edge that show both get the colour of the window and an alpha, so no line of the background is left. What was drawn over a corner stays, and so does a corner that another window covers. A JPG has no alpha and shows the background; on the clipboard of Windows a PNG carries the alpha and the usual bitmap lies beside it for programs that know only that. The overlay stays open until that PNG is made, so it is compressed in the quickest way, not as a file is. H.264 has no alpha either, so a video is black there, as players are around it, while a GIF is transparent. Linux tells nobody about corners.
- **A pinned picture is a window with its own copy of the pixels.** To Windows all of it is a title bar, so dragging it, also to another monitor, comes for free. When the last one closes, the memory goes back.
- **Opening the exe always shows something.** A tray app that starts silently looks as if it had not started: Windows 11 puts new tray icons behind the `^` arrow, an app cannot take its own out of there, and notifications are swallowed by Do Not Disturb. So a start by hand opens a small window that says that SnapLite runs, which keys to press, where its icon is and that nothing has to be installed. It is one more page of the settings window, shown alone. What is chosen in it counts at once. It can be turned off; opening the exe while it runs shows it all the same.
- **Starting with the computer stays silent.** On Windows and Linux the entry for it carries `--autostart`; entries of older versions get it the first time a newer exe runs.
- **On Windows a newer exe takes over from an older copy, after a question.** The hidden main window has the version in its title; without a number it is older than 1.5.0. The new process asks the old one to close as its own menu would, waits for the process to end (a recording is finished first), and only then reads the settings. Apart from an update that the user asks for, the exe is never copied or moved: without a signature, an app that installs itself looks like malware to SmartScreen.
- **Capture in 5 seconds** waits with a timer in the tray app and shows a click-through countdown in the middle of the monitor with the mouse. It closes just before the capture, so it is not in the picture.

## Screen recording

Goal: record a region, a window's area or a monitor to MP4 (H.264, AAC) or GIF while staying as light as the screenshot part: no extra CPU or memory while idle, low CPU while recording, and a file that opens even if the recording ends badly.

The separate process, the clock, the pauses, the bar, the frame slots, the mixer and the GIF are the same on all three systems. What names Media Foundation, Direct3D or WASAPI is about Windows; [macOS](#macos) and [Linux](#linux) have their own way there.

### Design

- **A separate recorder process.** Choosing *record* opens the usual overlay and, once it is on screen, starts the program again with `--recorder`. That process prepares the GPU, Media Foundation and the audio devices while the user is still choosing, then opens the encoder for the size that was chosen and records it. When it exits, all of its memory goes back to Windows, so the tray app stays at its idle size, and a crash while recording cannot take the tray app down. The two talk over pipes, one line of text for each message (`protocol.rs`); a closed pipe tells the recorder at once that the tray app is gone, and it stops properly.
- **Frames stay on the GPU.** Windows.Graphics.Capture delivers the monitor as a Direct3D texture. The chosen area is copied (and drawn at another size when that is needed, see below) into a texture that keeps the latest picture. For every frame it is drawn into a texture from a fixed pool, with the mouse pointer over it, and that goes straight to Media Foundation's sink writer. The sink writer converts it to NV12 on the GPU and feeds the hardware encoder (Intel Quick Sync, NVIDIA NVENC, AMD VCE). If the textures are refused, the frames are read back into memory for the same encoder, and without a hardware encoder the Microsoft software encoder is used.
- **The GPU that shows the screen.** The Direct3D device is created on the adapter whose output is the monitor under the mouse (where the overlay opens), else on the one that uses the least power. On a laptop the integrated GPU drives the built-in screen, so recording it does not wake the discrete GPU and its fan, and pictures never cross between GPUs.
- **Pool frames are ARGB32.** Media Foundation's `RGB32` is `B8G8R8X8` on the GPU, and Direct3D silently refuses to copy the captured `B8G8R8A8` pictures into it: every frame came out black. The pool and the sink writer's input use `ARGB32` (`B8G8R8A8`) on the GPU; frames in memory stay `RGB32`. A test copies a picture into a pool texture and decodes the file to check it.
- **Constant quality, not a constant bit rate.** The sink writer's default keeps a bit rate, and spends too little on the picture right after the screen changed: text turned blurry whenever a page was switched and got sharp only over the next second or two. The encoder is asked for `eAVEncCommonRateControlMode_Quality` instead (see *Sharpness, measured*). An encoder that refuses it gets 0.2 bit per pixel and frame. The file names its colours (BT.709, 16–235), because players guess otherwise and do not all guess the same.
- **At least Full HD.** An area smaller than 1920×1080 is enlarged by a whole number until one side reaches that: 640×360 becomes 1920×1080, 1280×720 becomes 2560×1440. Every pixel is repeated as it is. A player that fills the screen then has little left to blur, and coloured text keeps its edges, because H.264 stores one colour for every 2×2 pixels. It is done only where the pictures stay on the GPU and a hardware encoder takes them; elsewhere the video has the size of the area.
- **Reduced no more than needed.** Areas over 4096×2304 are drawn at the largest size that fits (5120×2626 becomes 4096×2100), blending 2×2 pixels; what is more than twice too large is halved with mipmaps first. Both ways use one small shader (`scale.hlsl`, compiled in advance by `tools/compile-shaders.py`). The commands are recorded once in a command list and run with one call per picture, because Media Foundation uses the same device context from its own threads.
- **Frames are drawn, not copied.** With NVIDIA's encoder, a frame filled with `CopySubresourceRegion` showed what was drawn into the source *after* the copy, in most frames of the first 200 ms, although reading the frame back gave the right picture. Waiting for the GPU after each copy cured it, and so does drawing the picture into the frame, which costs no wait. A test encodes a moving pointer and checks every decoded frame.
- **The pointer has its own place in every frame.** Windows draws the pointer into a captured picture only when the screen is refreshed, over Remote Desktop some 30 times a second and at irregular distances, so it stood still in half of the frames of a 60 fps video and jumped in the others. SnapLite reads its place 250 times a second instead, on a thread of its own, and draws it into each frame where it was 83 ms before that frame was due. By then the next place is known, so it moves evenly between the two. That alone was not enough: a place is heard of some milliseconds after the hand was there, never the same number of them, so the speed changed at every place. In a recording of a real hand over Remote Desktop, each step was 32% off those around it. The pointer is therefore at the mean of its way over 100 ms. It is 33 ms later than with straight lines alone, and at the usual speed of a hand about 6 pixels off its way. What it looks like is read once per pointer, on black and on white, which covers transparent and inverting pointers, and step by step for animated ones. Windows still draws the pointer when the one an app can read has another size than the one on the screen: on a monitor with another scale than the main one, and when the user has made the pointer larger.
- **No B-frames.** `MF_LOW_LATENCY` is set: with B-frames the encoder delays every picture by two frames, and fragmented MP4 has no edit list to undo that, so the picture came 67 ms after the sound.
- **Constant frame rate on one clock.** Frames are taken on a high-resolution timer at 30 or 60 per second and stamped with their slot on the QueryPerformanceCounter clock. A screen that did not change is drawn again from the last picture. A slot that is late, because the thread was not scheduled in time or the encoder held all frames of the pool, is not given up: it is filled as soon as there is a frame, with the newest picture and the pointer where it was when the slot was due. When more than a tenth of a second is missing, every other slot gets a frame and the one before it stays for two; an encoder that is too slow for good gets fewer still. The trace counts the slots without a frame of their own and names the times when the encoder was busy.
- **Audio on the same clock.** WASAPI loopback (system sound) and the microphone are captured as 48 kHz stereo float, which Windows converts to from the device format (`AUTOCONVERTPCM`). Every packet carries its QueryPerformanceCounter time; a mixer places it on a timeline at that time. Packets within 20 ms of where the previous one ended are taken as following on, so jitter makes no clicks; silence (loopback sends nothing while nothing plays) and gaps are filled with zeros; sound for a time already written is dropped. So sound cannot drift away from the picture: it is re-placed at its true time whenever it is more than 20 ms off. The mix is encoded as AAC. A device that disappears mid-recording is reopened as the new default device. Picking other speakers or plugging in headphones does not move a stream that was opened on a device (Microsoft's *Stream routing*: apps using WASAPI directly route streams themselves), so the default device's id is checked about once a second and the stream is opened again on the new one; up to a second of sound can be missing at the switch.
- **Every selection of the overlay can be recorded.** Choosing what to record is the screenshot overlay itself, with every way of selecting (region, part of an app, window, monitor with or without the taskbar, all monitors); only the action at the end differs. A capture item covers one monitor, so an area across monitors is captured on each of them and the parts are copied side by side into one texture; corners that no monitor shows stay black.
- **Set up where the area is chosen.** Once an area is selected, a bar next to it shows what goes into the video (computer sound, microphone, pointer, click ring, click sound, countdown, frame rate, format), as icons of one size, each with a key. What an icon does and what is chosen is said in its tooltip, which appears at once and changes with every click; the seconds, the frame rate and GIF also stand inside their icons, so the bar can be read without pointing at it. The choices are kept in the settings, and sent to the recorder with the area. The recorder opens the sound devices of the last recording in advance and reopens them only if the choice changed.
- **A countdown that hides the preparation.** The countdown starts when the area is chosen, so the encoder and the capture open while it runs, and the first frame comes when it ends. It is drawn by a click-through window that is left out of captures and closes 0.1 s before the end.
- **The bar while recording is the bar before it, continued.** Same place, same height, icons of the same size with their words in tooltips, so nothing jumps or changes its look when recording begins. It lies over what is being recorded or next to it, so it has a handle of six dots that says that it can be dragged; to Windows everything but the buttons is a title bar. Dropped beyond an edge or on the taskbar it comes back, because it is needed again to stop. It comes where the record button was, so presses are ignored for its first 0.5 s: a double-click there would cancel the recording.
- **Pausing cuts time out.** The clock (`clock.rs`) gives every moment its place in the video, without the pauses. The frame slots and the sound both use it, so they stay together; sound that arrives for a paused moment is dropped. The capture goes on during a pause, so that the first picture after it is a new one. Nothing is written meanwhile, and the file needs no editing afterwards.
- **Click sounds are made, not recorded.** The sound thread looks at the mouse buttons every 10 ms (`GetAsyncKeyState`, no hook) and mixes in a short synthesized click for clicks inside the area that are not on SnapLite's own windows. It works without any sound device.
- **Click rings are drawn into the frames.** The thread that follows the pointer also looks at the buttons, every 4 ms. A ring grows and fades for 0.45 s at the place of the click, drawn on the GPU over the pointer and as late as the pointer (83 ms), so the two stay together. Its 24 steps are textures made once at the start.
- **GIF is written while recording too.** SnapLite has a writer of its own (`gif.rs`), because how large such a file gets depends on choices that the encoders of Windows leave to the app. For every frame, only the smallest rectangle that changed is stored, and pixels in it that did not change are transparent, which packs best. Each part has its own 255 colours: the exact ones when there are no more than that, else the best ones by median cut. A frame without changes only makes the one before it stay longer. It records 15 frames per second at the size of the area, reduced to Full HD at most. Every part is flushed when it is complete, so a recording that is cut short still plays.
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
- **How long a frame stays is put right at the end.** The fragments have only the lengths of their frames, not their times. When slots got no frame, a hardware encoder and Media Foundation got the length before the hole right in some places and wrong in others (`SendStreamTick` does not help), and everything after a wrong one played too early: a recording of 6.9 s lost 0.8 s of picture that way, and the sound came late from then on. `mp4_lengths.rs` writes the length of every frame into the finished file. It has nothing to do when no slot was left out. With frames in memory Media Foundation repeats a frame instead, so nothing has to be done.
- **Bounded memory.** Pools have a fixed size (6 frames, a 4 s audio timeline). The sink writer does not block (`MF_SINK_WRITER_DISABLE_THROTTLING`), so a slow encoder cannot stall the capture; instead an empty pool means that the next frame waits, never more memory.
- **What ends a recording properly:** the stop button, the shortcut, the tray menu, exiting SnapLite (it waits up to 10 s for the file), signing out or shutting down (`WM_ENDSESSION`: the recorder answers only once the file is complete), a display change or an unplugged monitor, less than 200 MB free on the disk (checked every 2 s, so the end of the file can still be written), or the tray app being killed (the recorder notices at once). In each case the writer is finalized and the user is told why it stopped. An error after frames were written also finishes the file and says where it is.
- **Fragmented MP4, the trade-off.** A file whose recorder was killed has every complete fragment but no total duration; players that read fragmented MP4 (Windows Media Player and Films & TV, VLC, browsers) play it, while some older editors import only plain MP4 or cannot seek in it. Re-saving it with any editor fixes that. A recording that ends normally has its duration and seeks normally.
- **No index at the end of the file.** What Media Foundation writes there is taken out again, because Windows itself misreads it: Media Foundation in build 26100 (11 24H2, Server 2025) takes the time of a frame in the index for that of the whole fragment, and pictures came up to a quarter of a second after their sound. Without it, players go through the fragments and everything is in its place.
- **Pictures often enough.** Windows.Graphics.Capture hands over a new picture at most every 16 ms by default, which left about 36 frames a second of 60. SnapLite asks for a third of a frame. Without any wait, on a screen with 120 Hz or more, the pool would be full too early and the newer pictures dropped. A picture that comes a little before its slot is waited for.
- **A recording that ended by itself is told in a dialog when Windows holds notifications back**, as it does during a game or a presentation: otherwise the user would think that it still goes on. The dialog does not take the keyboard. Focus Assist and Do Not Disturb are not told to programs, so it cannot come then.

## Long screenshots and updates

How two looks at the screen are joined: each row is reduced to the brightness of 64 parts. Parts that changed and that differ from the one above them are looked for at every distance. Rows that did not change at the top and the bottom are headers and footers. The new look takes over in the middle of what both show, which leaves out what floats at the edges. When nothing fits, the picture stays as it is and the bar asks the user to scroll back.

How an update works: the `curl` that every system has asks GitHub for the latest release and loads the file, so the program needs no code for networks. The file has to have the SHA-256 that GitHub gives. On macOS the signature of the new app has to name the same developer, and Apple must have checked it. The exe for Windows and the files for Linux are not signed: whoever took over the account on GitHub could offer another one there. The program that runs is moved aside, the new one takes its place and is started with `--after` and the number of the old process; it waits for that to end and deletes the old one. When anything fails before that, everything is put back. `tools/try-update.py` offers a made-up release to a build for debugging. The names of the files in a release are part of this now: a release that names them differently cannot be loaded by older versions.

On Windows a whole update was tried with `tools/try-update.py`, from a 2.0.0 for debugging to a 2.0.1, with `settings.ini` beside the exe: it works, also when the exe has another name. While a video is recorded the button says that SnapLite is busy and changes nothing; after the video, the next click updates. A file that was changed and a server that does not answer leave the old program as it was, and write why into `error.log`. A folder that cannot be written is found before anything is loaded, and the button offers the release to download by hand. No `.old` or `.new` file stays behind.

On a Mac the same was tried, also with an app signed by nobody and without a network: the app was replaced only when everything was right.

## Windows

| Decision | Reason |
|---|---|
| Capture with GDI `BitBlt` instead of DXGI | Measured at 5120×2626 over Remote Desktop: DXGI 79–121 ms, GDI 101–149 ms. DXGI kept 127 MB of memory after being released, GDI kept 4 MB. |
| No parallel capture in strips | Only about 14% faster (154 → 132 ms), and the strips can be out of step when the screen is moving. |
| Catch plain `PrtSc` with a keyboard hook, use `RegisterHotKey` for everything else | Windows 11 opens Snipping Tool even when an app has registered `PrtSc` successfully (tested on build 26300). The hook runs only while the shortcut is plain `PrtSc`. |
| Find the parts of an app with UI Automation, on a background thread | Child windows alone are not enough: browsers and Electron apps draw everything in one window. The first answer takes 10–60 ms, later ones under 1 ms because the elements are kept. A hanging app cannot block the overlay. |
| Follow every layer under the mouse, and ask again during the first 2.5 seconds | Chromium windows have an empty layer on top of the real content, and build their element list only after the first question. |
| Without the taskbar means the monitor's work area | Windows reports it exactly for every taskbar size and position. |
| The command for the full screen captures one monitor: with several, the one that is clicked | All of them in one picture is rarely wanted, and has black bars where they differ in size. Ctrl+A twice in the overlay still selects it. With one monitor there is nothing to choose, so the picture is taken at once. |
| A picture that is copied or saved can be heard, on by default | The full screen is captured without anything to see, and a system may swallow notifications. The switch is in the settings. macOS plays its own sound, Linux the one of the desktop, Windows one that SnapLite makes. GNOME on Wayland plays one itself whenever an app takes a picture of the screen, so also when the overlay opens. The switch cannot silence that one, and SnapLite adds none to it for the full screen of a single monitor. |
| Where macOS shows no notifications of SnapLite, it shows its own message about a saved file | Otherwise somebody who once refused them would never learn that the picture was saved. |
| Same window class `SnapLite.Main`, title and mutex as 1.6.1 | Only one of the two runs at a time, and 2.0.0 offers to replace a running 1.6.1. |

- **Programs for typing Vietnamese replace keys.** UniKey, set to Telex, takes away the `R` after an `A` and sends a backspace and an `ả` instead, and OpenKey does the same on a Mac. While nothing is typed, `vietnamese.rs` finds the key behind what came at once.
- **The shortcut on the desktop and the entry for starting with Windows follow the program that runs:** a newer version that the browser saved as `SnapLite (1).exe` is the one that starts with Windows from then on. Only a portable copy, with `settings.ini` next to it, such as the one that the test runs, leaves those of another program alone while that is still there.
- **The overlay closes the Start menu, the search and the panels of the taskbar when it opens.** They keep the keyboard, and no window comes to the front meanwhile; once, a whole run of the test had overlays that `Esc` did not close. They are in the picture already. It asks for the keyboard again twice a second and at a click while it shows, and the trace says which window has it.

### Capture API, measured

1920×1080 area of a test window on a 5120×2626 Remote Desktop session (Windows 11 build 26300, i7-9850H, Intel UHD 630 + Quadro T2000), 90 frames, time until the pixels are in CPU memory:

| API | Per frame | CPU at 30 fps | Notes |
|---|---|---|---|
| GDI `BitBlt` | 64 ms average, 80 ms p95 | 24% of a core | Too slow for 30 fps here. |
| DXGI Desktop Duplication | – | – | `AcquireNextFrame` returns `DXGI_ERROR_ACCESS_LOST` every time, even right after `DuplicateOutput`. Also leaves out the mouse pointer. |
| Windows.Graphics.Capture | 5.3 ms average, 12 ms p95 | 8–11% of a core | Includes reading back to the CPU, which the hardware path does not need. Honours `WDA_EXCLUDEFROMCAPTURE` (the recording bar stays out of the video) and draws the pointer. The yellow border can be turned off on this build. |

Windows.Graphics.Capture is used. Preparing it took 1.9–2.4 s, mostly creating the Direct3D device (1.3 s) over Remote Desktop, which is why the recorder starts while the overlay is open. In one process, Direct3D and the capture kept 23 MB of private memory after everything was released (15.5 → 71 → 39 MB); the separate process makes that irrelevant. The 127 MB that DXGI kept in the 1.0.0 measurement could not be measured again because duplication no longer works in this session.

### Recording, measured

With versions 1.2.0 to 1.6.1, unless a row says otherwise: the recorder process with the NVIDIA hardware encoder, frames on the GPU, 1920×1080 area of an animated test window on the same Remote Desktop session. CPU and memory are of the recorder process, sampled every second.

| Item | Target | Measured |
|---|---|---|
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

Tried and not kept, measured the same way: a capture pool of one picture instead of two left memory where it was (161–188 MB both ways).

Endings checked with 1.6.1, each file read back with Media Foundation. The end-to-end test tries most of them again on every system:

| Ending | Result |
|---|---|
| Stop | Complete file, duration written |
| Stop after a pause of 3 s | The pictures before and after the pause follow each other directly; clicks are heard where they were made, those during the pause are not |
| Discard, answered with *Discard the video* | No file |
| Discard, answered with *Resume* after about 2 s | Complete file without those 2 s, the dialog and its sound |
| Recorder killed after 8 s | 225 frames (7.5 s) and the sound up to there play; no total duration |
| Tray app gone | The recorder stopped by itself; complete file |
| Display change (`WM_DISPLAYCHANGE` sent to the recorder) | Stopped, reported as such; complete file |
| Shutdown (`WM_QUERYENDSESSION`, `WM_ENDSESSION`, then the process killed at once, as Windows does) | `WM_ENDSESSION` returned after 0.66 s; complete file |
| Disk full, a real resolution change or unplugged monitor, exiting from the tray menu | Not tried in that round; they end the recording in the same way. |

## macOS

For macOS 15 or later on Apple silicon. It started from the layer for Linux, which uses more of what is shared.

### Decisions

| Decision | Reason |
|---|---|
| **One overlay, one panel per display.** All of them show parts of the same `Overlay` and forward to it | With separate Spaces for displays, which is the default, a window is shown on one display only |
| **One space of pixels for all displays**, made by SnapLite: the main display at 0,0, each other one at the edge where it touches in points, as large as its own pixels. A pure function with tests | macOS counts in points, and displays differ in pixels per point; the core counts in pixels. Every `Rect` that leaves `screen.rs` is in this space, also the area sent to the recorder |
| **Pictures in sRGB**: ask ScreenCaptureKit for it and give every window that colour space | The colours of the tools and the colour that `C` copies mean the same as on the other systems. Very bright colours of the display are cut off |
| **Overlay as a panel that does not activate the app** (`NonactivatingPanel`, `canBecomeKeyWindow`), at the level of a screen saver, in all Spaces and beside full-screen apps | The app in front keeps its focus, and its open menus stay in the picture |
| **Views painted into two or three `IOSurface`s of their own** (`frames.rs`), which are the contents of their layers. Not in `drawRect`, as it was at first | macOS keeps every part that was drawn there: an overlay took 1.2 GB after a second of dragging, and 630 MB were still held after it had closed. Now 218 MB, and 31 MB afterwards |
| **Settings and start window painted by SnapLite**, not AppKit controls | They exist since Linux, look the same everywhere and are tested |
| **Menu of the system** with the icons of SnapLite as templates | It is what every Mac app has, and it needs no code for looks |
| **A click on the icon opens the menu.** While recording it stops, and a right click opens the menu | The first is the habit on a Mac, the second is what the other systems do |
| **Shortcuts: `⇧⌘2` area, `⇧⌘1` screen, `⌃⇧⌘2` record, `⌃⇧⌘1` pause** | Macs have no `PrtSc`. The system has 3 to 6 with these keys, not 1 and 2. As on Windows, `Ctrl` more turns the picture into a video |
| **`settings.ini` keeps its names**: `Win` is `⌘`, `Alt` is `⌥` | One format. Only what is shown changes |
| **Video by `VTCompressionSession`, sound by `AudioConverter`, file by the shared `Mp4Writer`**, not `AVAssetWriter` | What was recorded still plays when the recorder is killed. Apple [names QuickTime files for that](https://developer.apple.com/documentation/avfoundation/avassetwriter/moviefragmentinterval) and does not say it of MP4; and [the class that takes pictures there](https://developer.apple.com/documentation/avfoundation/avassetwriterinputpixelbufferadaptor) is deprecated in macOS 27 |
| **`SCStream` puts the newest picture aside, and `session.rs` takes it at every slot of the frame rate**, as with PipeWire on Linux | macOS sends a picture only when something changed. The clock, pauses and missed slots are solved and tested that way |
| **The pointer, rings, click sounds and the time come from SnapLite.** ScreenCaptureKit leaves the pointer out, and draws it only when macOS does not say what it looks like | ScreenCaptureKit draws the pointer when the display is refreshed. From a display of 120 Hz, at 60 fps and with a mouse that tells its place 125 times a second, its steps in the video were uneven, and every move of the mouse alone made a new picture of the whole area (see *Recording, measured*). As on Windows, the place is read every 4 ms on a thread of its own, and the pointer is painted into each frame where it was at the moment of that frame. Rings are painted under it. Only what was painted is painted again on a picture of SnapLite's own, never the whole picture |
| **Videos of an area on two displays show the one with more of it** | A stream has one display |

### What bites

**Permissions and signature**

- **Which app asks** is decided by who started the process. Start the app with `open`, also from a script or from an assistant, or the permission goes to the terminal.
- **Screen Recording works only after a restart of the app.** macOS offers it itself; the start window has to say it too.
- **macOS asks again from time to time** whether the app may go on seeing the screen, [about once a month](https://9to5mac.com/2024/08/14/macos-sequoia-screen-recording-prompt-monthly/). The way out is [an entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.persistent-content-capture) that Apple gives to apps for remote desktops only.
- **The microphone** needs `NSMicrophoneUsageDescription` in `Info.plist`, or the app is ended, and with the hardened runtime also the entitlement `com.apple.security.device.audio-input`.
- **`UNUserNotificationCenter` throws without a bundle.** Tests and `--version` run without one: look at the identifier of the main bundle first.
- To see the first start again: `tccutil reset ScreenCapture io.github.nhutruong-struct.SnapLite`.

**Windows and input**

- `NSWindowSharingNone` [hides nothing any more](https://developer.apple.com/documentation/appkit/nswindow/sharingtype-swift.enum/none). The bar is left out of videos by the filter of the stream.
- `cursorUpdate` is not sent to tracking areas with `activeAlways`. Set the pointer when the mouse moves.
- While dragging, events go to the panel where the button went down. Take the place of the mouse from `NSEvent.mouseLocation` and find the display.
- Points begin at the bottom left in AppKit, but at the top left in CoreGraphics, ScreenCaptureKit and Accessibility. Turn them around in one place only.
- `⌘` with a letter arrives in `performKeyEquivalent:` first. Without a menu for Edit, `⌘C`, `⌘V`, `⌘A` and `⌘Z` do nothing unless the view takes them there.
- **Letters are shortcuts while nothing is typed.** Then keep them away from the input method, or Telex and Japanese swallow them. While typing, everything goes through `interpretKeyEvents:`.
- Tools such as OpenKey and EVKey correct a word by sending backspaces and then a key event that carries a text of its own. Take the text of such an event, never the letter of its key code.
- Letters for shortcuts come from `charactersIgnoringModifiers`; if that is not a Latin letter, from the key code.
- **The menu of the icon sends its choice only once it has faded out**, 231 to 239 ms after the click on macOS 27 (14 captures, from the log of the system), and `menuDidClose:` comes only then too. While it is open it keeps the events to itself: a local event monitor hears nothing. So `tray.rs` looks at `NSEvent.pressedMouseButtons` every 10 ms while the menu is open, and remembers the entry under the mouse while the button is held, as the menu lets go of it on release. On release over an entry that captures it calls `cancelTrackingWithoutAnimation` and begins at once. The picture leaves the windows of the menu, which are SnapLite's own, out (`screen::prepare_without`, made when the mouse first comes to such an entry). Open the overlay only on the next turn of the loop, never inside the action of the menu: AppKit then gives the keys back to the window that had them, and Escape no longer reaches the overlay.
- **Asking for Accessibility shows nothing** once SnapLite is in the list or the user said no: `AXIsProcessTrustedWithOptions` with the prompt is dropped (`phase=recentlyDenied` in the log of `universalAccessAuthWarn`). Since macOS 27.3 it is dropped even the first time (`phase=notEntitled`, then SnapLite lands in `axAuthWarnRecentlyDeniedApplications` of `com.apple.universalaccess`, which `tccutil reset` leaves alone), and SnapLite no longer appears in the list by itself: the page is now called System & App Protection Override, and the user adds SnapLite with +, then picks the whole Mac or some apps. `AXIsProcessTrusted` says yes as soon as one app is allowed; `regions::are_allowed` asks with `kAXTrustedCheckOptionTargetBundleIdentifier` set to `kAXTrustedCheckTargetAllApplications` (27.3 and later, looked up with `dlsym`), which is also the only way left that may still bring up the dialog of macOS. It does not once the user chose some apps (`srcReason=enrolledPerTarget`). So always open the page (the anchor `Privacy_Accessibility` still leads there on 27.3), and say what to do there: click SnapLite and turn on "Control Your Entire Mac and All Apps", or add it with + and choose "Override System Protections". The page called Accessibility is another one since then, only for screen readers and the like. macOS posts `com.apple.accessibility.api` when the list changes; `app.rs` asks again 500 ms later and updates the start window, and the menu asks each time it opens. Checked on 27.3: the new answer came 0.6 s after a change, without a restart.

**Pictures and videos**

- `now()` has to be `clock_gettime_nsec_np(CLOCK_UPTIME_RAW)`. It is the clock of the times that ScreenCaptureKit gives; `CLOCK_MONOTONIC` also counts sleep.
- Rows of an `IOSurface` or `CVPixelBuffer` are longer than the picture is wide. Use its bytes per row.
- `SCStreamErrorCode.UserStopped` means that the user pressed Stop in the menu bar of the system. Save the video as usual; it is no error.
- Do not raise `queueDepth` above 8, and give pictures back quickly: a stream without free ones stands still.
- What `Mp4Writer::describe` wants: for H.264 the content of `avcC`, which is among the extensions of the format description of the first encoded frame; for AAC two bytes, `11 90` for the usual profile with 48 kHz and two channels. The cookie of `AudioConverter` is not that, but a box around it.
- While another program records the screen, as the recorder of macOS does, the hardware encoder gives SnapLite nothing back, or a picture a second, until that program ends. So what it gives back is kept out of the file until it has done 8 pictures, or all it got within a second. When it has been full for half a second before that, the encoder on the processor takes over and begins anew from the first picture; it keeps some 15 pictures inside, so it needs copies. Later in a file that is impossible, so the recording ends after 5 seconds and says why. Never wait for `CompleteFrames` without a limit. Test: `other_recorder`.
- The encoder for AAC puts silence in front, about 44 ms. Leave it out, or the sound comes late. Test: a click with ring and click sound, looked at frame by frame.
- Sound of the computer comes with one buffer per channel, the mixer wants them interleaved. The microphone may have another rate or one channel only.
- Pictures from a Retina display need their resolution in the file (`pHYs`, 144 dpi) and on the clipboard, or other apps show them twice as large.

**What the test and the recorder taught**

- macOS refuses `activate` to an app in the menu bar: the settings came to the front without the keyboard.
- `runModal` puts dialogs on a level of its own, behind the overlay, such as the one for where to save.
- While a message waits for an answer, a shortcut must not open an overlay: it would do nothing.
- **Frames by the time of the display.** ScreenCaptureKit delivers a picture up to 9 ms after the display showed it, unevenly. The video is therefore made 20 ms late, and each frame takes the picture that was on the display at its moment. The first moment is put between two refreshes; otherwise movement stutters by chance.
- Asked for exactly as many pictures as the video has, ScreenCaptureKit leaves some out. It is asked for 120 a second.
- The list of sound buffers has to have exactly the size that macOS names; more room is an error (-12737).
- Without the marks of BT.709 on every picture, VideoToolbox converts the colours, and players on other systems show them too dark.
- On a display with 120 Hz an even movement of 60 pictures a second is still not always even in the video: up to a third of the frames of one recording at 60 fps showed the picture before or after. At 60 Hz it is even. The pointer is not affected since SnapLite paints it.
- **What the pointer looks like** comes from `NSCursor.currentSystem`, which is deprecated and, says Apple, will always be nil in a later version. Then ScreenCaptureKit draws the pointer again. It costs about 0.3 ms, with pictures in four sizes, so it is asked every 25 ms while the mouse moves and every 100 ms otherwise. The size made larger in Accessibility is `mouseDriverCursorSize` of `com.apple.universalaccess`.
- **macOS hides the pointer while typing**, and does not tell other apps. SnapLite hides it after a key that writes until the mouse moves or a button is pressed, by `CGEventSourceSecondsSinceLastEventType`, which needs no permission. Shortcuts with Command or Control, arrows, Esc and the like leave it, and so does the key that began the recording.
- **The hardware encoder has steps of quality**: from 0.717 to 0.73 it writes the same file, at 0.715 text has 1 dB less. With `DataRateLimits` it gives up the quality as a whole, so text was blurred even below the limit. With `AllowFrameReordering` the files were larger, and `Mp4Writer` writes no `ctts`.

Browsers made from Chromium tell about the inside of a page only 2.5 s after the first question of every capture, because they are asked with `AXEnhancedUserInterface`, which is taken back when the overlay closes. Not tried: Safari and Firefox.

### Recording, measured

On an M1 Pro with macOS 27.3, without capturing the screen: what is recorded is made by the program (`recording/bench.rs`, run with `cargo test --release -p snaplite bench -- --ignored --nocapture --test-threads 1`).

**Pointer.** A hand moves at 1.5 px/ms. The mouse tells its places 1 ms late (±0.5 ms) and they are read every 4 to 5.5 ms; the video has 60 fps. The numbers are how much the steps of the pointer from frame to frame differ from their mean (the largest and smallest step against the mean in brackets). For ScreenCaptureKit the pointer is where the mouse was at the last refresh of a 120 Hz display before the frame (test `places_of_a_local_mouse_become_even_steps_at_60_frames_a_second`).

| Mouse tells its place | ScreenCaptureKit (before) | SnapLite (now) |
|---|---|---|
| 1000 times a second | 3.2% (1.12) | 0.8% (1.03, 0.97) |
| 125 times a second | 7.5% (1.48) | 4.3% (1.12, 0.88) |
| 90 times a second | 33.2% (1.40) | 3.2% (1.10, 0.90) |
| 60 times a second | 1.8% (1.08) | 5.1% (1.11, 0.89) |

When, as measured once, a third of the frames take the picture of the refresh before or after, the steps of the pointer of ScreenCaptureKit differ by 25–46%, and some are 0: it stands still. The pointer is at the mean of its way over 32 ms, 4 ms ahead of the last place heard of, so it is 20 ms behind the mouse, as late as the pictures. Of the lengths tried, these gave the most even steps; 100 ms, as on Windows, would put it 83 ms behind.

A real recording of 2000×1280 at 60 fps on a display of 60 Hz, with a pointer that goes round at 1.5 px/ms and tells its place 125 times a second, for 12 s: the steps differ from those around them by 37% in 2.0.1 and by 7% now. The file has 193 KB before and 120 KB now, and the recorder takes 9% of a core before and 20% now. Its memory stays the same all the time.

**Work for each frame**, 3024×1964 at 60 fps for 10 s, a pointer of 48×72 px. Share of one core; "service" is `VTEncoderXPCService`.

| | Slots skipped | Painting a frame | Recording thread | Process | Service |
|---|---|---|---|---|---|
| Pointer of ScreenCaptureKit, a new picture every 3rd frame (before) | 0–10 of 600 | 0.01 ms | 0.7–0.8% | 4.5–4.7% | 2.3–2.4% |
| Pointer painted on a copy of the whole picture | 0–3 | 1.2–2.6 ms | 6.1–8.6% | 9.7–12.6% | – |
| Pointer painted, only what changed painted again (now) | 0 | 0.47–0.66 ms | 3.2–3.7% | 7.3–8.3% | 2.1–2.7% |
| Still screen, the pointer moving (now) | 0–1 | 0.07–0.10 ms | 0.9–1.0% | 4.2–4.8% | – |
| Still screen, no pointer (now): only the first frame encoded | – | – | – | 0.4% | 0.2% |

A frame that would be the same as the one before is not encoded: that one stays longer, but every second gets one of its own, and the last one is written at the end. When ScreenCaptureKit draws the pointer, every move of the mouse is a change for it, so it sends a new picture of the whole area, up to 120 a second (not measured here); now a moving pointer alone makes no new picture.

### Size of videos, measured

1080p at 30 fps by the hardware encoder, quality 0.72, each frame compared with what was given, as in *Sharpness, measured*: brightness in dB, SSIM of 8×8 blocks. The scenes are those of Windows: text still, scrolling 16 px a frame and replaced by a dark page (4 s), a photo panning 4 px a frame with grain (3 s), a still screen (4 s).

| Scene | Key frame every 2 s (before) | Every 5 s (now) | Signal to noise, before → now | Worst frame | SSIM |
|---|---|---|---|---|---|
| Text | 2237 KB, 4.58 Mbit/s | 1690 KB, 3.46 Mbit/s (−24%) | 43.94 → 43.83 | 41.58 → 41.58 | 0.9985 → 0.9984 |
| Photo | 9374 KB, 25.6 Mbit/s | 9304 KB, 25.4 Mbit/s (−1%) | 38.98 → 38.97 | 38.88 → 38.88 | 0.8895 → 0.8892 |
| Still screen | 1112 KB, 2.28 Mbit/s | 562 KB, 1.15 Mbit/s (−49%) | 44.50 → 44.51 | 43.09 → 43.09 | 0.9987 → 0.9987 |

A key frame of text at 1080p has about 550 KB, a frame that changed nothing about 190 bytes. A key frame every 10 s made the same files as every 5 s in these scenes; 5 s keeps seeking quick. The pieces of the file are a second long whatever the key frames, so a killed recorder still leaves all but the last second.

Tried and not kept, text / photo / still screen:

| Setting | Text | Photo | Still | Why not |
|---|---|---|---|---|
| Quality 0.70 to 0.715 | 1588 KB, 42.83 dB | 5983 KB, 38.40 dB | 532 KB, 43.50 dB | 1 dB less on text |
| Quality 0.68 | 1991 KB, 41.92 dB | 3809 KB, 38.16 dB | – | 2 dB less on text |
| Quality 0.75 | 2359 KB, 44.90 dB | 12913 KB | – | 39% larger photo for 1 dB |
| Quality 0.80 | 2739 KB, 47.55 dB | 24700 KB | – | |
| B-frames (`AllowFrameReordering`) | 2889 KB | 9508 KB | 1689 KB | larger, and needs `ctts` |
| A limit of bytes each second (`DataRateLimits`), the higher of two tried | 2127 KB, worst 36.21 dB | 3042 KB, 38.07 dB | – | text blurred after a page changed |

Linux asks its H.264 encoders for a key frame every 5 s as well. Windows keeps its encoder as it was: there Media Foundation cuts the pieces of the file, and a piece may wait for a key frame; that could not be tried here. GIFs stay as they were: one changed rectangle per frame and colour tables as small as its colours. Two rectangles for two distant changes made a frame 6 times smaller (333 against 1971 bytes), but browsers show a frame of several pictures at 100 ms.

## Linux

Windows of SnapLite are X11 windows on every desktop, through XWayland on Wayland.

| Part | How | Why |
|---|---|---|
| Windows | Own ones through X11 (`x11rb`); on Wayland through XWayland | One way for all desktops. On Wayland the overlay is a full-screen window that the desktop manages, which GNOME allows as well as KDE, so layer-shell gains nothing. Pins, the recording bar and the countdown can be put where they belong only through X11 |
| Text | Pango and Cairo of the desktop, loaded when the app starts | Already there on every desktop, with its fonts and its rules for missing letters; no text code in the app |
| Settings and start window | Drawn by SnapLite (`settings_view.rs`), from the same layout as on Windows (`settings_layout.rs`) | |
| D-Bus | An own small client | The usual crate for it brings an async runtime |
| Pictures of the screen | X11: from the X server. KDE: from KWin at once, if the `.desktop` file is installed. Otherwise: the portal | KWin does not ask, does not put the mouse pointer in, and is faster |
| Windows of other apps | X11: from the window manager. KDE on Wayland: a small script inside KWin tells once for each capture, in 4 ms | GNOME tells nobody |
| Parts of an app | AT-SPI, on the bus that desktops have for screen readers (`linux/regions.rs`); how they are searched is the same as on Windows (`regions.rs`) | |
| Shortcuts | X11: grabbed. KDE: `kglobalaccel`. GNOME before 48: its own list of shortcuts, after a click of the user. Others: the portal. Nobody helps: the user binds `snaplite --capture` | The portal exists only on newer desktops, and KDE's own way needs no question |
| Typing | IBus and Fcitx through the portal of IBus. What is being typed is shown in the text and stays when the user goes elsewhere | |
| Recorder | A second process, as on Windows. X11: pictures from the X server; Wayland: ScreenCast portal and PipeWire. GStreamer only encodes | |
| MP4 | Written by SnapLite (`recording/mp4.rs` in the core), in pieces of a second | GStreamer's writer leaves nothing that can be played when the recorder is killed. Now all but the last second is there |
| Encoder | The first of NVIDIA, VA-API, x264 and OpenH264 that really encodes a frame; without any, VP8 in a WebM file | |

What desktops do that SnapLite has to live with:

- GNOME 46: its portal crashes whenever an app withdraws a question about sharing the screen, for example because the user cancelled with a shortcut. GNOME starts it again, and asks once more at the next picture whether SnapLite may have it.
- GNOME shows the overlay only after the user has left its overview of all windows. The picture is the one from the moment of the key press.
- A picture from the portal of KDE always has the mouse pointer in it. SnapLite gets pictures that way only when its `.desktop` file is not installed.
- Toolkits tell different things about places. GTK 4 does not know where it is on the screen; Qt 5 is wrong about places inside the window, even about sizes; GTK 3 counts its own shadow. With the desktop enlarged, all of them count in units of their own. So the size of the window decides what an answer means (`Place` in `linux/regions.rs`).
- Qt tells about parts at any time on X11, but on Wayland only while accessibility is on. Chrome 148 tells about nothing but its window even then; only when it is started with `--force-renderer-accessibility` as well, it tells about the page.
- KDE on Wayland passes on what an X11 program copies only while one of them has the keyboard. After a shortcut that saves the whole screen, SnapLite opens a window of one invisible pixel for a moment.
- GNOME puts a new window that does not have the keyboard under the one that has it, even one that stays on top, such as a pin; it ignores a request for the keyboard made before the window shows; and it gives no keyboard to a new window that a window on top covers. SnapLite raises its windows and asks for the keyboard once they show, and brings the dialogs of the portal forward.
- GNOME on Wayland forgets what a window asked about its place while it was hidden: the overlay asks again to fill the screen before it shows again after the dialog for saving, and to span all monitors only once it is shown. Before, it came back as a window in the free part of the screen, or on one monitor only.
- GNOME on Wayland opens the dialogs of its portal behind windows that stay on top, such as pins, and then without the keyboard. The shortcut for capturing withdraws the dialog for saving and goes back to the overlay, instead of seeming to do nothing.
- GNOME on Wayland kept the keyboard from the overlay that "Try it" in the start window opened, for the time of that click was older than the overlay. The overlay now asks for it with the time of the screen, as after a click on the icon.
- GNOME on Wayland keeps Files, opened after a recording, behind a window that stays on top, such as a pin, and SnapLite cannot bring it forward there as it does on X11. Over any other window Files comes to the front by itself.
- GNOME's pictures never have the mouse pointer, so SnapLite does not offer it for pictures there; what was chosen is kept for the other desktops.

## Numbers

A change must not make these worse. CI fails when the program gets larger than 2,400,000 bytes on Windows, 5 MB on macOS or 6 MB on Linux.

### Windows

Measured on 2026-12-24 on a 3840×1906 screen over Remote Desktop, unless a row says otherwise. Recordings: 640×360 points made into 1080p at 30 fps with the sound of the computer, 8 s each, the two versions in turns.

| | 1.6.1 | 2.0.0 |
|---|---|---|
| Exe | 2,387,456 bytes | 1,310,208 bytes as released |
| Private memory while waiting, after start at login | 3.56–3.58 MB | 1.80–1.82 MB |
| … after the start window was shown | – | 2.35 MB |
| … after running for 8.6 hours, on 2026-12-25 | – | 4.89 MB |
| CPU while waiting | 0 ms over 3 s (1.5.0) | 0 ms over 20 s |
| Private memory of the recorder | 209–212 MB, most of it the driver of the encoder | 204–207 MB |
| Processor cycles of the recorder, five rounds | 167–191 million a second, median 189 | 178–223 million a second, median 191 |
| Its share of a core as Windows samples it, seven rounds | 3.1–8.0%, median 5.3% | 6.1–10.4%, median 7.6% |
| Frames dropped | 0 | 0 |

The cycles are the better measure: Windows samples the share of a core at its clock ticks, which misses short work. Most of them go to threads of the encoder's driver; those of SnapLite itself (picture, sound, pointer) took 62 and 65 million a second in one round.

| | 1.6.1 | 2.0.0, before the tray icon and the recorder were in |
|---|---|---|
| First paint of the overlay, without the capture | 32–56 ms, median 35 | 27–41 ms, median 33 |
| Repaint while dragging | 3.2–3.8 ms on average, 18–26 ms at most | 1.8–2.0 ms on average, 14–23 ms at most |
| PNG of windows full of text | 190 ms, 412,956 bytes | 27 ms, 442,431 bytes |
| PNG of a picture | 234 ms, 1,515,469 bytes | 49 ms, 1,101,692 bytes |
| JPG at 90 of the same two | 37 and 49 ms | 68 and 63 ms |

Measured on 2026-12-31 on an Apple silicon Mac, best of 7 in a release build, pictures drawn by CoreText and a system wallpaper. Before and after the palette, the choice of filter and the optimized Huffman tables:

| Picture | PNG before | PNG after | JPG at 90 before | JPG at 90 after |
|---|---|---|---|---|
| Flat interface 1920×1080, 6 colours | 9,444 B, 2.5 ms | 3,608 B, 7.5 ms | 105,859 B, 8.0 ms | 56,605 B, 9.2 ms |
| Text on white 2560×1440, 478 colours | 511,794 B, 16.6 ms | 394,556 B, 16.9 ms | 584,862 B, 16.9 ms | 543,831 B, 23.4 ms |
| Grey text on white 2560×1440 | 512,352 B, 16.5 ms | 208,249 B, 12.8 ms | 578,900 B, 16.7 ms | 532,412 B, 23.0 ms |
| Light text on dark 3840×2160 | 757,081 B, 26.1 ms | 649,467 B, 24.7 ms | 754,625 B, 35.1 ms | 690,814 B, 44.8 ms |
| Text and a photo 2560×1440 | 2,107,662 B, 60.0 ms | the same | 716,937 B, 18.6 ms | 686,428 B, 27.1 ms |
| Photo 3840×2160 | 11,949,511 B, 380 ms | the same | 1,435,980 B, 43.1 ms | 1,413,178 B, 62.7 ms |
| Screen 5120×2880 | 11,536,684 B, 393 ms | the same | 2,235,087 B, 71.8 ms | 2,168,694 B, 100.3 ms |

From the key press to the visible overlay it took 143–196 ms with 1.0.0 at 5120×2626 over Remote Desktop, of which the capture call of Windows takes 126–167 ms.

### macOS

Measured on 2026-12-25 on an Apple silicon Mac with macOS 27.3.1 and two displays, 6864×2160 pixels together.

| | Target | Measured | How |
|---|---|---|---|
| Program | ≤ 5 MB | 1.4 MB | `wc -c` of the release build |
| Memory while waiting | ≤ 20 MB | 13 MB after start at login; 25 to 31 MB once a window or an overlay was open | `footprint SnapLite` |
| CPU while waiting | 0 | 10 ms in 20 s, in which `footprint` stopped it twice | `ps -o time` before and after 20 s |
| Shortcut to overlay | ≤ 150 ms | 96 to 143 ms; 190 ms after 20 s of rest, 211 to 220 ms for the first after the start (2026-12-31, two displays of 4096×2304 and 3024×1964; 2.0.1 took 147 to 299 ms there) | `trace.rs`, "overlay visible" |
| Click in the menu to overlay | ≤ 250 ms | 94 to 169 ms from the release of the button, plus up to 10 ms until it is seen (2026-12-31, 5 captures); 2.0.1: 600 to 730 ms, as it waited for the menu to fade and then 250 ms more | `trace.rs`, "menu: clicked" to "overlay visible"; the log of the system for 2.0.1 |
| Repaint while dragging | ≤ 4 ms | 4.2 to 4.5 ms on average, the first full paints included; 15 ms at most | `trace.rs` |
| Frames lost, 1080p at 30 fps, 30 s | ≤ 1% | 0 of 902 | `trace.rs`, "slots skipped" |
| CPU of the recorder, 1080p30 with sound | – | 2.4 s in 30 s, 8% of a core; 61 MB | `ps -o time` |

The first capture and the repaints miss their targets by a little. Both were measured on two displays with 15 million pixels.

**Capturing.** ScreenCaptureKit takes one display after the other, even when asked for all at once: 38 to 44 ms a display while it is warm, both together 68 to 107 ms. After some 15 s of rest each call costs 80 to 90 ms more, even for 16×16 pixels, and a small capture beforehand does not change that. So `overlay.rs` asks for the display with the mouse first, shows the overlay there, and puts the others in as their pictures come (`screen::capture_first`), 30 to 110 ms later. The first key or click waits for all of them, as it may draw on the picture or save it.

`trace.rs` writes to the file that `SNAPLITE_TRACE` names: `open --env SNAPLITE_TRACE=/tmp/snaplite.txt SnapLite.app`.

### Linux

Measured on 2026-12-25 in a container, without a graphics card.

| | Target | Measured |
|---|---|---|
| Program | ≤ 6 MB | 2,269,208 bytes; `.deb` 0.9 MB |
| Private memory while waiting, after start at login (KDE) | ≤ 15 MB | 1.2 MB, and 1.9 MB of it unchanged from the file |
| CPU while waiting | 0 | 0 ms over 20 s; never woken |
| Frames lost, Full HD at 60 fps by x264 | ≤ 1% | 0 of 421 |

## Working on it

- **Tests:** `cargo test` in `rust/`. From a Mac the other two systems can be checked too, because checking does not link: `cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings`, and the same for `x86_64-unknown-linux-gnu`.
- **CI** (`.github/workflows/rust.yml`) is started by hand, once before a merge. Give every run a name of its own that says what it checks, the number of the pull request first: `gh workflow run rust.yml --ref <branch> -f name="PR 18: faster captures"`. It does not start without one.
- **End-to-end test:** before a release, `cargo run -p snaplite-e2e` on each system. It takes the mouse and the keyboard and tries every feature, see [its README](rust/crates/e2e/README.md). A feature without a scenario fails `cargo test`. CI cannot run it: it needs a desktop that nobody uses.
- **On a Mac always run the `.app`,** with `tools/macos/run.sh`, never `cargo run`: macOS gives permissions to a signed app, and a program started from a terminal asks in the name of the terminal. Sign every build with the same "Apple Development" certificate, or the permissions are lost each time.
- **Packages:** `build.ps1` for Windows, `tools/linux-packages.py`, and `tools/macos-package.py --notarize`. The last one needs a certificate "Developer ID Application" and the credentials for Apple, stored once in the keychain with `xcrun notarytool store-credentials`; they never go into the repository or into logs.
- **After a release:** change `version` and `sha256` in `Casks/snaplite.rb` of [homebrew-tap](https://github.com/nhutruong-struct/homebrew-tap), or Homebrew goes on installing the version before.
- **The names of the files in a release are part of the update:** a release that names them differently cannot be loaded by older versions.
- **`THIRD-PARTY.txt` goes with every release,** inside the Linux packages too. `tools/third-party.py` writes it, and CI fails when it is out of date.
- **Looks:** to compare the interface on Windows between two versions, see `platform/windows/looks.rs`. The pictures of the interface in the demo video are drawn by `intro_video.rs`, a test that is left out of every other run; it has the texts of Windows wherever it runs (`--cfg windows_words`), but the letters of the system that it runs on.
- **Demo video:** `node tools/intro-video/render.mjs`, on macOS or Linux with Rust, Node, ffmpeg, the tools of WebP, and Edge or Chrome. `scene.html` adds the desktop, the mouse and the captions, `sound.mjs` computes the music and the clicks; with `--sound` only the sound is made again.
- **Website:** `node tools/website/build.mjs` writes `docs/`, which is published from `master`.
- **Texts:** those of the app are in `strings.rs`, those of the website in `tools/website/build.mjs`.
- **A fix for 1.6.x,** should one be needed, starts from the tag `v1.6.1`.

## Not included

- **Not included in recording:** choosing the bitrate, a separate track per sound source, following a window that moves, drawing on the video, a webcam picture. Showing pressed keys, because it would also show passwords.
- **Not included:** upload, social sharing, similar image search, printing. Copying text out of a picture, because the recognizer that comes with Windows does not know Vietnamese (`OcrEngine.IsLanguageSupported("vi-VN")` is false on Windows 11 build 26300), and another one would have to be shipped with the app.
- **Not supported so far:** Intel Macs ([macOS 27 runs on none](https://support.apple.com/en-us/127255)) and ARM on Windows and Linux.

## Still open

The certificate "Developer ID Application" runs out on **2027-02-01**. What was signed before stays valid because of its time stamp; the next release for macOS after that day needs a new one.

Not tried yet:

- **Windows:** Windows 10, several monitors, encoders of Intel and AMD with 2.0.0.
- **Linux:** a real computer (all of it ran in a container), the encoders of graphics cards, Plasma 6, GNOME 48 and later, Fedora, Ubuntu 26.04. The `.rpm` was built, never installed. Parts of apps made with Qt 6. Whether a program for packages opens with the file that an update loaded.
- **macOS:** the first start from the downloaded `.dmg` on a Mac that never had SnapLite, Safari and Firefox, and by a person:

  - Retina display alone, with another one beside it, the other one with 1 pixel per point, above and to the left
  - Over a full-screen app, over an open menu, on a second Space
  - Every tool, undo, redo, Copy, Save, Pin, `Esc` at every stage
  - Vietnamese by the Telex of macOS and by OpenKey or EVKey, Japanese; clicking elsewhere in the middle of a word keeps it exactly once
  - Letters as shortcuts while one of these is switched on and nothing is typed
  - Pasting into Notes, Pages, a browser and a chat: right size, right colours
  - Saving into Pictures, and into Desktop, for which macOS asks once
  - Without permission for the screen, and after it was taken away while SnapLite runs
  - The pointer moves evenly, also on a display of 120 Hz, has the right look and size (also when made larger in Accessibility) and is gone while typing; a pin is in the video. The bar, its hint and the question are not
  - Both sounds at once; without permission for the microphone; headphones that come and go. Each of them alone works
  - Sound and picture together at the end of ten minutes too. After 30 s they are, within 15 ms
  - The endings by Stop in the menu bar of the system and by a display that goes away
  - The file plays in QuickTime Player, a browser and on Windows. FFmpeg reads it
  - Start at login, update while it runs, sleep and wake, change of the displays

One GIF of 17 showed a picture that stood still although the screen moved. It was made right after the audio service of Windows had started, and did not happen again.

## Known limitations

These are of the app on Windows, and most of them of all three.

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
- On macOS a pointer that moves by itself, such as the one for waiting, stands still in the video. After a key that writes, the pointer is left out until the mouse moves or a button is pressed, also in apps that keep showing it.
- Click sounds are looked for every 10 ms, click rings every 4 ms; a click shorter than that can be missed. Clicks in a window that runs as administrator may not be seen.
- A GIF has 256 colours at most in each part, so photos and films show bands, and their files are very large.
- A pinned picture is not updated, and it is in later captures and recordings like any other window.
- On Windows 10 before version 2104 Windows draws a yellow frame around the recorded monitor; it cannot be turned off there.
- A long screenshot can be 30,000 pixels high, or less when it is wider than 3,000. What moves by itself, such as a video in the page, may be cut.
- The N editions of Windows need the Media Feature Pack for recording, and recording needs Windows 10 version 1903 or later.

On macOS:

- Browsers made from Chromium need two to three seconds in every capture before the parts of a page light up.
- A video shows one display. For an area on two of them, that is the display with more of it.
- If another app starts to record the screen while SnapLite makes an MP4, macOS may give the video encoder to that app. SnapLite then ends the recording after a few seconds, keeps what it has and says why. If the other app was there first, SnapLite uses the processor instead.
- Tested on one Mac with macOS 27 and two displays. Older versions, and displays with one pixel for each point, have not been tested yet.

On Linux:

- Browsers keep their parts to themselves, so their whole window is selected.
- A video has the size of the area: small ones are not enlarged as on Windows and macOS.
- The bar with the buttons stays beside the area. When that is the full screen, the bar of a recording is hidden: stop with the shortcut or the tray icon. A long screenshot of the full screen ends at its bar.
- GNOME shows tray icons only with an extension, which Ubuntu has.
- On Ubuntu `gstreamer1.0-plugins-ugly` has an encoder for H.264, on Fedora `gstreamer1-plugin-openh264`.
- Wayland needs XWayland, which GNOME and KDE usually come with.
- Tested on Ubuntu 24.04 with X11, KDE Plasma 5.27 and GNOME 46, all on a virtual screen in a container.
