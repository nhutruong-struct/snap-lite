# SnapLite in Rust, for Windows, macOS and Linux: plan

Status: approved by the owner on 2026-12-24, written against 1.6.1 (`5859757`). The shared core and the whole Windows app exist, to be tried by the owner; [section 10](#10-state) says what is done and what is next.

Marks: **[measured]** on this machine or counted in this repository; **[estimate]** not measured yet. A link is the source of what it stands on.

## 1. In short

1. **The whole app moves to Rust, in one code base.** What the app does (41% of today's lines) is written once; each system gets its own thin layer that calls its own APIs. No webview, no UI framework.
2. **Windows users gain nothing they would notice.** The app already calls Windows directly and is already small. The port pays off only through macOS and Linux. If those are not really wanted, stay with C#.
3. **The three versions will not be equal.** macOS can come close. On Linux, KDE can come close, while GNOME does not let an app see other windows or keep its recording bar out of a video (section 4).
4. **The C# app stays the released one until the Rust app beats or equals it on Windows** in every number of section 7. Until then nothing changes for users.
5. **First come three small trials (phase 0)**, because the largest unknowns are not in the language but in the overlay, the permissions and the shortcuts of macOS and GNOME.
6. **A real Mac is needed** from phase 0.2 on. Linux can be tried in virtual machines.

## 2. Why Rust, and what it costs

| | Rust everywhere (**chosen**) | C# stays on Windows, Rust for macOS and Linux | C# everywhere, Swift shell on macOS |
|---|---|---|---|
| Behaviour written | once | twice: every feature and fix in both | once |
| Risk for Windows users | the app is rewritten; held back by the gates in section 7 | none | small: only the shared part is split off |
| macOS APIs | typed, through `objc2` | same | second language, joined by a C interface |
| Linux APIs | ready crates for portals, PipeWire, Wayland, X11 | same | all bindings written by hand |
| Lines to write | most | fewer now, more for every later feature | fewest |

With macOS alone, the third column was the better choice (review of 2026-12-22). With Linux as well, and with screen recording, which that review did not cover, the bindings and the second language weigh more than the rewrite.

What exists today **[measured]**:

| Part | Lines | Can be shared | Bound to Windows |
|---|---:|---:|---:|
| Overlay, drawing tools, painting | 2,279 | 1,914 | 365 |
| Recording | 4,060 | 1,305 | 2,755 |
| Pictures, text, capture, regions | 1,343 | 656 | 687 |
| App, tray, settings | 2,545 | 240 | 2,305 |
| Win32 declarations, texts, tracing | 833 | 377 | 456 |
| **All** | **11,060** | **4,492 (41%)** | **6,568** |

Two trials in Rust 1.99 without any download **[measured]**: a hidden window with GDI+ started is a 106,496-byte exe with 1.5 MB of private memory; the calls a recorder needs (Direct3D 11, Windows.Graphics.Capture, Media Foundation, WASAPI) through the `windows` crate make a 117,248-byte exe. These are floors, not the finished app, which today is 2,387,456 bytes with 3.3–3.6 MB. They show that size is no obstacle.

## 3. Structure

```
rust/
  Cargo.toml                 workspace; release: opt-level 2, lto, codegen-units 1, panic "abort", strip
  crates/
    snaplite-core/           no system calls, no unsafe except in the pixel loops
      geometry, pixels, canvas, text (interface), icons, stamp
      overlay/               controller, painter, selection, shapes, history, magnifier, bars, text editor
      recording/             flow, clock, frame slots, video plan, mixer, pointer path, click rings, GIF, MP4 lengths
      app/                   settings, shortcuts, texts in three languages, version check
    snaplite/                the app: main, tray logic, recorder logic, and
      platform/windows/      Win32, GDI text, WGC, Direct3D, Media Foundation, WASAPI, UI Automation
      platform/macos/        AppKit, CoreText, ScreenCaptureKit, AVAssetWriter, Accessibility
      platform/linux/        portals, Wayland, X11 for pins, PipeWire, GStreamer
```

Two crates, not one per system: the compiler already leaves out the other systems' folders, and `snaplite-core` cannot call a system by accident because it depends on none.

### What a platform layer provides

| Interface | Windows (as today) | macOS | Linux |
|---|---|---|---|
| **Painted window**: shows pixels, reports mouse, keys and typed text. The overlay, pin, recording bar, countdown, tooltip and discard dialog are all this one thing | Win32 window | `NSWindow` + `NSView`, text through `NSTextInputClient` | Wayland: layer-shell, or a full-screen window per monitor on GNOME |
| **Screen**: monitors, still picture, windows from front to back | GDI, `EnumWindows` | `SCScreenshotManager`, window list | Screenshot portal; window list only where the desktop gives one |
| **Regions** in an app | UI Automation | Accessibility API | none in the first version |
| **Text**: measure and draw a line | GDI | CoreText | `parley` with the installed fonts |
| **Shell**: tray and menu, shortcuts, notification, clipboard, file dialog, start at login, single instance | Win32 | `NSStatusItem`, Carbon `RegisterEventHotKey`, `SMAppService` | StatusNotifierItem (`ksni`), GlobalShortcuts portal, `.desktop` file |
| **Recorder**: screen and sound in, file out | WGC, Direct3D 11, Media Foundation, WASAPI | ScreenCaptureKit, Metal, `AVAssetWriter` | ScreenCast portal, PipeWire, GStreamer |
| **Settings window** from one shared description of pages and rows | Win32 controls, painted over | AppKit controls | painted by SnapLite |

### Decisions

| Decision | Reason |
|---|---|
| Own platform layer instead of `winit` or `tao` | `winit` has no layer-shell and cannot place a window on Wayland ([issue](https://github.com/rust-windowing/winit/issues/2582), [documentation](https://docs.rs/winit/latest/winit/window/struct.Window.html)); the overlay and the bar need both. `tao` brings GTK 3 on Linux. |
| No UI toolkit | The few figures found for apps with egui or Slint start at 5 MB of exe and 30 MB of memory ([egui](https://github.com/emilk/egui/issues/9062), [Slint](https://dev.to/trystan_sarrade/how-i-took-my-rust-gui-from-135-mb-to-30-mb-by-ditching-the-gpu-2i7d)). |
| Shapes filled by an own rasteriser of exact areas; only the outlines come from `tiny-skia-path` | Replaces GDI+, and a picture gets the same drawing on every system, which one set of tests can check. It writes straight into the 32-bit pixels that the systems use, in tiles, without a second picture for masks. Lines thinner than 1.5 pixels look more even than with GDI+. |
| The overlay calls nobody | Its owner tells it what the user did, then fetches what to repaint, which pointer to show and what was asked for (copy, save, pin, …). So it is the same on every system, tests need no stand-in for one, and Windows messages that arrive in the middle of a call cannot find it half-changed. |
| Text by each system | Right Vietnamese and Japanese glyphs without shipping about 1 MB of text code. Linux has no such API outside GTK, so only there that code is included. |
| PNG and JPG by Rust crates on all three | Same files everywhere, three fewer things to port. PNG is 2 to 7 times as fast as GDI+ (level 5 with `zlib-rs`, all rows with the Paeth filter); JPG takes 15 to 45 ms longer on a 4K screen, after the overlay is gone. JPG halves the colour resolution as GDI+ does. |
| Still two processes, talking over a pipe instead of window messages | Memory goes back after a recording, as now. A closed pipe tells the recorder at once that the tray app is gone. |
| The Windows recorder is carried over step by step, not redesigned | Its odd parts are answers to measured faults (`PLAN.md`, *Screen recording*). Every one of them has a test that moves along. |
| Same `settings.ini`, window class `SnapLite.Main`, title and mutex on Windows | 1.6.1 users keep their settings, and the new exe offers to replace the running one as before. |
| Few crates, versions pinned, licences and advisories checked in CI | Today there are no dependencies at all; each one is a cost in size and trust. |

## 4. What users get on each system

✔ as on Windows today · ◐ with a difference · ✘ not possible

| Feature | Windows | macOS 15+ | Linux, KDE 6.6+ | Linux, GNOME |
|---|---|---|---|---|
| Frozen overlay, region, all drawing tools, magnifier | ✔ | ✔ | ✔ | ◐ as full-screen windows, to be proven in 0.3 |
| Select a window with a click | ✔ | ✔ | ◐ through a KWin script | ✘ GNOME tells no app where windows are |
| Select a part of an app | ✔ | ◐ after allowing Accessibility | ✘ at first | ✘ |
| Shortcut | `PrtSc` | ◐ Macs have no such key: `⌘⇧2` | ◐ the user confirms it once | ◐ the user must first free `PrtSc` in GNOME's settings |
| First use | nothing to allow | ◐ Screen Recording permission, asked again from time to time | ◐ possibly one question | ◐ one question for pictures, a picker for recording |
| Copy, save, PNG/JPG | ✔ | ✔ | ✔ | ✔ |
| Pin to the screen | ✔ | ✔ | ✔ | ◐ through XWayland, to be proven in 0.3 |
| Record a region, 30/60 fps, pauses, countdown, GIF | ✔ | ✔ | ✔ | ✔ |
| MP4 | ✔ | ✔ | ◐ if the system has an H.264 encoder, else WebM | ◐ same |
| Recording bar left out of the video | ✔ | ✔ in SnapLite's own videos | ◐ to be proven; else placed outside the area | ✘ placed outside the area, or in the tray for the full screen |
| Tray icon | ✔ | ✔ menu bar | ✔ | ◐ Ubuntu yes; elsewhere an extension is needed |

Sources: GNOME has [no layer-shell](https://wayland.app/protocols/wlr-layer-shell-unstable-v1), gives [window positions to portals only](https://github.com/GNOME/gnome-shell/blob/main/js/misc/introspect.js) and [dropped X11](https://www.theregister.com/2026/03/19/gnome_50/); KDE [hides the windows of the program that records](https://github.com/KDE/kwin/commit/5c5de388a), but not through the portal; a fresh Fedora has only [an empty stand-in for H.264](https://discussion.fedoraproject.org/t/confusion-about-ciscos-openh264/199050); macOS [no longer honours a window's wish not to be captured](https://developer.apple.com/documentation/appkit/nswindow/sharingtype-swift.enum/none), so the bar is left out with the content filter of our own stream.

**Supported at first:** Windows 10/11 x64; macOS 15 or later on Apple silicon ([macOS 27 runs on no Intel Mac](https://support.apple.com/en-us/127255)); Linux x64 with Wayland on Ubuntu 26.04 (GNOME) and Fedora 44 (GNOME and KDE). Later, if asked for: Intel Macs, Hyprland and Sway, X11 desktops such as Cinnamon and Xfce, ARM.

## 5. Phases

Each phase ends with something that can be tried, and with a decision whether to go on.

### Phase 0: three trials (throw-away code)

| Step | What | Answers | Needs |
|---|---|---|---|
| 0.1 Windows | Overlay with the real capture, `tiny-skia` shapes and GDI text; PNG and JPG export | First paint, repaint while dragging, export time, memory and exe size against 1.6.1 | this PC |
| 0.2 macOS | Menu bar icon, `⌘⇧2`, still picture, full-screen window over menu bar and Dock, typing Vietnamese and Japanese, a 10 s recording by a second process | Do both processes share one permission? Time from key to overlay, memory. What an update does to the permission without a paid signature | an Apple silicon Mac |
| 0.3 Linux | Portal picture, overlay per monitor, `PrtSc` shortcut, a pin through XWayland, a cropped recording with sound; on GNOME and KDE | The ◐ and "to be proven" cells above | two virtual machines |

**Go on when** 0.1 meets the Windows numbers of section 7 and 0.2 and 0.3 show an overlay that opens from a shortcut and can be drawn on. **Otherwise** drop the system that failed, or stop and keep C#: at that point only trials are lost.

### Phase 1: the shared core

1. Workspace, CI on Windows, macOS and Linux (free for this public repository), size and licence checks. The repository has no CI today. `PLAN.md` still says that macOS and Linux are not included; that line changes here.
2. A small C# tool in the test project writes reference files from 1.6.1: settings, layouts of all bars, painted overlays, GIFs, frame slots, mixed sound.
3. Port in this order, each with its tests: geometry and pixels → canvas and icons → selection, shapes, history → overlay controller and painter → settings, shortcuts, texts → recording logic and GIF. The Windows key codes that the controller uses today become a neutral `Key`.

**Done when** the core's tests pass on all three systems, its output equals the reference files (drawn edges within a tolerance, because the anti-aliasing is another one), and a clip of recorded mouse and key input leads to the same calls as in C#.

### Phase 2: Windows, up to 1.6.1

1. Shell: tray, menu, shortcuts and the `PrtSc` hook, single instance and taking over from 1.6.1, settings and start window, start with Windows.
2. Overlay window, capture, window list, UI Automation, input methods, clipboard, export, pins.
3. Recorder: MP4 on the GPU and in memory, sound, pointer, clicks, clock, GIF, all endings in `PLAN.md`.
4. Side by side with 1.6.1: the tests, the theme and language checks, the real exe on a real screen, all numbers of section 7.

**Done when** every row of section 7 holds and the owner has used it for some days. Then it is released as 2.0.0 for Windows, first as a pre-release, and the C# code leaves `master`; the tag `v1.6.1` keeps it.

### Phase 3: macOS

1. Painted window, screen, text, menu bar, shortcut, permission guide for the first start.
2. Clipboard, export, pins, settings window, start at login, window list, Accessibility regions.
3. Recorder: ScreenCaptureKit → Metal → `AVAssetWriter` in fragments, computer sound and microphone, pointer and clicks, clock, pauses, GIF.
4. `.app`, signature, notarization, disk image, all built by CI.

**Done when** the ✔ and ◐ cells of the macOS column work on a real Mac and its numbers in section 7 hold.

### Phase 4: Linux

1. Portal layer that works on both desktops: picture, shortcuts, screen cast, notifications, file dialog; tray; `snaplite --capture` for desktops without the shortcut portal.
2. Overlay and pins on GNOME, then layer-shell and the window list on KDE.
3. Painted settings window, typing through the system's input method.
4. Recorder: PipeWire → GStreamer. The encoder is chosen by encoding one test frame, because a stand-in like Fedora's looks like an encoder but writes nothing. Pictures work without GStreamer.
5. `.deb`, `.rpm` and an archive. The `.desktop` file has to be installed, because portals recognise the app by it.

**Done when** the KDE and GNOME columns work on freshly installed Ubuntu 26.04 and Fedora 44.

### Phase 5: release for all three

Texts that name Windows things (taskbar, "Start with Windows", Media Foundation) in a version for each system and language; README, website and downloads for three systems; new demo clips; one release with all files and their SHA256.

Phases 3 and 4 do not depend on each other and can swap places, for example if there is no Mac yet.

## 6. Working on it

- The code lives in `rust/` on `master` and arrives in small pull requests. A branch kept for the whole port would drift away from fixes.
- During phases 1 and 2 the C# app gets fixes only. Every new feature would have to be written twice.
- A fix in C# comes with a test, and that test is ported too.

## 7. Numbers that must hold

Compared with 1.6.1 on the same machine, in alternating runs. The macOS and Linux columns are targets **[estimate]**, fixed after phase 0.

| | Windows today | Windows, Rust | macOS | Linux |
|---|---|---|---|---|
| Download | 2,387,456 bytes | ≤ 2,400,000 | ≤ 5 MB | ≤ 6 MB |
| Memory while waiting, after start at login | 3.34–3.56 MB private (1.5.0) | ≤ 3.6 MB | ≤ 20 MB | ≤ 15 MB |
| CPU while waiting | 0 | 0 | 0 | 0 |
| First paint of the overlay, without the capture | 6.1–11.4 ms at 5120×2626 | not slower | – | – |
| Key to overlay | set by the capture call, varies with the load | not slower | ≤ 150 ms | ≤ 250 ms (the portal writes a file first) |
| Repaint while dragging | 1.1–1.2 ms on average, 2.7 ms at most | not slower | ≤ 4 ms | ≤ 4 ms |
| Frames dropped, 1080p at 30 fps, 30 s | 0 | 0 | ≤ 1% | ≤ 1% |
| CPU of the recorder, 1080p30 with sound | 8.7–8.9% of a core | not more | measure | measure |
| Tests | 235 pass | none lost without a reason written down | shared ones + own | shared ones + own |

Phase 0.1 **[measured]** on 2026-12-24: the real exe on a 3840×1906 screen over Remote Desktop, six rounds each, driven by posted messages (a selection dragged over most of the screen, then a line drawn).

| | 1.6.1 | Rust, so far |
|---|---|---|
| Exe | 2,387,456 bytes, everything | 704,512 bytes, without tray, settings, pins and recorder |
| Private memory while waiting | 3.41 MB | 1.67 MB, without a tray icon |
| … with the overlay open | 44.3 MB | 37.7 MB |
| … waiting again after six captures | 12.9 MB | 3.9 MB |
| First paint, without the capture | 32–56 ms, median 35 | 27–41 ms, median 33 |
| Repaint while dragging | 3.2–3.8 ms on average, 18–26 ms at most | 1.8–2.0 ms on average, 14–23 ms at most |
| PNG of windows full of text | 190 ms, 412,956 bytes | 27 ms, 442,431 bytes |
| PNG of a picture | 234 ms, 1,515,469 bytes | 49 ms, 1,101,692 bytes |
| JPG at 90 of the same two | 37 and 49 ms | 68 and 63 ms |

The whole Windows app **[measured]** on 2026-12-24 on the same screen. Recordings: 640×360 points made into 1080p at 30 fps with the sound of the computer, 8 s each, the two versions in turns.

| | 1.6.1 | Rust |
|---|---|---|
| Exe | 2,387,456 bytes | 1,180,160 bytes |
| Private memory while waiting, after start at login | 3.56–3.58 MB | 1.80–1.82 MB |
| … after the start window was shown | – | 2.35 MB |
| Private memory of the recorder | 209–212 MB, most of it the driver of the encoder | 204–207 MB |
| Processor cycles of the recorder, five rounds | 167–191 million a second, median 189 | 178–223 million a second, median 191 |
| Its share of a core as Windows samples it, seven rounds | 3.1–8.0%, median 5.3% | 6.1–10.4%, median 7.6% |
| Frames dropped | 0 | 0 |

The cycles are the better measure: Windows samples the share of a core at its clock ticks, which misses short work. Most of them go to threads of the encoder's driver; those of SnapLite itself (picture, sound, pointer) took 62 and 65 million a second in one round.

## 8. Risks

| Risk | What is done about it |
|---|---|
| Faults that were solved in the Windows recorder come back | Port together with their tests; compare decoded videos of both versions |
| No Mac, or only for a short time | CI builds and runs the shared tests on macOS; permission, overlay, typing and sound need a person at a Mac. Without one, phase 3 waits and Linux comes first |
| Without a paid Apple signature, every update [most likely loses](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements) the Screen Recording permission, and the first start needs a detour through the system settings | Decision 3 |
| Linux desktops change what they allow with every version | Two named distributions, the portal as the base, private interfaces of KDE only as an extra |
| The port stops half-way | Phase 2 stands on its own: a finished Windows app on a core that is ready for the others |
| The app gets heavier crate by crate | Size limit and list of dependencies are checked by CI |

## 9. Decisions for the owner

| # | Decision | Recommendation |
|---|---|---|
| 1 | Port everything, or keep C# for Windows | Port everything (decided) |
| 2 | A Mac to test on | Settled. Still to be checked: Apple silicon with macOS 15 or later |
| 3 | Apple Developer Program, [99 USD a year](https://developer.apple.com/programs/whats-included/) | Settled |
| 4 | macOS or Linux first after Windows | macOS: fewer differences and one desktop instead of several |
| 5 | New features meanwhile | Fixes only until 2.0.0 |

## 10. State

| Phase | Done | Open |
|---|---|---|
| 0.1 | all | |
| 0.2, 0.3 | | all |
| 1 | `snaplite-core`. CI (`.github/workflows/rust.yml`), started by hand: Windows, Linux and the licences pass for `0b74ebb` | The run on macOS was cancelled, so nothing is known about it. Pictures of 22 overlay states were compared with those of the C# version by hand, not by files in the repository |
| 2.1 to 2.3 | everything that 1.6.1 does | |
| 2.4 | On one PC with Windows 11, one screen and an NVIDIA encoder: tests, looks, and the real exe driven by messages | Use by the owner. Windows 10, several monitors, a microphone, encoders of Intel and AMD, a real press of `PrtSc`, taking over from 1.6.1, longer recordings |

The app uses the window classes, the shortcuts and the `settings.ini` of 1.6.1, so only one of the two runs at a time.

One GIF of 17 showed a picture that stood still although the screen moved. It was made right after the audio service of Windows had started, and did not happen again.

To compare the looks with the C# version, see `rust/crates/snaplite/src/platform/windows/looks.rs`.

Before a release: a file with the licences of all crates goes with the app (MIT and BSD ask for it, and the JPG encoder for a line naming the Independent JPEG Group).
