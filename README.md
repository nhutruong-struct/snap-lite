# SnapLite

A lightweight screenshot tool for Windows with the everyday features of Lightshot, which can also record the screen to MP4. It is a single exe, needs no .NET installation, and never sends anything over the network.

The app speaks Vietnamese (default), English and Japanese.

## Getting started

Download `SnapLite.exe` from the [latest release](https://github.com/nhutruong-struct/snap-lite/releases/latest) and run it. It stays in the notification area next to the clock.

The exe is not code-signed, so Windows SmartScreen may warn you the first time you open it.

**Changing the language:** right-click the tray icon, choose **Cài đặt…** (Settings), then pick English or 日本語 under **Ngôn ngữ** (Language).

## What to capture

Start a capture, then choose one of these:

| To capture | Do this |
|---|---|
| A region | Drag with the mouse |
| Part of an app, such as a side bar, a toolbar or the document | Point at it until it lights up, then click. Turn the mouse wheel up for a larger part, down for a smaller one. |
| A whole app window | Point at it and press `A`, or turn the wheel up until all of it is lit and click |
| The full screen | Click **Full screen** at the top, or press `F` |
| The full screen without the taskbar | Click **Without taskbar** at the top, or press `W` |

Right-click to go back and choose something else. What you have drawn stays in the picture.

`Shift+PrtSc` saves the full screen straight to a file. Whether that includes the taskbar is an option in the settings, and the tray menu offers both.

A window is captured as it appears on the screen, so anything on top of it is in the picture too.

## Recording the screen

Press `Ctrl+PrtSc`, or choose **Quay video màn hình** (Record the screen) in the tray menu. Choose what to record exactly as for a picture (see the table above): drag a region, click a lit part of an app (the wheel makes it larger or smaller), press `A` for the app window, `F` or `W` for the screen with or without the taskbar, `Ctrl+A` for the monitor or all monitors. You can resize the selection, right-click to choose again or press `Esc` to cancel. Then press `Enter` or click the red record button.

While recording, a small bar next to the area shows the time and a **Stop** button; it is not in the video. It appears as soon as you have chosen, saying **Đang chuẩn bị…** (Preparing) for the second or two until recording begins. The tray icon turns into a red dot. The screen does not turn off and the computer does not sleep while recording. To stop, click **Stop**, click the tray icon, or press `Ctrl+PrtSc` again.

The video is saved as `SnapLite_<date>_<time>.mp4` in the save folder, in H.264 with AAC sound, and includes the mouse pointer. The sound of the computer is recorded unless you turn it off in the settings; the microphone only if you turn it on. If there are no speakers, or Windows does not let apps use the microphone, the video is recorded without that sound and the notification at the end says so.

The video is ready as soon as you stop: it is encoded while you record, so there is no waiting for it to render.

A video that is cut short, by a crash or by the power going off, still plays up to the last second or so before it stopped.

## Shortcuts

| Action | Keys |
|---|---|
| Start a capture | `PrtSc`, or click the tray icon |
| Save the full screen immediately | `Shift+PrtSc` |
| Record the screen, or stop recording | `Ctrl+PrtSc` |
| Copy | `Ctrl+C` or `Enter` |
| Save | `Ctrl+S` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` |
| Select the app window under the mouse | `A`, while nothing is selected |
| Select the monitor with / without the taskbar | `F` / `W` |
| Select the whole monitor | `Ctrl+A`, press again for all monitors |
| Choose again, or close when nothing is selected | right mouse button |
| Move / resize the selection by 1 pixel | arrow keys / `Shift` + arrow keys |
| Close | `Esc` |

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

## Settings

Right-click the tray icon to change the shortcuts, save folder, image format (PNG or JPG), language, whether full-screen images include the taskbar, and whether the app starts with Windows. For recordings you can choose 30 or 60 frames per second and whether to record the sound of the computer and the microphone.

Settings are stored in `%APPDATA%\SnapLite\settings.ini`. If there is a `settings.ini` next to the exe, that file is used instead, which makes the app portable.

## Good to know

- Windows 11 reserves plain `PrtSc` for Snipping Tool. SnapLite catches that one key with a keyboard hook and passes every other key on untouched. If you choose a different shortcut, the hook is not installed.
- The parts of an app come from Windows UI Automation, the interface that screen readers use. Browsers and apps built on them prepare this list only when asked, so their parts can take a second or two to light up the first time. Some apps, such as games, do not offer it; their whole window is selected instead.
- Recording needs Windows 10 version 1903 or later. Nothing to do with video is loaded until you start a recording: it runs in a second `SnapLite.exe` process that ends when the video is saved, so the app stays as small as before when you are not recording.
- An area larger than 4096×2304, such as several monitors together, is recorded at half its size, which is the largest size most hardware encoders accept; the recording bar says so. Over Remote Desktop the screen changes about 30 times a second, so 60 fps adds no smoothness there.
- Tested on Windows 11 with a single monitor. Windows 10 and several monitors with different scaling have not been tested yet.

See [PLAN.md](PLAN.md) for the design decisions, measurements and known limitations.

## Building

You need the .NET 10 SDK and Visual Studio with the C++ build tools.

```powershell
git clone https://github.com/nhutruong-struct/snap-lite.git
cd snap-lite
.\build.ps1 -Test
```

The exe is written to `dist\`. Set the `SNAPLITE_TRACE` environment variable to a file path to log how long each step of a capture takes.

All user-visible text lives in [Strings.cs](src/SnapLite/App/Strings.cs), with the languages side by side.

## License

[MIT](LICENSE)
