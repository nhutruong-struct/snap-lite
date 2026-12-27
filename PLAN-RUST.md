# SnapLite in Rust, for Windows, macOS and Linux: plan

Status: approved by the owner on 2026-12-24, written against 1.6.1 (`5859757`). The Windows app is done and is version 2.0.0; on 2026-12-25 the owner decided to make it the official one and to remove the C# code. The Linux app followed on the same day; sections 3 to 5 keep the plan for it as it was, and [section 11](#11-linux-as-it-was-built) says what became of it. The macOS app is written too; [PLAN-MACOS.md](PLAN-MACOS.md) has its plan, its numbers and what is open. [Section 10](#10-state) says what is done and what is next. "Today" below means 1.6.1.

Marks: **[measured]** on this machine or counted in this repository; **[estimate]** not measured yet. A link is the source of what it stands on.

## 1. In short

1. **The whole app moves to Rust, in one code base.** What the app does (41% of today's lines) is written once; each system gets its own thin layer that calls its own APIs. No webview, no UI framework.
2. **Windows users gain nothing they would notice.** The app already calls Windows directly and is already small. The port pays off only through macOS and Linux. If those are not really wanted, stay with C#.
3. **The three versions will not be equal.** macOS can come close. On Linux, KDE can come close, while GNOME does not let an app see other windows or keep its recording bar out of a video (section 4).
4. **The Rust app replaces the C# one as 2.0.0.** The C# code is only at the tag `v1.6.1`. A fix for 1.6.x, should one be needed, starts there.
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
    e2e/                     tries the real app with mouse and keyboard, the same scenarios on every system
    snaplite/                the app: main, tray logic, recorder logic, and
      platform/windows/      Win32, GDI text, WGC, Direct3D, Media Foundation, WASAPI, UI Automation
      platform/macos/        AppKit, CoreText, ScreenCaptureKit, AVAssetWriter, Accessibility
      platform/linux/        portals, Wayland, X11 for pins, PipeWire, GStreamer
```

Two crates for the app, not one per system: the compiler already leaves out the other systems' folders, and `snaplite-core` cannot call a system by accident because it depends on none.

### What a platform layer provides

| Interface | Windows (as today) | macOS | Linux |
|---|---|---|---|
| **Painted window**: shows pixels, reports mouse, keys and typed text. The overlay, pin, recording bar, countdown, tooltip and discard dialog are all this one thing | Win32 window | `NSWindow` + `NSView`, text through `NSTextInputClient` | Wayland: layer-shell, or a full-screen window per monitor on GNOME |
| **Screen**: monitors, still picture, windows from front to back | GDI, `EnumWindows` | `SCScreenshotManager`, window list | Screenshot portal; window list only where the desktop gives one |
| **Regions** in an app | UI Automation | Accessibility API | AT-SPI, where the desktop tells where windows are |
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
| Select a part of an app | ✔ | ◐ after allowing Accessibility | ◐ not in browsers; apps made with Qt only while accessibility is on | ✘ |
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

**Done.** The plan was to let the owner use it for some days, then to release it as a pre-release and only then to remove the C# code. The owner chose to do all of it at once: 2.0.0 is a full release for Windows, and the C# code leaves `master` with it; the tag `v1.6.1` keeps it.

### Phase 3: macOS

How it is done, step by step, is in [PLAN-MACOS.md](PLAN-MACOS.md). Where the two differ, that one counts.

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
- New features go into the Rust app.
- Before a release, `rust/crates/e2e` runs on each system: `cargo run -p snaplite-e2e` takes the mouse and the keyboard and tries every feature, see [its README](rust/crates/e2e/README.md). A feature without a scenario fails `cargo test`. CI cannot run it: it needs a desktop that nobody uses.
- A fix for 1.6.x starts from the tag `v1.6.1` and comes with a test, and that test is ported too.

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
| Exe | 2,387,456 bytes | 1,186,304 bytes; 1,319,424 with what section 12 added |
| Private memory while waiting, after start at login | 3.56–3.58 MB | 1.80–1.82 MB, the same with section 12 |
| … after the start window was shown | – | 2.35 MB |
| … after running for 8.6 hours, on 2026-12-25 | – | 4.89 MB |
| CPU while waiting | 0 ms over 3 s (1.5.0) | 0 ms over 20 s |
| Private memory of the recorder | 209–212 MB, most of it the driver of the encoder | 204–207 MB |
| Processor cycles of the recorder, five rounds | 167–191 million a second, median 189 | 178–223 million a second, median 191 |
| Its share of a core as Windows samples it, seven rounds | 3.1–8.0%, median 5.3% | 6.1–10.4%, median 7.6% |
| Frames dropped | 0 | 0 |

The cycles are the better measure: Windows samples the share of a core at its clock ticks, which misses short work. Most of them go to threads of the encoder's driver; those of SnapLite itself (picture, sound, pointer) took 62 and 65 million a second in one round.

macOS **[measured]** on 2026-12-25, on an Apple silicon Mac with macOS 27.3.1 and two displays, 6864×2160 pixels together. How each number was taken is in [PLAN-MACOS.md](PLAN-MACOS.md#8-numbers-that-must-hold).

| | macOS | Target |
|---|---|---|
| The program | 1,374,752 bytes; `.dmg` 1.5 MB | ≤ 5 MB |
| Memory while waiting, after start at login | 13 MB | ≤ 20 MB |
| … with the overlay open | 218 MB | – |
| CPU while waiting | 10 ms over 20 s, the measuring included | 0 |
| Start of a capture to overlay | 114–202 ms; the first after the start is the slowest | ≤ 150 ms |
| Repaint while dragging | 4.2–4.5 ms on average, 11–15 ms at most | ≤ 4 ms |
| Frames dropped, 1080p at 30 fps, 30 s | 0 of 902 | ≤ 1% |
| CPU of the recorder, 1080p30 with sound | 8% of a core | measured |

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
| 5 | New features meanwhile | Fixes only until 2.0.0 (settled: the C# code is gone). On 2026-12-25 the owner asked for the features of section 12 before the release |

## 10. State

| Phase | Done | Open |
|---|---|---|
| 0.1 | all | |
| 0.2 | answered by step 1 of [PLAN-MACOS.md](PLAN-MACOS.md) | |
| 0.3 | answered by phase 4 itself: every cell "to be proven" was tried | |
| 1 | `snaplite-core`. CI (`.github/workflows/rust.yml`), started by hand: Windows, Linux and the licences pass for `0b74ebb` | The run on macOS never started, because GitHub had no machine free, so the workflow is untried there; on a real Mac the tests pass. Pictures of 22 overlay states were compared with those of the C# version by hand, not by files in the repository |
| 2.1 to 2.3 | everything that 1.6.1 does. Its tests are ported; only the one on how C# prints records has no counterpart | |
| 2.4 | On one PC with Windows 11, one screen and an NVIDIA encoder: tests, looks, and the real exe driven by messages | Longer use by the owner. Windows 10, several monitors, a microphone, encoders of Intel and AMD, a real press of `PrtSc`, taking over from 1.6.1, longer recordings |
| 3 | everything in [PLAN-MACOS.md](PLAN-MACOS.md), tried on one Mac by driving the real app; a signed and notarized `.dmg` | What section 10 there lists: a run of CI, the first start on a Mac that never had SnapLite, and what only a person can try |
| 4 | everything in section 11, tried by driving the real program with mouse and keyboard on Ubuntu 24.04: X11 with Openbox, KDE Plasma 5.27 and GNOME 46 on Wayland, at 100, 150 and 200% and with two monitors. `.deb`, `.rpm` and an archive, by `tools/linux-packages.py` | Real hardware, the encoders of graphics cards, Plasma 6, GNOME 48 and later, Fedora, Ubuntu 26.04. The `.rpm` was built, never installed. Parts of apps made with Qt 6. The names that KWin 6 has for things in `kwin_windows.js` were compared with its source, not tried |

The app uses the window classes, the shortcuts and the `settings.ini` of 1.6.1, so only one of the two runs at a time, and 2.0.0 offers to replace a running 1.6.1.

One GIF of 17 showed a picture that stood still although the screen moved. It was made right after the audio service of Windows had started, and did not happen again.

To compare the looks with 1.6.1 or between two versions, see `rust/crates/snaplite/src/platform/windows/looks.rs`.

The pictures of the interface in the demo video are drawn by `rust/crates/snaplite/src/intro_video.rs`, a test that is left out of every other run. It has the texts of Windows wherever it runs (`--cfg windows_words`), but the letters of the system that it runs on.

`THIRD-PARTY.txt` goes with every release, inside the Linux packages too: MIT and BSD ask for their texts, and the JPG encoder for a line naming the Independent JPEG Group. `tools/third-party.py` writes it, and CI fails when it is out of date.

## 11. Linux as it was built

| Part | How | Why not as planned |
|---|---|---|
| Windows | Own ones through X11 (`x11rb`); on Wayland through XWayland | One way for all desktops. On Wayland the overlay is a full-screen window that the desktop manages, which GNOME allows as well as KDE, so layer-shell gains nothing. Pins, the recording bar and the countdown can be put where they belong only through X11 |
| Text | Pango and Cairo of the desktop, loaded when the app starts | Already there on every desktop, with its fonts and its rules for missing letters; no text code in the app |
| Settings and start window | Drawn by SnapLite (`settings_view.rs`), from the same layout as on Windows (`settings_layout.rs`) | as planned |
| D-Bus | An own small client | The usual crate for it brings an async runtime |
| Pictures of the screen | X11: from the X server. KDE: from KWin at once, if the `.desktop` file is installed. Otherwise: the portal | KWin does not ask, does not put the mouse pointer in, and is faster |
| Windows of other apps | X11: from the window manager. KDE on Wayland: a small script inside KWin tells once for each capture, in 4 ms | GNOME tells nobody |
| Parts of an app | AT-SPI, on the bus that desktops have for screen readers (`linux/regions.rs`); how they are searched is the same as on Windows (`regions.rs`) | |
| Shortcuts | X11: grabbed. KDE: `kglobalaccel`. GNOME before 48: its own list of shortcuts, after a click of the user. Others: the portal. Nobody helps: the user binds `snaplite --capture` | The portal exists only on newer desktops, and KDE's own way needs no question |
| Typing | IBus and Fcitx through the portal of IBus. What is being typed is shown in the text and stays when the user goes elsewhere | |
| Recorder | A second process, as on Windows. X11: pictures from the X server; Wayland: ScreenCast portal and PipeWire. GStreamer only encodes | |
| MP4 | Written by SnapLite (`recording/mp4.rs` in the core), in pieces of a second | GStreamer's writer leaves nothing that can be played when the recorder is killed. Now all but the last second is there |
| Encoder | The first of NVIDIA, VA-API, x264 and OpenH264 that really encodes a frame; without any, VP8 in a WebM file | |

Measured on 2026-12-25 in a container, without a graphics card:

| | Linux | Target |
|---|---|---|
| The program | 2,127,040 bytes, `.deb` 0.8 MB; 2,269,208 and 0.9 MB with section 12 | ≤ 6 MB |
| Private memory while waiting, after start at login (KDE) | 1.2 MB, and 1.9 MB of it unchanged from the file | ≤ 15 MB |
| CPU while waiting | 0 ms over 20 s; never woken | 0 |
| Full HD at 60 fps by x264 | 421 frames, none skipped | ≤ 1% |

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

## 12. What is new in 2.0.0 beside the port

| What | Where | How, and why so |
|---|---|---|
| Watermark | `watermark.rs` | One text for pictures and videos, slanted by 30° and repeated, so that cutting an edge off does not remove it. White with a thin dark edge, both faint: it shows on every background |
| Shortcut on the desktop | `platform/*/desktop_shortcut.rs` | `.lnk`, a symbolic link, or a `.desktop` file. Nothing of the user with the same name is ever replaced. Desktops that show no icons do not offer it |
| Last area | `app/settings.rs` | Kept in `settings.ini`, one for pictures and one for videos. Chosen with `R`, not by itself: most captures are of something else |
| Dashed lines through the mouse, and a plus where they meet | `overlay/crosshair.rs` | Only while an area is chosen. SnapLite paints the plus and hides the pointer of the system meanwhile: it looks the same everywhere and never leaves the lines |
| Tick and cross | `overlay/shapes.rs` | Always green and red, whatever colour is chosen |
| Toolbar | `overlay/toolbar.rs`, `overlay/flyout.rs` | One row. Tools of a kind share a button that shows the one used last |
| Long screenshots | `scroll/` in the core, `scrolling.rs`, `platform/*/scroll_capture.rs` | The user scrolls; SnapLite only looks at the area about ten times a second. That needs no permission to control other apps and works in all of them |
| Updates | `app/update.rs` in the core, `update.rs`, `platform/*/replace.rs` | From a button on the page about the app, never by itself. See below |

How an update works: the `curl` that every system has asks GitHub for the latest release and loads the file, so the program needs no code for networks. The file has to have the SHA-256 that GitHub gives. On macOS the signature of the new app has to name the same developer, and Apple must have checked it. The exe for Windows and the files for Linux are not signed: whoever took over the account on GitHub could offer another one there. The program that runs is moved aside, the new one takes its place and is started with `--after` and the number of the old process; it waits for that to end and deletes the old one. When anything fails before that, everything is put back. `tools/try-update.py` offers a made-up release to a build for debugging. The names of the files in a release are part of this now: a release that names them differently cannot be loaded by older versions.

How two looks at the screen are joined: each row is reduced to the brightness of 64 parts. Parts that changed and that differ from the one above them are looked for at every distance. Rows that did not change at the top and the bottom are headers and footers. The new look takes over in the middle of what both show, which leaves out what floats at the edges. When nothing fits, the picture stays as it is and the bar asks the user to scroll back.

The Mac, Windows 11 and Linux ran this.

On Linux the end-to-end test ran in a container, on Ubuntu 24.04 with GNOME 46 on a virtual screen, not on a real computer. Both runs were on the code with the plus at the mouse and `other_recorder`. With X11 and one display: 59 scenarios passed, `second_display` was not tried (one display), `bar_over_video` does not apply (Linux leaves no window out of a picture) and `other_recorder` was skipped (no program that every Linux desktop has records the screen by a command). With Wayland and two displays: 53 passed, 7 were skipped for what GNOME on Wayland does not allow (windows, parts, long screenshots, clicks, the pointer in pictures, two for shortcuts of the app's own), and `bar_over_video` and `other_recorder` as on X11. There GNOME draws no pointer of its own over the open overlay, on both displays, and its arrow again once Escape closed it. `show_video` failed at first: the scene of the test stays on top, and GNOME on Wayland keeps a new Files window behind such a window, which SnapLite cannot change there; now the scene stops staying on top for it, as no window of a user does. It found these in the app:

- The encoders for videos were a constant, and each use of a constant may be another copy, so the one chosen was not found again by its address: "there is no encoder for this size" on some builds. They are a static now.
- On Wayland the overlay came back after the cancelled dialog for saving as a window in the free part of the screen, and covered only one of two displays. GNOME forgets what was asked about a hidden window: the overlay asks again when it shows.
- The shortcut did nothing while the dialog for saving was open, which on Wayland may be out of sight; now it withdraws the dialog and goes back to the overlay.
- The overlay opened by "Try it" in the start window did not get the keyboard on Wayland, so Escape did nothing.
- `wget`, used where there is no `curl`, refused the address of `tools/try-update.py`; it insists on HTTPS only for GitHub now, as `curl` does.
- SIGTERM, SIGINT and SIGHUP end the app as its menu does: a logout lost the choices made in the overlay, and a recording ends as a whole video, also when the recorder gets the signal too. Started with `nohup`, it goes on when its terminal closes.
- "Mouse pointer" in pictures is not offered where pictures never have it (GNOME on Wayland); what was chosen stays for X11.

Still untried on Linux: whether a program for packages opens with the `.deb` or `.rpm` that an update loaded. The container has none, and `xdg-open` does not say, so SnapLite tells that the package is in the Downloads folder.

On Windows 11, over Remote Desktop with one display at a scale of 200 %, the end-to-end test passed all its scenarios but `second_display`, which needs a second display. It found these in the app:

- Windows.Graphics.Capture hands a new picture at most every 16 ms by default, and with the time that a frame costs a video had about 36 frames a second. SnapLite asks for a third of a frame (5.6 ms at 60 frames a second). Without any wait, on a screen with 120 Hz or more, the two places of the pool would be full long before the next frame, and the newer pictures dropped. A picture that comes a little before its slot is waited for, instead of a slot being filled twice and the next one left out: 60 frames a second now, also over Remote Desktop.
- A recording that stopped by itself was told only in a notification, and Windows holds those back during a game or a presentation on the whole screen: the user would think that it still goes on. SnapLite shows a dialog then, on top but without taking the keyboard. Only for that: other warnings come right after the user did something, and stay notifications. Focus Assist and Do Not Disturb are not told to programs, so the dialog cannot come then. `recorder_killed` shows a window on the whole screen in front, which makes Windows hold notifications back, and so tries the dialog.
- UniKey, set to Telex, takes away the `R` after an `A` and sends a backspace and an `ả` instead, as letters without a key. The overlay drew with the wrong tool. It now finds the key behind what came at once, with `snaplite_core::vietnamese`, as on macOS.
- The shortcut on the desktop and the entry for starting with Windows follow the program that runs, as in 1.6: a newer version that the browser saved as `SnapLite (1).exe` is the one that starts with Windows from then on. Only a portable copy, with `settings.ini` next to it, such as the one that the test runs, leaves those of another program alone while that is still there.
- Once, a whole run of the test had an overlay that never got the keyboard, for ten minutes, in 50 scenarios, and Escape did not close it. The cause: the Start menu or the search was open. They keep the keyboard, and no window comes to the front meanwhile; the overlay gave up after two tries. A menu of another program and the list of hidden icons did no harm, as tried on purpose. Now the overlay closes the Start menu, the search and the panels of the taskbar with Escape when it opens (they are in the picture already), asks for the keyboard again twice a second and at a click while it shows, except from a dialog of SnapLite, and the trace says which window has it.

A whole update was tried with `tools/try-update.py`, from a 2.0.0 for debugging to a 2.0.1, with `settings.ini` beside the exe: it works, also when the exe has another name. While a video is recorded the button says that SnapLite is busy and changes nothing; after the video, the next click updates. A file that was changed and a server that does not answer leave the old program as it was, and write why into `error.log`. A folder that cannot be written is found before anything is loaded, and the button offers the release to download by hand. No `.old` or `.new` file stays behind.
