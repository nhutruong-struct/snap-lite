<div align="center">

<img src="docs/icon.svg" width="96" height="96" alt="">

# SnapLite

**Capture, mark up and record your screen on Windows, with one 2.3 MB exe**

English · [Tiếng Việt](README.vi.md)

[![Latest release](https://img.shields.io/github/v/release/nhutruong-struct/snap-lite?label=release&color=0f62a8)](https://github.com/nhutruong-struct/snap-lite/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-14b8a6)](LICENSE)
![Platform: Windows](https://img.shields.io/badge/platform-Windows%20x64-33414b)
![.NET 10 Native AOT](https://img.shields.io/badge/.NET%2010-Native%20AOT-33414b)

[Website](https://nhutruong-struct.github.io/snap-lite/) ·
[Download](https://github.com/nhutruong-struct/snap-lite/releases/latest) ·
[Report a problem](https://github.com/nhutruong-struct/snap-lite/issues) ·
[Design notes](PLAN.md)

<a href="https://nhutruong-struct.github.io/snap-lite/#film"><img src="docs/media/highlights-en.webp" width="860" alt="Parts of an app light up under the mouse, a chart is captured and gets a box, an arrow, a note, numbers and pixelated email addresses, then a picture is pinned and the screen is recorded."></a>

**[Watch the full demo](https://nhutruong-struct.github.io/snap-lite/#film)** (a little over two minutes, every feature)

</div>

SnapLite captures any part of the screen, lets you draw on it, then copies or saves it. It also records the screen to MP4 or GIF. It has the everyday features of Lightshot in a single exe that needs no .NET installation and never sends anything over the network.

## Contents

- [Features](#features)
- [Install](#install)
- [Usage](#usage)
- [Screen recording](#screen-recording)
- [Settings](#settings)
- [Performance](#performance)
- [Good to know](#good-to-know)
- [Build from source](#build-from-source)
- [Contributing](#contributing)
- [License](#license)

## Features

- **Capture what you mean.** A region, part of an app, a whole window, the same area as last time, or the full screen with or without the taskbar. A magnifier shows the exact pixels and their color code.
- **Draw on the picture.** Pen, line, arrow, rectangle, ellipse, highlighter, text, numbered steps and pixelate, with undo and redo.
- **Copy, save or pin.** Copy to the clipboard, save as PNG or JPG, or pin the picture to the screen while you work.
- **Record the screen.** To MP4 at 30 or 60 fps with the sound of the computer and the microphone, or to an animated GIF. With a countdown, pauses, and a ring or a sound for every click.
- **Date and time, if you want them.** In one of six places in every picture, and as a running clock in every video.
- **Small.** A 2.3 MB exe that uses 3.5 to 5.5 MB of private memory and no CPU while it waits.
- **Private.** No upload, no account, no network access.
- **Portable.** Keep `settings.ini` next to the exe and take both with you.
- **Three languages, light and dark.** Vietnamese (default), English and Japanese. The settings and the menu follow the theme of Windows, or the one you choose.

## Install

1. Download `SnapLite.exe` from the [latest release](https://github.com/nhutruong-struct/snap-lite/releases/latest).
2. Put it in a folder where it can stay, then open it. There is nothing to install: the file is the whole app.
3. A window tells you that SnapLite is running. Pick your language there: it starts in Vietnamese and also speaks English and 日本語.
4. Press `PrtSc` to start a capture.

> [!NOTE]
> The exe is not code-signed, so Windows SmartScreen may stop it the first time with "Windows protected your PC". Click **More info**, then **Run anyway**. The release notes list the SHA256 of the file, so you can check it first.

**Where is it?** SnapLite waits as an icon next to the clock. Windows 11 puts new icons behind the `^` arrow; drag it out of there to keep it in sight. Opening the file again always shows the window. When SnapLite starts with Windows, it shows no window.

**Updating:** open the new file. It offers to close the version that is running and takes its place. Your settings are kept. To put the new file in the place of the old one, which you need to do if you keep a `settings.ini` next to the exe, first right-click the icon and choose **Exit** (**Thoát**): Windows does not replace a file that is running.

## Usage

### Choose what to capture

Press `PrtSc` or click the tray icon, then choose one of these:

| To capture | Do this |
|---|---|
| A region | Drag with the mouse |
| Part of an app, such as a side bar, a toolbar or the document | Point at it until it lights up, then click. Turn the mouse wheel up for a larger part, down for a smaller one. |
| A whole app window | Point at it and press `A`, or turn the wheel up until all of it is lit and click |
| The full screen | Click **Full screen** at the top, or press `F` |
| The full screen without the taskbar | Click **Without taskbar** at the top, or press `W` |
| The same area as last time | Click **Last area** at the top, or press `R` |
| A menu, a tooltip or anything else that closes when you press a key | Choose **Capture in 5 seconds** in the tray menu, then open it |

While you choose, a magnifier next to the mouse shows the pixels under it and the color code of the middle one. Press `C` to copy the code. The magnifier can be turned off in the settings.

Right-click to go back and choose something else. What you have drawn stays in the picture.

`Shift+PrtSc` captures the full screen at once: the picture is saved to a file and is on the clipboard too, ready to paste. Whether that includes the taskbar is an option in the settings, and the tray menu offers both.

### Draw

| Tool | Key |
|---|---|
| Pen | `P` |
| Line | `L` |
| Arrow | `A` |
| Rectangle | `R` |
| Ellipse | `E` |
| Highlighter | `H` |
| Text | `T` |
| Numbered steps: every click sets the next number | `N` |
| Pixelate | `B` |

Press a tool's key again to put it away. Scroll the mouse wheel to change the line width. Hold `Shift` while drawing for 45° lines, squares and circles.

### Pin a picture to the screen

Press `Ctrl+P`, or click the pin in the toolbar. The picture stays on top of all windows, where it was captured, until you close it.

| To | Do this |
|---|---|
| Move it | Drag it |
| Make it larger or smaller | Mouse wheel, or `+` and `-`; `0` for its actual size |
| See through it | `Ctrl` + mouse wheel |
| Copy or save it | `Ctrl+C` or `Ctrl+S` |
| Close it | Double-click, or `Esc`. The right-click menu closes all pinned pictures at once. |

### Shortcuts

| Action | Keys |
|---|---|
| Start a capture | `PrtSc`, or click the tray icon |
| Capture the full screen at once: save and copy it | `Shift+PrtSc` |
| Record the screen, or stop recording | `Ctrl+PrtSc` |
| Pause a recording, or go on | `Ctrl+Shift+PrtSc` |
| Copy | `Ctrl+C` or `Enter` |
| Save | `Ctrl+S` |
| Pin to the screen | `Ctrl+P` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` |
| Select the app window under the mouse | `A`, while nothing is selected |
| Select the monitor with / without the taskbar | `F` / `W` |
| Select the same area as last time | `R`, while nothing is selected |
| Copy the color code under the mouse | `C`, while nothing is selected |
| Select the whole monitor | `Ctrl+A`, press again for all monitors |
| Choose again, or close when nothing is selected | right mouse button |
| Move / resize the selection by 1 pixel | arrow keys / `Shift` + arrow keys |
| Close | `Esc` |

## Screen recording

1. Press `Ctrl+PrtSc`, or choose **Quay video màn hình** (Record the screen) in the tray menu.
2. Choose what to record [as for a picture](#choose-what-to-capture). A bar of icons appears at the area with what goes into the video. Point at an icon to read what it does and what is chosen; click it, or press its key, to change it:

   | Choice | Key | At first |
   |---|---|---|
   | Sound of the computer | `S` | on |
   | Microphone | `M` | off |
   | Mouse pointer | `P` | shown |
   | A ring around every mouse click in the area | `H` | off |
   | A sound for every mouse click in the area | `C` | off |
   | Countdown: none, 3, 5 or 10 seconds | `T` | 3 seconds |
   | Frames per second: 30 or 60 | `R` | 30 |
   | Format: MP4 or GIF | `G` | MP4 |

   SnapLite remembers your choices for the next recording.
3. Click the red button or press `Enter`. The countdown runs in the middle of the area, then recording begins.
4. A small bar next to the area shows the time, with icons to pause, to stop and to discard. If it is in your way, drag it somewhere else by the dots at its left end. It is not in the video.
   - **Pause:** `Ctrl+Shift+PrtSc` does the same, and goes on again. What happens during a pause is left out, sound included.
   - **Discard:** SnapLite pauses, plays the warning sound of Windows and asks whether to discard the video or to go on. Neither the question nor its sound is in the video.
5. To stop, click the red button, click the tray icon, or press `Ctrl+PrtSc` again. The folder opens with the new video selected.

The video is encoded while you record, so it is ready as soon as you stop.

- **File:** `SnapLite_<date>_<time>.mp4` (H.264 with AAC sound) or `.gif` in `Videos\SnapLite`. You can choose another folder in the settings, and whether it opens at the end.
- **GIF:** plays by itself in chats, documents and on web pages. It has no sound, 15 frames per second, at most Full HD, and starts again at the end. Use it for short clips of an app; a film or a game makes a very large file.
- **Sharpness:** every picture is encoded at the same quality, so text stays sharp while you scroll or switch windows. Where the computer has a hardware encoder, areas smaller than Full HD are enlarged to at least that in an MP4, by repeating pixels, which does not blur them. A still screen takes little space, a film or a game much more.
- **Mouse pointer:** it moves evenly from frame to frame, also in a video recorded over Remote Desktop.
- **Sound:** if the speakers or the microphone are not available, the video is recorded without them and the notification at the end says so.
- **Date and time:** choose a place for them in the settings, and a clock runs in the video from its first frame to its last.
- **While recording:** the screen does not turn off and the computer does not sleep.
- **If it is cut short** by a crash or a power cut, the video still plays up to the last second or so.
- **Large areas:** anything larger than 4096×2304, such as several monitors together, is reduced to fit that size, and the bar says so.
- **Needs** Windows 10 version 1903 or later.

## Settings

Right-click the tray icon and choose **Cài đặt…** (Settings).

| Page | What you can change |
|---|---|
| **Chụp ảnh** (Images) | Folder, PNG or JPG and its quality, whether to ask where to save, the notification after saving, the mouse pointer in pictures, the taskbar in full-screen ones, the magnifier, the date and time in pictures and where they go |
| **Quay video** (Screen recording) | Folder, whether it opens after a recording, and what recordings start with: format, frame rate, countdown, sound and mouse, the date and time in videos and where they go |
| **Phím tắt** (Shortcuts) | The four shortcuts that work everywhere |
| **Chung** (General) | Language, light or dark appearance, start with Windows |
| **Giới thiệu** (About) | Version, website and latest release |

Settings are stored in `%APPDATA%\SnapLite\settings.ini`. If there is a `settings.ini` next to the exe, that file is used instead, which makes the app portable.

## Performance

| | Measured | Version and conditions |
|---|---|---|
| Size of the exe | 2.3 MB | 1.6.1 |
| Private memory when idle | 3.5 MB | 1.5.0, started with Windows |
| | 4.5–4.7 MB | 1.5.0, after closing the window that opens with it |
| | 5.3–5.5 MB | 1.5.0, after a capture |
| CPU when idle | 0 ms over 3 seconds | 1.5.0 |
| Key press to visible overlay | 143–196 ms | 1.0.0, 5120×2626 over Remote Desktop |

More measurements, and the decisions behind them, are in the [design notes](PLAN.md).

## Good to know

- Windows 11 reserves plain `PrtSc` for Snipping Tool. SnapLite catches that one key with a keyboard hook and passes every other key on untouched. If you choose a different shortcut, the hook is not installed.
- The parts of an app come from Windows UI Automation, the interface that screen readers use. Browsers and apps built on them can take a second or two to light up the first time. Some apps, such as games, do not offer it; their whole window is selected instead.
- A window is captured as it appears on the screen, so anything on top of it is in the picture too.
- Tested on Windows 11 with a single monitor. Windows 10 and several monitors with different scaling have not been tested yet.

The full list is under [known limitations](PLAN.md#known-limitations).

## Build from source

You need the .NET 10 SDK and Visual Studio with the C++ build tools.

```powershell
git clone https://github.com/nhutruong-struct/snap-lite.git
cd snap-lite
.\build.ps1 -Test
```

This runs the tests and writes the exe to `dist\`. Set the `SNAPLITE_TRACE` environment variable to a file path to log how long each step of a capture takes.

| Folder | Contents |
|---|---|
| `src/SnapLite/App` | Start-up, tray icon and menu, shortcuts, pinned pictures and the settings window |
| [`src/SnapLite/Strings.cs`](src/SnapLite/Strings.cs) | All user-visible text |
| `src/SnapLite/Overlay` | Choosing an area, the toolbars and the drawing tools |
| `src/SnapLite/Imaging` | Screen capture, finding windows and parts of apps, image files, the icons |
| `src/SnapLite/Recording` | Screen recording |
| `src/SnapLite/Interop` | Win32 and COM declarations |
| `tests/SnapLite.Tests` | Tests |
| `docs` | The [website](https://nhutruong-struct.github.io/snap-lite/), written by `tools/website/build.mjs` |
| `tools` | What draws the icon, renders the demo video, writes the website and compiles the shaders |

## Contributing

Bug reports, ideas and pull requests are welcome.

- **Problems:** [open an issue](https://github.com/nhutruong-struct/snap-lite/issues) with your Windows version, the number of monitors and their scaling, and what you did. Reports from Windows 10 and from several monitors help most, as neither has been tested yet.
- **Code:** for anything larger than a fix, open an issue first. Run `.\build.ps1 -Test` before you send a pull request. SnapLite is meant to stay small and to work offline, so changes that add a dependency or use the network need a good reason.
- **Translations:** all texts are in [Strings.cs](src/SnapLite/Strings.cs), with the languages side by side. A missing translation is a compile error. The texts of the website are in [build.mjs](tools/website/build.mjs).
- **Demo video:** `node tools/intro-video/render.mjs` lets SnapLite's own code draw its interface along a script, over a made-up desktop. It needs Node 22 or later, ffmpeg on the PATH, and Edge or Chrome. Run it again when the interface changes, then `node tools/website/build.mjs`.

## License

[MIT](LICENSE)
