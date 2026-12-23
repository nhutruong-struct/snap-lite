<div align="center">

<img src="docs/icon.svg" width="96" height="96" alt="">

# SnapLite

**A lightweight screenshot tool for Windows**

[![Latest release](https://img.shields.io/github/v/release/nhutruong-struct/snap-lite?label=release&color=0f62a8)](https://github.com/nhutruong-struct/snap-lite/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-14b8a6)](LICENSE)
![Platform: Windows](https://img.shields.io/badge/platform-Windows%20x64-33414b)
![.NET 10 Native AOT](https://img.shields.io/badge/.NET%2010-Native%20AOT-33414b)

[Website](https://nhutruong-struct.github.io/snap-lite/) ·
[Download](https://github.com/nhutruong-struct/snap-lite/releases/latest) ·
[Report a problem](https://github.com/nhutruong-struct/snap-lite/issues) ·
[Design notes](PLAN.md)

<a href="https://nhutruong-struct.github.io/snap-lite/"><img src="docs/poster.jpg" width="820" alt="A selected part of an app with a red box, an arrow, a note and pixelated email addresses, and SnapLite's toolbars beside it. Opens the website with the intro video."></a>

<sub>Click the picture to watch the 45-second intro.</sub>

</div>

SnapLite captures any part of the screen, lets you draw on it, then copies or saves it. It also records the screen to MP4. It has the everyday features of Lightshot in a single exe that needs no .NET installation and never sends anything over the network.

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

- **Capture what you mean.** A region, part of an app, a whole window, or the full screen with or without the taskbar.
- **Draw on the picture.** Pen, line, arrow, rectangle, highlighter, text and pixelate, with undo and redo.
- **Copy or save.** Copy to the clipboard, or save as PNG or JPG.
- **Record the screen.** To MP4 at 30 or 60 fps, with the sound of the computer and the microphone, a countdown and pauses.
- **Small.** A 2.16 MB exe that uses about 3.3 MB of private memory and no CPU while it waits.
- **Private.** No upload, no account, no network access.
- **Portable.** Keep `settings.ini` next to the exe and take both with you.
- **Three languages.** Vietnamese (default), English and Japanese.

## Install

1. Download `SnapLite.exe` from the [latest release](https://github.com/nhutruong-struct/snap-lite/releases/latest).
2. Run it. It stays in the notification area next to the clock.
3. Press `PrtSc` to start a capture.

> [!NOTE]
> The exe is not code-signed, so Windows SmartScreen may warn you the first time you open it. The release notes list its SHA256.

**Changing the language:** right-click the tray icon, choose **Cài đặt…** (Settings), then pick English or 日本語 under **Ngôn ngữ** (Language).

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

Right-click to go back and choose something else. What you have drawn stays in the picture.

`Shift+PrtSc` saves the full screen straight to a file. Whether that includes the taskbar is an option in the settings, and the tray menu offers both.

### Draw

| Tool | Key |
|---|---|
| Pen | `P` |
| Line | `L` |
| Arrow | `A` |
| Rectangle | `R` |
| Highlighter | `H` |
| Text | `T` |
| Pixelate | `B` |

Press a tool's key again to put it away. Scroll the mouse wheel to change the line width. Hold `Shift` while drawing for 45° lines and squares.

### Shortcuts

| Action | Keys |
|---|---|
| Start a capture | `PrtSc`, or click the tray icon |
| Save the full screen immediately | `Shift+PrtSc` |
| Record the screen, or stop recording | `Ctrl+PrtSc` |
| Pause a recording, or go on | `Ctrl+Shift+PrtSc` |
| Copy | `Ctrl+C` or `Enter` |
| Save | `Ctrl+S` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` |
| Select the app window under the mouse | `A`, while nothing is selected |
| Select the monitor with / without the taskbar | `F` / `W` |
| Select the whole monitor | `Ctrl+A`, press again for all monitors |
| Choose again, or close when nothing is selected | right mouse button |
| Move / resize the selection by 1 pixel | arrow keys / `Shift` + arrow keys |
| Close | `Esc` |

## Screen recording

1. Press `Ctrl+PrtSc`, or choose **Quay video màn hình** (Record the screen) in the tray menu.
2. Choose what to record [as for a picture](#choose-what-to-capture). A bar appears at the area with what goes into the video:

   | Choice | Key | At first |
   |---|---|---|
   | Sound of the computer | `S` | on |
   | Microphone | `M` | off |
   | Mouse pointer | `P` | shown |
   | A click sound for every mouse click in the area | `C` | off |
   | Countdown: none, 3, 5 or 10 seconds | `T` | 3 seconds |
   | Frames per second: 30 or 60 | `R` | 30 |

   SnapLite remembers your choices for the next recording.
3. Click the red **Quay** (Record) button or press `Enter`. The countdown runs in the middle of the area, then recording begins.
4. A small bar next to the area shows the time, with **Pause** and **Stop**. You can drag it out of the way; it is not in the video. `Ctrl+Shift+PrtSc` pauses and goes on too. What happens during a pause is left out, sound included.
5. To stop, click **Stop**, click the tray icon, or press `Ctrl+PrtSc` again. The folder opens with the new video selected.

The video is encoded while you record, so it is ready as soon as you stop.

- **File:** `SnapLite_<date>_<time>.mp4` in `Videos\SnapLite`, H.264 with AAC sound. You can choose another folder in the settings, and whether it opens at the end.
- **Sharpness:** every picture is encoded at the same quality, so text stays sharp while you scroll or switch windows. Areas smaller than Full HD are enlarged to at least that by repeating pixels, which does not blur them. A still screen takes little space, a film or a game much more.
- **Sound:** if the speakers or the microphone are not available, the video is recorded without them and the notification at the end says so.
- **While recording:** the screen does not turn off and the computer does not sleep.
- **If it is cut short** by a crash or a power cut, the video still plays up to the last second or so.
- **Large areas:** anything larger than 4096×2304, such as several monitors together, is reduced to fit that size, and the bar says so.
- **Needs** Windows 10 version 1903 or later.

## Settings

Right-click the tray icon to change the shortcuts, language, and whether the app starts with Windows. Pictures have a folder, a format (PNG or JPG) and the choice of whether full-screen ones include the taskbar. Videos have a folder of their own, whether it opens after a recording, and what recordings start with: frame rate, countdown, sound and mouse.

Settings are stored in `%APPDATA%\SnapLite\settings.ini`. If there is a `settings.ini` next to the exe, that file is used instead, which makes the app portable.

## Performance

| | Measured | Version and conditions |
|---|---|---|
| Size of the exe | 2.16 MB | 1.3.0 |
| Private memory when idle | 3.3 MB | 1.3.0, before the first capture |
| CPU when idle | 0 ms over 3 seconds | 1.3.0 |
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
| `src/SnapLite/App` | Start-up, tray icon, shortcuts and the settings window |
| [`src/SnapLite/Strings.cs`](src/SnapLite/Strings.cs) | All user-visible text |
| `src/SnapLite/Overlay` | Choosing an area, the toolbars and the drawing tools |
| `src/SnapLite/Imaging` | Screen capture, finding windows and parts of apps, image files |
| `src/SnapLite/Recording` | Screen recording |
| `src/SnapLite/Interop` | Win32 and COM declarations |
| `tests/SnapLite.Tests` | Tests |
| `docs` | The [website](https://nhutruong-struct.github.io/snap-lite/) |
| `tools` | Scripts that draw the icon and the intro video and compile the shaders |

## Contributing

Bug reports, ideas and pull requests are welcome.

- **Problems:** [open an issue](https://github.com/nhutruong-struct/snap-lite/issues) with your Windows version, the number of monitors and their scaling, and what you did. Reports from Windows 10 and from several monitors help most, as neither has been tested yet.
- **Code:** for anything larger than a fix, open an issue first. Run `.\build.ps1 -Test` before you send a pull request. SnapLite is meant to stay small and to work offline, so changes that add a dependency or use the network need a good reason.
- **Translations:** all texts are in [Strings.cs](src/SnapLite/Strings.cs), with the languages side by side. A missing translation is a compile error.

## License

[MIT](LICENSE)
