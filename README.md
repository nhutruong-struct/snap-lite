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

SnapLite captures any part of the screen, lets you draw on it, then copies, saves or pins it. It also records the screen to MP4 or GIF. It is free, open source and works offline.

## Features

- **Capture** a region, part of an app, a whole window, the full screen, or a page longer than the screen.
- **Draw** with pen, lines, arrows, shapes, highlighter, text, numbered steps, ticks, crosses and pixelate.
- **Copy, save** as PNG or JPG, or **pin** the picture on top of all windows.
- **Record** to MP4 at 30 or 60 fps with the sound of the computer and the microphone, or to GIF. With countdown, pauses and marked clicks.
- **Add** the date and time or a watermark of your own, if you want them.
- **Small:** 1.3 MB on Windows, 1.5 MB on macOS, 2.2 MB on Linux, and no CPU while it waits.
- **Private:** no account, no upload. It uses the network only when you ask it for an update.
- Vietnamese, English and Japanese, light and dark.

## Install

Get the file for your system from the [latest release](https://github.com/nhutruong-struct/snap-lite/releases/latest). SnapLite starts in Vietnamese; pick English in the window that opens first.

### Windows

Open `SnapLite-<version>-windows-x64.exe`. There is nothing to install: the file is the whole app, and it waits as an icon next to the clock, on Windows 11 often behind the `^` arrow.

The exe is not code-signed, so SmartScreen may stop it the first time: click **More info**, then **Run anyway**. The release page lists the SHA256 of the file.

### macOS

For macOS 15 or later on Apple silicon.

1. Install it with [Homebrew](https://nhutruong-struct.github.io/homebrew-tap/):

   ```sh
   brew install --cask nhutruong-struct/tap/snaplite
   ```

   Or open the `.dmg` and drag SnapLite onto **Applications**. Then open it from there: it waits in the menu bar.
2. Allow it under **Privacy & Security > Screen & System Audio Recording**, then let macOS open it again.

To select parts of an app, open **Privacy & Security > System & App Protection Override** too, click SnapLite and turn on **Control Your Entire Mac and All Apps**. If SnapLite is not in the list, add it with **+** and choose **Override System Protections**. Before macOS 27.3, the page is called **Accessibility** and has a switch for SnapLite.

macOS asks about once a month whether SnapLite may go on recording the screen; that cannot be switched off.

### Linux

For x64. Install the package from the folder where it is, or run `install.sh` from the archive:

```sh
sudo apt install ./SnapLite-*-linux-x64.deb    # Ubuntu, Debian
sudo dnf install ./SnapLite-*-linux-x64.rpm    # Fedora
```

- **Recording** needs GStreamer, which most desktops have. Without an encoder for H.264 the video is WebM instead of MP4.
- **GNOME on Wayland** does not tell apps where windows are: drag over what you want. Long screenshots do not work there, and the shortcuts need a click on **Add keys** in the first window.
- **KDE on Wayland:** to select parts of apps made with Qt, run `gsettings set org.gnome.desktop.interface toolkit-accessibility true`.
- If the shortcuts do not work, bind a key of your own to `snaplite --capture`.

[What works on which desktop](PLAN.md#what-each-system-allows)

## Usage

1. Press `PrtSc`, on a Mac `⇧⌘2`, or click the icon.
2. Drag over a region, or point at a part of an app until it lights up and click. The mouse wheel takes a larger or smaller part.
3. Draw if you like, then copy, save or pin.

| Action | Windows, Linux | macOS |
|---|---|---|
| Capture | `PrtSc` | `⇧⌘2` |
| Full screen: save and copy (with several, click the one) | `Shift+PrtSc` | `⇧⌘1` |
| Record, or stop | `Ctrl+PrtSc` | `⌃⇧⌘2` |
| Pause a recording, or go on | `Ctrl+Shift+PrtSc` | `⌃⇧⌘1` |
| Copy / save / pin | `Ctrl+C` / `Ctrl+S` / `Ctrl+P` | `⌘C` / `⌘S` / `⌘P` |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` | `⌘Z` / `⇧⌘Z` |
| Before you select: window / full screen / last area / color code | `A` / `F` / `R` / `C` | the same |
| Long screenshot of the selection | `S` | the same |
| Go back / close | right-click / `Esc` | the same |

- **Tools:** point at a button to see its key. Hold `Shift` for straight lines, squares and circles.
- **Long screenshot:** select the part that scrolls, press `S`, scroll as usual, then click **Copy** or **Save**.
- **Menus and tooltips:** choose **Capture in 5 seconds** in the menu of the icon, then open them.
- **Pinned picture:** drag to move, wheel to resize, `Ctrl` + wheel to see through, double-click to close.
- **Recording:** select an area, choose sound, frame rate and format in the bar, then press `Enter`. The video is ready as soon as you stop.

## Settings and updates

Right-click the icon and choose **Settings…** for folders, formats, shortcuts, language, theme and start with the computer. To update, open **About** there and click **Check for updates**.

On Windows, a `settings.ini` next to the exe makes the app portable. To remove SnapLite, switch off that it starts with the computer, exit it, then delete the file or the package. Settings and `error.log` are in `%APPDATA%\SnapLite`, `~/Library/Application Support/SnapLite` or `~/.config/SnapLite`.

## Good to know

- Windows 11 keeps `PrtSc` for Snipping Tool, so SnapLite catches that one key with a keyboard hook. Choose another shortcut and there is no hook.
- Some apps, such as games, do not tell where their parts are. There the whole window is selected.
- Not tested yet: Windows 10, several monitors on Windows, and Linux on a real computer.

More in [known limitations](PLAN.md#known-limitations). Measurements and the reasons behind decisions are in the [design notes](PLAN.md).

## Build and contribute

You need [Rust](https://rustup.rs), and Visual Studio with the C++ build tools on Windows, Xcode on macOS, or gcc and Python on Linux.

| System | Build |
|---|---|
| Windows | `.\build.ps1 -Test` |
| macOS | `tools/macos/run.sh` |
| Linux | `python3 tools/linux-packages.py` |

[Reports](https://github.com/nhutruong-struct/snap-lite/issues), ideas and pull requests are welcome. In a report, name your system, your monitors and what you did, and add the `error.log` if there is one. Before a pull request, run `cargo test` in `rust`, and for anything larger than a fix, open an issue first. How the code is laid out is in the [design notes](PLAN.md#structure).

## License

[MIT](LICENSE). Code of others in the app is listed in [THIRD-PARTY.txt](THIRD-PARTY.txt).
