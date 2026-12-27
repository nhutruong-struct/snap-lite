<div align="center">

<img src="docs/icon.svg" width="96" height="96" alt="">

# SnapLite

**Capture, mark up and record your screen on Windows, macOS and Linux, with one file of 1 to 2 MB**

English · [Tiếng Việt](README.vi.md)

[![Latest release](https://img.shields.io/github/v/release/nhutruong-struct/snap-lite?label=release&color=0f62a8)](https://github.com/nhutruong-struct/snap-lite/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/nhutruong-struct/snap-lite/total?label=downloads&color=0f62a8)](https://github.com/nhutruong-struct/snap-lite/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-14b8a6)](LICENSE)
![Platforms: Windows, macOS and Linux](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-33414b)
![Rust](https://img.shields.io/badge/Rust-native-33414b)

[Website](https://nhutruong-struct.github.io/snap-lite/) ·
[Download](https://github.com/nhutruong-struct/snap-lite/releases/latest) ·
[Report a problem](https://github.com/nhutruong-struct/snap-lite/issues) ·
[Design notes](PLAN.md)

<a href="https://nhutruong-struct.github.io/snap-lite/#film"><img src="docs/media/highlights-en.webp" width="860" alt="Parts of an app light up under the mouse, a chart is captured and gets a box, an arrow, a note, numbers and pixelated email addresses, then a picture is pinned and the screen is recorded."></a>

**[Watch the full demo](https://nhutruong-struct.github.io/snap-lite/#film)**

</div>

SnapLite captures any part of the screen, lets you draw on it, then copies or saves it. It also records the screen to MP4 or GIF. It has the everyday features of Lightshot in a single file and never sends your pictures anywhere. This page describes the app on Windows; [macOS](#macos) and [Linux](#linux) say what is different there.

## Contents

- [Features](#features)
- [Install](#install)
- [macOS](#macos)
- [Linux](#linux)
- [Usage](#usage)
- [Screen recording](#screen-recording)
- [Settings](#settings)
- [Performance](#performance)
- [Good to know](#good-to-know)
- [Build from source](#build-from-source)
- [Contributing](#contributing)
- [License](#license)

## Features

- **Capture what you mean.** A region, part of an app, a whole window, the same area as last time, or the full screen with or without the taskbar. A magnifier shows the exact pixels and their color code, and two dashed lines across the screen help to line things up.
- **Long screenshots.** Scroll a page, a chat or a document, and SnapLite joins what comes by into one picture. It works in every app.
- **Draw on the picture.** Pen, line, arrow, rectangle, ellipse, highlighter, text, green ticks, red crosses, numbered steps and pixelate, with undo and redo.
- **Copy, save or pin.** Copy to the clipboard, save as PNG or JPG, or pin the picture to the screen while you work.
- **Record the screen.** To MP4 at 30 or 60 fps with the sound of the computer and the microphone, or to an animated GIF. With a countdown, pauses, and a ring or a sound for every click.
- **Date and time, if you want them.** In one of six places in every picture, and as a running clock in every video.
- **Watermark, if you want one.** A text of your own, faint and slanted all over every picture and video.
- **Small.** A 1.3 MB exe on Windows that uses 1.8 to 5 MB of private memory and no CPU while it waits, an app of about 1.5 MB on macOS and a program of 2.2 MB on Linux.
- **Private.** No upload, no account. It uses the network only when you check for updates or get one.
- **Portable.** Keep `settings.ini` next to the exe and take both with you.
- **Three languages, light and dark.** Vietnamese (default), English and Japanese. The settings and the menu follow the theme of the system, or the one you choose.

## Install

On Windows; for the others see [macOS](#macos) and [Linux](#linux).

1. Download `SnapLite-<version>-windows-x64.exe` from the [latest release](https://github.com/nhutruong-struct/snap-lite/releases/latest).
2. Put it in a folder where it can stay, then open it. There is nothing to install: the file is the whole app.
3. A window tells you that SnapLite is running. Pick your language there: it starts in Vietnamese and also speaks English and 日本語.
4. Press `PrtSc` to start a capture.

> [!NOTE]
> The exe is not code-signed, so Windows SmartScreen may stop it the first time with "Windows protected your PC". Click **More info**, then **Run anyway**. The release notes list the SHA256 of the file, so you can check it first.

**Where is it?** SnapLite waits as an icon next to the clock. Windows 11 puts new icons behind the `^` arrow; drag it out of there to keep it in sight. A right-click on it opens the menu with everything SnapLite does, the folders of your pictures and videos, and the settings. Opening the file again always shows the window. When SnapLite starts with Windows, it shows no window.

**Updating:** click **Check for updates** on the last page of the [settings](#updates). From a version before 2.0.0, open the new file: it offers to close the version that is running and takes its place. Your settings are kept. To put the new file in the place of the old one, which you need to do if you keep a `settings.ini` next to the exe, first right-click the icon and choose **Exit** (**Thoát**): Windows does not replace a file that is running.

**Removing:** in the settings, on the page **General**, switch off that SnapLite starts with Windows and its shortcut on the desktop. Then choose **Exit** in the menu of the icon and delete the exe. The settings are in the folder `%APPDATA%\SnapLite`, which you can delete too. Your pictures and videos stay where they are.

## macOS

New in 2.0.0, for macOS 15 or later on Apple silicon.

1. Download `SnapLite-<version>-macos-arm64.dmg` from the [latest release](https://github.com/nhutruong-struct/snap-lite/releases/latest), open it and drag SnapLite onto **Applications**.
2. Open SnapLite from there. It waits as an icon in the menu bar, not in the Dock.
3. Its window has a button for the permission that macOS wants for pictures of the screen. Switch SnapLite on under **Privacy & Security > Screen & System Audio Recording**, then let macOS open it again.

| Action | Keys |
|---|---|
| Start a capture | `⇧⌘2` |
| Capture the full screen at once: save and copy it | `⇧⌘1` |
| Record the screen, or stop recording | `⌃⇧⌘2` |
| Pause a recording, or go on | `⌃⇧⌘1` |

Keyboards of Macs have no `PrtSc`, and `⇧⌘3` to `⇧⌘5` belong to macOS. You can choose others in the settings. Everywhere else on this page, `⌘` takes the place of `Ctrl`.

macOS asks for these permissions, each of them once:

| Permission | What for | Without it |
|---|---|---|
| Screen & System Audio Recording | Pictures, videos and the sound of the computer | Nothing can be captured. About once a month macOS asks whether SnapLite may go on; that cannot be switched off. |
| Accessibility | Selecting a part of an app | Whole windows are selected. The menu has an entry that asks for it. |
| Microphone | Videos for which you turn it on | They are recorded without it |
| Notifications | Telling you where a picture went | It is saved all the same |

- Browsers made from Chromium, such as Chrome and Edge, need two to three seconds in every capture before the parts of a page light up.
- A video shows one display. For an area on two of them, that is the display with more of it, and the rest is left out.
- While something is recorded, macOS shows its own sign in the menu bar. Stopping there ends the video, and it is kept.
- If another app starts to record the screen while SnapLite makes an MP4, macOS may give the video encoder to that app. SnapLite then ends the recording after a few seconds, keeps what it has and tells you why. If the other app was there first, SnapLite records all the same and uses more of the processor.
- Videos go to `Movies/SnapLite`, pictures to `Pictures/SnapLite`, and the settings are in `~/Library/Application Support/SnapLite/settings.ini`.
- To remove it, switch off **Start when I log in** in the settings, choose **Exit** in the menu of the icon and move SnapLite to the Trash.
- Tested on one Mac with macOS 27 and two displays. Older versions, and displays with one pixel for each point, have not been tested yet.

## Linux

New in 2.0.0, for x64. Download the package for your system from the [latest release](https://github.com/nhutruong-struct/snap-lite/releases/latest), then install it from the folder where it is:

```sh
sudo apt install ./SnapLite-*-linux-x64.deb    # Ubuntu, Debian
sudo dnf install ./SnapLite-*-linux-x64.rpm    # Fedora
```

For other systems there is an archive. Its `install.sh` installs SnapLite for you alone, without root, and `install.sh --remove` takes it away again. Then start SnapLite from the menu of your desktop.

To remove a package: `sudo apt remove snaplite` or `sudo dnf remove snaplite`. Your settings, pictures and videos stay.

| | X11 | KDE on Wayland | GNOME on Wayland |
|---|---|---|---|
| Capture a region or the full screen, draw, copy, save, pin | ✔ | ✔ | ✔, after one question at first |
| Select a window with a click | ✔ | ✔ | – |
| Select a part of an app | apps made with GTK or Qt | apps made with GTK; with Qt after a setting | – |
| `PrtSc` and the other shortcuts | ✔ | ✔ | after one click on **Add keys** in the window that opens first |
| Long screenshots | ✔ | ✔ | – |
| Record the screen | ✔ | asks at first which screen | asks at first which screen |
| A ring or a sound for every click in a video | ✔ | – | – |
| The mouse pointer in pictures | ✔ | ✔ | – (in videos ✔) |

- GNOME on Wayland tells no app where the windows of others are, so there you drag over what you want. It also flashes or asks for every picture of the screen, which leaves no way to look at it several times a second for a long one. Its pictures never show the mouse pointer, so SnapLite does not offer it for pictures there; videos still show it.
- On GNOME on Wayland the window that asks where to save, and the folder with a new video, open behind pinned pictures, which stay on top, and then without the keyboard: click them. For the first, pressing the shortcut again goes back to the area.
- The bar of a long screenshot goes beside the area too. When that is the full screen, the picture ends at the bar.
- Browsers keep their parts to themselves on Linux, so their whole window is selected. On Wayland, apps made with Qt, which most apps of KDE are, tell theirs only while accessibility is switched on: `gsettings set org.gnome.desktop.interface toolkit-accessibility true`. The same with `false` switches it off again.
- On Wayland SnapLite needs XWayland, which GNOME and KDE usually come with.
- Recording needs GStreamer, which most desktops have. Without an encoder for H.264 the video is a WebM file instead of an MP4. On Ubuntu, `gstreamer1.0-plugins-ugly` has such an encoder; on Fedora, `gstreamer1-plugin-openh264`. A video has the size of the area: small ones are not enlarged as on Windows.
- On Wayland no app hears of clicks in the windows of others, so SnapLite does not offer the choices for them there.
- The bar with the buttons stays beside the area that is recorded. When that is the full screen, the bar is hidden: stop with the shortcut or the tray icon. GNOME shows tray icons only with an extension, which Ubuntu has.
- Where a desktop does not let apps have shortcuts, let a key of your choice run `snaplite --capture`. `snaplite --help` lists the others.
- Vietnamese, Japanese and other input methods work through IBus and Fcitx.
- Settings are stored in `~/.config/SnapLite/settings.ini`.
- Tested on Ubuntu 24.04 with X11, KDE Plasma 5.27 and GNOME 46, the latter with X11 and with Wayland and with one and two monitors, all of them on a virtual screen in a container. A real computer, newer desktops such as KDE Plasma 6, Fedora and the encoders of graphics cards have not been tested yet.

## Usage

### Choose what to capture

Press `PrtSc` or click the tray icon, then choose one of these:

| To capture | Do this |
|---|---|
| A region | Drag with the mouse |
| Part of an app, such as a side bar, a toolbar or the document | Point at it until it lights up, then click. Turn the mouse wheel up for a larger part, down for a smaller one. |
| A whole app window | Point at it and press `A`, or turn the wheel up until all of it is lit and click |
| The full screen | Click **Full screen** at the top, or press `F` |
| The full screen without the taskbar | Click **Without taskbar** at the top (**Without Dock** on macOS, **Without panels** on Linux), or press `W` |
| The same area as last time, also after a restart. Pictures and videos each have their own | Click **Last area** at the top, or press `R` |
| Something longer than the screen | See [long screenshots](#take-a-long-screenshot) |
| A menu, a tooltip or anything else that closes when you press a key | Choose **Capture in 5 seconds** in the tray menu, then open it |

While you choose, a magnifier next to the mouse shows the pixels under it and the color code of the middle one. Press `C` to copy the code. The magnifier can be turned off in the settings.

Right-click to go back and choose something else. What you have drawn stays in the picture.

`Shift+PrtSc` captures the full screen at once: the picture is saved to a file and is on the clipboard too, ready to paste. Whether that includes the taskbar is an option in the settings, and the tray menu offers both.

### Take a long screenshot

1. Select the part that scrolls, without what stays in place around it if you can.
2. Click the page with the arrow in the toolbar, or press `S`. The overlay closes, and a small bar appears beside the area.
3. Scroll as you always do, up or down. The bar says how long the picture is by now. If it says that you were too fast, scroll back a little until it goes on.
4. Click **Copy** or **Save**, or press `PrtSc` again to copy.

A header or a footer that stays in place is in the picture once. What moves by itself, such as a video in the page, may be cut. The picture can be 30,000 pixels high, or less when it is wider than 3,000.

### Draw

Tools of a kind share a button in the toolbar: the small arrow beside it opens the others.

| Tool | Key |
|---|---|
| Pen | `P` |
| Line | `L` |
| Arrow | `A` |
| Rectangle | `R` |
| Ellipse | `E` |
| Highlighter | `H` |
| Text | `T` |
| Green tick: every click sets one | `V` |
| Red cross: every click sets one | `X` |
| Numbered steps: every click sets the next number | `N` |
| Pixelate | `B` |

Press a tool's key again to put it away. The button with the color opens twelve colors and six line widths; the mouse wheel sets any width from 1 to 20. In a text, `Enter` starts a new line and `Esc` ends the text. Hold `Shift` while drawing for 45° lines, squares and circles.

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
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` or `Ctrl+Shift+Z` |
| Select the app window under the mouse | `A`, while nothing is selected |
| Select the monitor with / without the taskbar | `F` / `W` |
| Select the same area as last time | `R`, while nothing is selected |
| Take a long screenshot of the selection | `S` |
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
4. A small bar next to the area shows the time, with icons to pause, to stop and to discard. If it is in your way, drag it somewhere else by the dots at its left end. It is not in the video, except on Linux where you drag it over the area.
   - **Pause:** `Ctrl+Shift+PrtSc` does the same, and goes on again. What happens during a pause is left out, sound included.
   - **Discard:** SnapLite pauses, plays the warning sound of the system and asks whether to discard the video or to go on. Neither the question nor its sound is in the video.
5. To stop, click the red button, click the tray icon, or press `Ctrl+PrtSc` again. The folder opens with the new video selected.

The video is encoded while you record, so it is ready as soon as you stop.

- **File:** `SnapLite_<date>_<time>.mp4` (H.264 with AAC sound) or `.gif` in `Videos\SnapLite`. You can choose another folder in the settings, and whether it opens at the end.
- **GIF:** plays by itself in chats, documents and on web pages. It has no sound, 15 frames per second, at most Full HD, and starts again at the end. Use it for short clips of an app; a film or a game makes a very large file.
- **Sharpness:** every picture is encoded at the same quality, so text stays sharp while you scroll or switch windows. On macOS, and on Windows where the computer has a hardware encoder, areas smaller than Full HD are enlarged to at least that in an MP4, by repeating pixels, which does not blur them. A still screen takes little space, a film or a game much more.
- **Mouse pointer:** it moves evenly from frame to frame, also in a video recorded over Remote Desktop.
- **Sound:** if the speakers or the microphone are not available, the video is recorded without them and the notification at the end says so.
- **Date and time:** choose a place for them in the settings, and a clock runs in the video from its first frame to its last.
- **While recording:** the screen does not turn off and the computer does not sleep.
- **It ends by itself** when the display changes, for example because a monitor is unplugged, or when less than 200 MB are free on the disk. The video is kept, and SnapLite tells you why it stopped.
- **If it is cut short** by a crash or a power cut, the video still plays up to the last second or so.
- **Large areas:** anything larger than 4096×2304, such as several monitors together, is reduced to fit that size, and the bar says so.
- **Needs** Windows 10 version 1903 or later, macOS 15 or later, or [GStreamer on Linux](#linux). The N editions of Windows also need the Media Feature Pack, under **Settings > Apps > Optional features**.

## Settings

Right-click the tray icon and choose **Cài đặt…** (Settings).

| Page | What you can change |
|---|---|
| **Chụp ảnh** (Images) | Folder, PNG or JPG and its quality, whether to ask where to save, the notification after saving, the mouse pointer in pictures, the taskbar in full-screen ones, the magnifier, the date and time in pictures and where they go |
| **Quay video** (Screen recording) | Folder, whether it opens after a recording, and what recordings start with: format, frame rate, countdown, sound and mouse, the date and time in videos and where they go |
| **Phím tắt** (Shortcuts) | The four shortcuts that work everywhere |
| **Chung** (General) | Language, light or dark appearance, whether it starts with the computer, a shortcut on the desktop, the watermark and its text of up to 60 characters |
| **Giới thiệu** (About) | Version, [updates](#updates) and website |

Settings are stored in `%APPDATA%\SnapLite\settings.ini`, on macOS in `~/Library/Application Support/SnapLite/settings.ini` and on Linux in `~/.config/SnapLite/settings.ini`. On Windows, if there is a `settings.ini` next to the exe, that file is used instead, which makes the app portable.

### Updates

Open **Giới thiệu** (About) in the settings and click **Kiểm tra bản mới** (Check for updates). SnapLite asks GitHub for the latest release. If it is newer, click once more: SnapLite loads it, verifies it, takes its place and opens again. Your settings stay. It never looks for updates by itself.

| | What happens |
|---|---|
| Windows | The exe is replaced where it is. It has to have the SHA-256 that GitHub gives for it |
| macOS | The app is replaced where it is. It also has to be signed by the same developer and checked by Apple |
| Linux, installed with `install.sh` | The program is replaced |
| Linux, `.deb` or `.rpm` | The new package goes to your downloads. The installer of your system opens it if there is one for such files; if not, install it [as the first time](#linux) |

Where SnapLite may not write, such as in `C:\Program Files`, it opens the download page instead. Versions before 2.0.0 do not have this button.

## Performance

| | Measured | Version and conditions |
|---|---|---|
| Size of the exe | 1.3 MB | 2.0.0 |
| Private memory when idle | 1.8 MB | 2.0.0, started with Windows |
| | 2.4 MB | 2.0.0, after closing the window that opens with it |
| | 4.9 MB | 2.0.0, after running for more than 8 hours |
| CPU when idle | 0 ms over 20 seconds | 2.0.0 |
| Size of the app on macOS | about 1.5 MB | 2.0.0 |
| Memory when idle on macOS | 13 MB | 2.0.0, without a window; about 30 MB after some captures |
| Start of a capture to visible overlay on macOS | 114–202 ms | 2.0.0, two displays, 6864×2160 together |
| Size of the program on Linux | 2.2 MB | 2.0.0; the `.deb` is 0.9 MB |
| Private memory when idle on Linux | 1.2 MB | 2.0.0, started with KDE, in a container |
| Key press to visible overlay | 143–196 ms | 1.0.0, 5120×2626 over Remote Desktop |

More measurements, and the decisions behind them, are in the [design notes](PLAN.md) and in [the plan for the version in Rust](PLAN-RUST.md).

## Good to know

- On Windows 11, the system reserves plain `PrtSc` for Snipping Tool. SnapLite catches that one key with a keyboard hook and passes every other key on untouched. If you choose a different shortcut, the hook is not installed.
- The parts of an app come from the interface that screen readers use: UI Automation on Windows, Accessibility on macOS, AT-SPI on Linux. On Windows, browsers and apps built on them can take a second or two to light up the first time. Some apps, such as games, do not offer it; their whole window is selected instead.
- A window is captured as it appears on the screen, so anything on top of it is in the picture too.
- On Windows, tested with version 11 and a single monitor, over Remote Desktop and with the end-to-end test. Windows 10 and several monitors with different scaling have not been tested yet.

The full list is under [known limitations](PLAN.md#known-limitations).

## Build from source

You need [Rust](https://rustup.rs) and Visual Studio with the C++ build tools.

```powershell
git clone https://github.com/nhutruong-struct/snap-lite.git
cd snap-lite
.\build.ps1 -Test
```

This runs the tests and writes the exe to `dist\`. On Linux you need Rust, gcc and Python; `python3 tools/linux-packages.py` writes the packages to `dist/`. On macOS you need Rust and Xcode; `tools/macos/run.sh` builds, signs and opens the app, and `python3 tools/macos-package.py` writes the disk image. Set the `SNAPLITE_TRACE` environment variable to a file path to log how long each step of a capture takes.

| Folder | Contents |
|---|---|
| `rust/crates/snaplite-core` | What needs nothing of the system: the overlay with its toolbars and drawing tools, the icons, settings, the logic of recording, GIF and MP4 files |
| [`rust/crates/snaplite-core/src/strings.rs`](rust/crates/snaplite-core/src/strings.rs) | All user-visible text |
| `rust/crates/snaplite` | The app: what is the same on every system, such as the layout of the settings, image files, the control of a recording and the search for the parts of an app |
| `rust/crates/snaplite/src/platform/windows`, `…/macos`, `…/linux` | The rest of it, once for each system: tray icon and menu, shortcuts, screen capture, finding windows, pinned pictures, and in `recording` the screen, sound and video |
| [`rust/crates/e2e`](rust/crates/e2e/README.md) | The end-to-end test: it uses the real app with the mouse and the keyboard, with the same scenarios on every system |
| `docs` | The [website](https://nhutruong-struct.github.io/snap-lite/), written by `tools/website/build.mjs` |
| `tools` | What draws the icons, packs the app for macOS and Linux, makes the demo video, writes the website and the list of licences, and compiles the shaders |

SnapLite was written in C# up to 1.6.1. That code is at the tag [`v1.6.1`](https://github.com/nhutruong-struct/snap-lite/tree/v1.6.1).

## Contributing

Bug reports, ideas and pull requests are welcome.

- **Problems:** [open an issue](https://github.com/nhutruong-struct/snap-lite/issues) with the version of your system (on Linux also the desktop), the number of monitors and their scaling, and what you did. If there is an `error.log` in the folder of the [settings](#settings), add what it says. Reports from Windows 10, from Windows with several monitors and from Linux on a real computer help most, as none of them has been tested yet.
- **Code:** for anything larger than a fix, open an issue first. Run `.\build.ps1 -Test`, or on macOS and Linux `cargo test` in the folder `rust`, before you send a pull request. SnapLite is meant to stay small and to work offline, so changes that add a dependency or use the network need a good reason.
- **Translations:** all texts are in [strings.rs](rust/crates/snaplite-core/src/strings.rs), with the languages side by side. A missing translation is a compile error. The texts of the website are in [build.mjs](tools/website/build.mjs).
- **Demo video:** `node tools/intro-video/render.mjs` makes it again after a change of the interface, on macOS or Linux with Rust, Node, ffmpeg, the tools of WebP, and Edge or Chrome. SnapLite draws its own interface for it, following the script in [intro_video.rs](rust/crates/snaplite/src/intro_video.rs); [scene.html](tools/intro-video/scene.html) adds the made-up desktop, the mouse and the captions, and [sound.mjs](tools/intro-video/sound.mjs) computes the music and the clicks. With `--sound` only the sound is made again.

## License

[MIT](LICENSE). The app also contains open-source code of others, listed in [THIRD-PARTY.txt](THIRD-PARTY.txt).
