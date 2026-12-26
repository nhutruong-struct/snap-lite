# SnapLite on macOS: plan

Phase 3 of [PLAN-RUST.md](PLAN-RUST.md), to be done on a Mac. Written on 2026-12-25, before any code for macOS existed. Windows and Linux are done and are the example to follow.

Marks: **[checked]** looked up in Apple's documentation or on docs.rs on 2026-12-25; **[try]** has to be tried on a real Mac before anything is built on it.

## 1. In short

1. **Only the layer for the system is missing.** Drawing, tools, bars, settings, texts, GIF, MP4 and the state of a recording are in `snaplite-core` and in the shared files of `snaplite`. What macOS needs is a folder `rust/crates/snaplite/src/platform/macos/`, about as large as `platform/linux/`.
2. **Start from `platform/linux/`, not from `platform/windows/`.** It uses more of what is shared: the painted settings window, the MP4 writer, the control of the recorder.
3. **Always run the `.app`, never `cargo run`.** macOS gives permissions to a signed app. A program started from a terminal asks in the name of the terminal.
4. **Six steps**, each with something to try at its end. Step 1 answers the questions that could change the design.

Supported: macOS 15 or later on Apple silicon.

## 2. Getting the Mac ready

| What | Why | How |
|---|---|---|
| Xcode, opened once | Linker, certificates, `notarytool`, the tool for icons | App Store, then `sudo xcodebuild -license accept` |
| Rust 1.99 or later | The language | https://rustup.rs |
| A certificate "Apple Development" | A stable signature. Without it every build is another app to macOS, and the permissions are lost each time | Xcode > Settings > Accounts > Manage Certificates |
| A certificate "Developer ID Application" | Only for step 5, to give the app to others | The same place |

```sh
git clone --branch nhutruong/rust-port https://github.com/nhutruong-struct/snap-lite.git
cd snap-lite/rust
cargo test
```

macOS was written on a branch of its own, `nhutruong/macos`, which has gone into `nhutruong/rust-port`. 2.0.0 is released for all three systems together.

`cargo test` runs the tests of the core. Nobody has run them on macOS yet, so a failure there is the first thing to look at. The program itself only prints that it does not run on this system.

The other two systems can be checked from the Mac, because checking does not link **[try]**:

```sh
rustup target add x86_64-pc-windows-msvc x86_64-unknown-linux-gnu
cargo clippy --all-targets --target x86_64-pc-windows-msvc -- -D warnings
cargo clippy --all-targets --target x86_64-unknown-linux-gnu -- -D warnings
```

Do that after every change outside `platform/macos/`.

## 3. What is there, and what to write

`main.rs` and `platform/mod.rs` list the systems in `cfg` lines: add `target_os = "macos"` to them, also for `settings_view` and `regions`. The shared code asks a system for this, and for nothing else:

`app::{soon, report_recording, on_recording_changed, save_settings}`, `overlay::{is_open, open, close, Purpose}`, `run`, `local_time`, `own_program`, `show_file`, `settings_folder`, `pictures_folder`, `videos_folder`, and `install_for_tests` for tests.

| File in `platform/macos/` | Follow | With |
|---|---|---|
| `mod.rs`: start, folders, clock | `linux/mod.rs` | `~/Library/Application Support`, `~/Pictures`, `~/Movies` |
| `app.rs`: menu, captures, saving | `linux/app.rs` | nothing of the system; most of it can be taken as it is |
| `event_loop.rs`: `post`, `Timer` | `linux/event_loop.rs` | the main queue of `dispatch2`, `NSTimer` |
| `text.rs`: the letters | `linux/text.rs` | CoreText into an 8-bit grey picture |
| `screen.rs`: displays, picture, windows | `linux/screen.rs` | `SCScreenshotManager`, `CGWindowListCopyWindowInfo` |
| `permission.rs` | none | `CGPreflightScreenCaptureAccess`, `CGRequestScreenCaptureAccess` |
| `view.rs`: a view that is painted, and tells about mouse, keys and text | `windows/overlay.rs`, `linux/input_method.rs` | `NSView` with `NSTextInputClient` |
| `keys.rs` | `linux/keys.rs` | `NSEvent` |
| `overlay.rs` | `linux/overlay.rs` | one `NSPanel` per display |
| `pane.rs`, `pin.rs`, `dialog.rs` | the same in `linux/` | `NSPanel`, `NSAlert` |
| `settings_window.rs` | `linux/settings_window.rs` | `NSWindow` around the shared `settings_view.rs` |
| `tray.rs` | `linux/tray.rs`, `linux/menu.rs` | `NSStatusItem`, `NSMenu` |
| `hotkeys.rs` | `windows/main_window.rs` | `RegisterEventHotKey` |
| `clipboard.rs`, `files.rs`, `notifications.rs` | the same in `linux/` | `NSPasteboard`, `NSSavePanel`, `NSOpenPanel`, `NSWorkspace`, `UNUserNotificationCenter` |
| `regions.rs`: the trait `Parts` of the shared `regions.rs` | `linux/regions.rs` | Accessibility: `AXUIElement` |
| `autostart.rs`, `single_instance.rs`, `appearance.rs`, `crash.rs` | the same in `linux/` | `SMAppService`, `NSRunningApplication`, `NSAppearance` |
| `recording/recorder.rs`, `session.rs`, `countdown.rs`, `discard.rs`, `tip.rs` | the same in `linux/recording/` | without what is there for Wayland; the bar never has to hide |
| `recording/source.rs`, `audio.rs`, `clicks.rs` | the same in `linux/recording/` | `SCStream`, a global monitor for the mouse |
| `recording/writer.rs` | `linux/recording/writer.rs` | VideoToolbox and AudioToolbox, then the shared `Mp4Writer` |

Crates **[checked]**: `objc2` 0.6.5, `block2` 0.6.2, `dispatch2` 0.3.1, and at 0.3.2 `objc2-foundation`, `-app-kit`, `-core-foundation`, `-core-graphics`, `-core-text`, `-core-media`, `-core-video`, `-screen-capture-kit`, `-video-toolbox`, `-audio-toolbox`, `-core-audio-types`, `-av-foundation` (only to ask for the microphone), `-application-services`, `-service-management`, `-user-notifications`, `-io-kit`. All offer MIT. Pin them with `=`, switch the default features off and name the ones in use: it keeps the build short.

`RegisterEventHotKey` is not in `objc2-carbon` **[checked]**. Declare it by hand, with `InstallEventHandler` and `UnregisterEventHotKey`, in an `extern "C"` block for the framework `Carbon`.

## 4. Decisions

| Decision | Reason |
|---|---|
| **One overlay, one panel per display.** All of them show parts of the same `Overlay` and forward to it | With separate Spaces for displays, which is the default, a window is shown on one display only |
| **One space of pixels for all displays**, made by SnapLite: the main display at 0,0, each other one at the edge where it touches in points, as large as its own pixels. A pure function with tests | macOS counts in points, and displays differ in pixels per point; the core counts in pixels. Every `Rect` that leaves `screen.rs` is in this space, also the area sent to the recorder |
| **Pictures in sRGB**: ask ScreenCaptureKit for it and give every window that colour space | The colours of the tools and the colour that `C` copies mean the same as on the other systems. Very bright colours of the display are cut off |
| **Overlay as a panel that does not activate the app** (`NonactivatingPanel`, `canBecomeKeyWindow`), at the level of a screen saver, in all Spaces and beside full-screen apps | The app in front keeps its focus, and its open menus stay in the picture |
| **Views painted into two or three `IOSurface`s of their own** (`frames.rs`), which are the contents of their layers. Not in `drawRect`, as it was at first | macOS keeps every part that was drawn there: an overlay took 1.2 GB after a second of dragging, and 630 MB were still held after it had closed. Now 218 MB, and 31 MB afterwards |
| **Settings and start window painted by SnapLite**, not AppKit controls as PLAN-RUST.md has it | They exist since Linux, look the same everywhere and are tested |
| **Menu of the system** with the icons of SnapLite as templates | It is what every Mac app has, and it needs no code for looks |
| **A click on the icon opens the menu.** While recording it stops, and a right click opens the menu | The first is the habit on a Mac, the second is what the other systems do |
| **Shortcuts: `⇧⌘2` area, `⇧⌘1` screen, `⌃⇧⌘2` record, `⌃⇧⌘1` pause** | Macs have no `PrtSc`. The system has 3 to 6 with these keys, not 1 and 2. As on Windows, `Ctrl` more turns the picture into a video |
| **`settings.ini` keeps its names**: `Win` is `⌘`, `Alt` is `⌥` | One format. Only what is shown changes |
| **Video by `VTCompressionSession`, sound by `AudioConverter`, file by the shared `Mp4Writer`**, not `AVAssetWriter` | What was recorded still plays when the recorder is killed. Apple [names QuickTime files for that](https://developer.apple.com/documentation/avfoundation/avassetwriter/moviefragmentinterval) and does not say it of MP4; and [the class that takes pictures there](https://developer.apple.com/documentation/avfoundation/avassetwriterinputpixelbufferadaptor) is deprecated in macOS 27 **[checked]** |
| **`SCStream` puts the newest picture aside, and `session.rs` takes it at every slot of the frame rate**, as with PipeWire on Linux | macOS sends a picture only when something changed. The clock, pauses and missed slots are solved and tested that way |
| **The pointer comes from ScreenCaptureKit; rings, click sounds and the time from SnapLite** | They look as on the other systems. Copying a frame to draw on it costs little on Apple silicon; measure it |
| **Videos of an area on two displays show the one with more of it** | A stream has one display. Say so in the README |

## 5. What bites

Permissions and signature
- **Which app asks** is decided by who started the process. Start the app with `open`, also from a script or from an assistant, or the permission goes to the terminal.
- **Screen Recording works only after a restart of the app.** macOS offers it itself; the start window has to say it too.
- **macOS asks again from time to time** whether the app may go on seeing the screen, [about once a month](https://9to5mac.com/2024/08/14/macos-sequoia-screen-recording-prompt-monthly/). The way out is [an entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.persistent-content-capture) that Apple gives to apps for remote desktops only **[checked]**. Say it in the README.
- **The microphone** needs `NSMicrophoneUsageDescription` in `Info.plist`, or the app is ended, and with the hardened runtime also the entitlement `com.apple.security.device.audio-input` **[checked]**.
- **`UNUserNotificationCenter` throws without a bundle.** Tests and `--version` run without one: look at the identifier of the main bundle first.
- To see the first start again: `tccutil reset ScreenCapture io.github.nhutruong-struct.SnapLite`.

Windows and input
- `NSWindowSharingNone` [hides nothing any more](https://developer.apple.com/documentation/appkit/nswindow/sharingtype-swift.enum/none) **[checked]**. The bar is left out of videos by the filter of the stream.
- `cursorUpdate` is not sent to tracking areas with `activeAlways` **[checked]**. Set the pointer when the mouse moves.
- While dragging, events go to the panel where the button went down. Take the place of the mouse from `NSEvent.mouseLocation` and find the display.
- Points begin at the bottom left in AppKit, but at the top left in CoreGraphics, ScreenCaptureKit and Accessibility. Turn them around in one place only.
- `⌘` with a letter arrives in `performKeyEquivalent:` first. Without a menu for Edit, `⌘C`, `⌘V`, `⌘A` and `⌘Z` do nothing unless the view takes them there.
- **Letters are shortcuts while nothing is typed.** Then keep them away from the input method, or Telex and Japanese swallow them. While typing, everything goes through `interpretKeyEvents:`.
- Tools such as OpenKey and EVKey correct a word by sending backspaces and then a key event that carries a text of its own **[try]**. Take the text of such an event, never the letter of its key code.
- Letters for shortcuts come from `charactersIgnoringModifiers`; if that is not a Latin letter, from the key code.
- The menu of the icon fades out. Wait as `FADE_TIME` in `linux/app.rs` does before a capture.

Pictures and videos
- `now()` has to be `clock_gettime_nsec_np(CLOCK_UPTIME_RAW)`. It is the clock of the times that ScreenCaptureKit gives; `CLOCK_MONOTONIC` also counts sleep.
- Rows of an `IOSurface` or `CVPixelBuffer` are longer than the picture is wide. Use its bytes per row.
- `SCStreamErrorCode.UserStopped` means that the user pressed Stop in the menu bar of the system **[checked]**. Save the video as usual; it is no error.
- Do not raise `queueDepth` above 8 **[checked]**, and give pictures back quickly: a stream without free ones stands still.
- What `Mp4Writer::describe` wants: for H.264 the content of `avcC`, which is among the extensions of the format description of the first encoded frame; for AAC two bytes, `11 90` for the usual profile with 48 kHz and two channels. The cookie of `AudioConverter` is not that, but a box around it.
- While another program records the screen, as the recorder of macOS does, the hardware encoder gives SnapLite nothing back, or a picture a second, until that program ends **[checked]**. Without a picture after half a second, the encoder on the processor takes over; it keeps some 15 pictures inside, so it needs copies. Later in a file that is impossible, so the recording ends after 5 seconds and says why. Never wait for `CompleteFrames` without a limit. Test: `other_recorder`.
- The encoder for AAC puts silence in front, about 44 ms. Leave it out, or the sound comes late. Test: a click with ring and click sound, looked at frame by frame.
- Sound of the computer comes with one buffer per channel, the mixer wants them interleaved. The microphone may have another rate or one channel only.
- Pictures from a Retina display need their resolution in the file (`pHYs`, 144 dpi) and on the clipboard, or other apps show them twice as large.

## 6. Steps

A step is done when its checks pass. Commit after each one. CI is started by hand, once, before the merge.

### Step 1: an overlay that opens from a shortcut

1. `tools/macos/run.sh`: builds, puts `SnapLite.app` together in `rust/target/`, signs it with the development certificate and opens it. `Info.plist` with `CFBundleIdentifier` `io.github.nhutruong-struct.SnapLite`, `LSUIElement`, `LSMinimumSystemVersion` 15.0, `NSMicrophoneUsageDescription`, the version from `Cargo.toml`. An underscore, as in the id on Linux, is not allowed there.
2. `mod.rs`, `event_loop.rs`, `text.rs`, `screen.rs`, `permission.rs`, `keys.rs`, `view.rs`, `overlay.rs`, an icon in the menu bar with Capture and Exit, `hotkeys.rs`.
3. A second process with `--recorder` that records ten seconds of the screen with sound of the computer, as a trial only.

Questions that this step answers. Write the answers here:

| | Question | If not |
|---|---|---|
| 1 | Does a process that the app starts share its permission for the screen and the microphone? | The recorder becomes a part of the app process, or a helper with a signature and a permission of its own |
| 2 | Does the overlay cover the menu bar, the Dock and full-screen apps, on every display, without activating the app? | Activate the app while the overlay is open, and give the focus back to the app before |
| 3 | Can the pointer be changed while another app is active? | The same |
| 4 | Does Vietnamese work in a text on the picture, by the Telex of macOS and by a tool such as OpenKey? Japanese? | It has to; see section 5 |
| 5 | How long from the shortcut to the overlay, and how long a repaint while dragging? Targets: 150 ms and 4 ms | Keep a stream or the list of displays ready; layers with an `IOSurface` per tile |
| 6 | Does ScreenCaptureKit enlarge a small area to the size of the video, and is text sharp? | `VideoPlan::not_enlarged`, as on Linux |
| 7 | Is the recorder a separate app in the list of ScreenCaptureKit, so that its bar can be left out while pins stay in the video? | Leave out single windows by their numbers |
| 8 | Do permissions survive a new build with the same certificate? | Look at the signature first: `codesign -d -r- SnapLite.app` |

Answers, from macOS 27.3.1 on two displays (4K and 3024 x 1964, both with two pixels for each point). Mouse and keys were events that
the app sent to its own windows, except where it says otherwise:

| | Answer |
|---|---|
| 1 | Yes for the screen and the sound of the computer: the recorder process asks for nothing of its own. The microphone is asked for once, in the name of SnapLite |
| 2 | Yes for the menu bar, the Dock, both displays and a full-screen window of SnapLite itself. The app in front stays the one in front. Open for the full-screen window of another app |
| 3 | Yes. Open: whether the arrow stays for longer than a moment when the mouse comes to a display whose panel does not have the keys |
| 4 | The calls and keys that input methods send work: drafts, replacing letters that are there already, and backspaces followed by a key with a text of its own. Open: typing by hand with the Telex of macOS, OpenKey and Japanese |
| 5 | 117 to 186 ms, mostly below 150; 206 ms and more for the first one after the start. A repaint takes 1.7 to 5.4 ms on average, up to 13 ms when much changes. Measured again in step 4: `drawRect` was fast enough but held far too much memory, see section 4 |
| 6 | Yes: 600 x 340 pixels became 2400 x 1360, and text is as sharp as it can be. `not_enlarged` is not needed |
| 7 | No. The recorder has its own line in the list, but macOS tells apps apart by their bundle id: leaving out the recorder left out all windows of SnapLite, so pins would be missing. The bar is left out as a single window by its number, which works |
| 8 | Yes, over many builds |

**Done when** the questions are answered, and on the real screen an area can be chosen, drawn on, typed on and copied.

### Step 2: everything about pictures

1. Selecting a window by a click; the parts of an app through Accessibility. SnapLite asks for that only when the user wants it, never at the start.
2. Clipboard, saving with and without a dialog, PNG and JPG, notifications with a click that shows the file, pins, delayed capture, the full screen with and without menu bar and Dock, the pointer in the picture.
3. Texts for macOS in the core, and `⌘C` and `⌘S` in the menu of a pin. `strings.rs` knows two kinds of systems, Windows and others; many texts for "others" speak of panels and desktops. It needs a third: menu bar and Dock, System Settings > Privacy & Security, `/Users/me/Pictures`, `⌘Z` instead of `Ctrl+Z`. `Hotkey` gets a text for people (`⇧⌘2`) beside the one for the file (`Shift+Win+2`). Default shortcuts in `Settings::new`.

**Done when** the list in section 7 passes for pictures.

### Step 3: the shell

1. The whole menu, settings and start window, light and dark, three languages. `settings_view.rs` asks for `ctrl` where it means the key for commands: that is `⌘` here.
2. The start window gets a row for a missing permission, with a button that opens the right page of System Settings.
3. Shortcuts: taken ones are reported, the pause shortcut is held only while recording.
4. Start at login, without the start window then **[try]** how the app knows. One copy only: a second start opens the window of the first (`applicationShouldHandleReopen:`), also for a copy in another folder.
5. Crashes: written to `error.log`, and told by a second process, as on Linux.

**Done when** a new user account on the Mac gets from the first start to the first picture without help, and the app waits with 0% CPU and at most 20 MB (`footprint SnapLite`).

### Step 4: recording

1. `source.rs`, `writer.rs` and `session.rs`: H.264 at 30 and 60 fps, constant quality (`kVTCompressionPropertyKey_Quality`), a key frame every two seconds, no reordering, colours marked as BT.709.
2. Sound of the computer and the microphone through the shared mixer.
3. Bar, countdown, discard question, pause, rings, click sounds, time in the picture, GIF.
4. Endings: Stop in the bar, by shortcut, by the icon, by the system; a display that goes away; a full disk; a recorder that is killed; the app that is closed.
5. Keep the Mac awake while recording (`beginActivityWithOptions:reason:`).

**Done when** the list in section 7 passes for videos, and 30 s of Full HD at 30 fps lose at most 1% of the frames.

### Step 5: an app for others

1. `tools/macos-package.py`: release build with `MACOSX_DEPLOYMENT_TARGET=15.0`, `.app`, signature with Developer ID, hardened runtime, entitlements and time stamp, `.dmg` with `hdiutil`, `notarytool submit --wait`, `stapler staple`.
2. The icon. `app.ico` ends at 256 pixels and fills the whole square; macOS wants 1024 and its own shape, and since version 26 [puts icons of other shapes on a grey one](https://heise.de/-11075561). Draw it anew with the geometry in `tools/make-icon.ps1`.
3. Credentials stay out of the repository and out of logs. The owner stores them once with `xcrun notarytool store-credentials`, and the script only knows the name of that profile.

**Done when** the `.dmg`, downloaded with a browser to a Mac or an account that never had SnapLite, opens without a warning that needs a detour.

### Step 6: all three together

1. `tools/third-party.py`: add `aarch64-apple-darwin` and write `THIRD-PARTY.txt` anew. `rust.yml`: the size limit for macOS is there already; correct the comment at its top.
2. README in both languages: installing, permissions, shortcuts, limits. PLAN-RUST.md: state and numbers.
3. CI once by hand. Merge only when all jobs pass.
4. On Windows and Linux: the tests again, and a look at the settings, if shared code has changed.

## 7. To try by hand

Ticked is what the real app was seen to do on one Mac with macOS 27.3.1, driven by a program and not by hand; a few points say what is still missing.

Pictures
- [ ] Retina display alone, with another one beside it, the other one with 1 pixel per point, above and to the left
- [ ] Over a full-screen app, over an open menu, on a second Space
- [ ] Every tool, undo, redo, Copy, Save, Pin, `Esc` at every stage
- [ ] Vietnamese by the Telex of macOS and by OpenKey or EVKey, Japanese; clicking elsewhere in the middle of a word keeps it exactly once
- [ ] Letters as shortcuts while one of these is switched on and nothing is typed
- [ ] Pasting into Notes, Pages, a browser and a chat: right size, right colours
- [ ] Saving into Pictures, and into Desktop, for which macOS asks once
- [ ] Without permission for the screen, and after it was taken away while SnapLite runs

Videos
- [x] MP4 at 30 and 60 fps, GIF; a small area, the whole display, an area over two displays
- [ ] The pointer moves evenly; a pin is in the video. The bar, its hint and the question are not
- [ ] Both sounds at once; without permission for the microphone; headphones that come and go. Each of them alone works
- [ ] Sound and picture together at the end of ten minutes too. After 30 s they are, within 15 ms
- [x] Pause, go on, discard, countdown; the endings by the bar, the shortcut, a full disk, a killed recorder and closing the app
- [ ] The endings by Stop in the menu bar of the system and by a display that goes away
- [ ] The file plays in QuickTime Player, a browser and on Windows. FFmpeg reads it

Everything else
- [x] Second start, a crash and its report
- [ ] Start at login, update while it runs, sleep and wake, change of the displays

## 8. Numbers that must hold

| | Target | Measured | How |
|---|---|---|---|
| Program | ≤ 5 MB | 1.4 MB | `wc -c` of the release build |
| Memory while waiting | ≤ 20 MB | 13 MB after start at login; 25 to 31 MB once a window or an overlay was open | `footprint SnapLite` |
| CPU while waiting | 0 | 10 ms in 20 s, in which `footprint` stopped it twice | `ps -o time` before and after 20 s |
| Shortcut to overlay | ≤ 150 ms | 114 to 140 ms, 173 to 202 ms for the first after the start | `trace.rs`, "overlay visible" |
| Repaint while dragging | ≤ 4 ms | 4.2 to 4.5 ms on average, the first full paints included; 15 ms at most | `trace.rs` |
| Frames lost, 1080p at 30 fps, 30 s | ≤ 1% | 0 of 902 | `trace.rs`, "slots skipped" |
| CPU of the recorder, 1080p30 with sound | measure | 2.4 s in 30 s, 8% of a core; 61 MB | `ps -o time` |

The first capture and the repaints miss their targets by a little. Both were measured on two displays with 15 million pixels.

`trace.rs` writes to the file that `SNAPLITE_TRACE` names: `open --env SNAPLITE_TRACE=/tmp/snaplite.txt SnapLite.app`.

## 9. What only a person can do

- Create the certificates and store the credentials for `notarytool`.
- Allow Screen Recording, the microphone, Accessibility and notifications.
- Judge how typing, dragging and the pointer in a video feel.

## 10. State

All six steps are written. Tests and lints pass on the Mac, and lints for Windows and Linux too.

The `.dmg` of 2.0.0 was signed with Developer ID and notarized on 2026-12-25 by `tools/macos-package.py --notarize`. The answer of Apple is stapled to it, and Gatekeeper accepts the image, also when it is marked as downloaded, and the app inside. The app has been changed since then, as below, so a new one has to be made before the release.

Open:

| What | Who |
|---|---|
| The first start from the downloaded `.dmg`, on a Mac or an account that never had SnapLite: what step 5 is done with | a person |
| CI, once by hand before the merge. It never ran on macOS | the owner decides when |
| What is not ticked in section 7 | a person at the Mac |
| The website spoke of Windows and Linux only | corrected: macOS has a section of its own. It is published from `master`, so with the release |

The end-to-end test in `rust/crates/e2e` has 60 scenarios. On 2026-12-25, with the features of section 12 in [PLAN-RUST.md](PLAN-RUST.md), all of them passed on the Mac; the two that record sound ran just before the button for updates was added. A whole update was tried with a made-up release, also with a changed file, with an app signed by nobody, without a network and in a folder that cannot be written to: the app was replaced only in the first case. What the test found, and what is corrected:

- With a program for typing Vietnamese such as OpenKey, `R` after `A` did nothing and `W` chose a window: such programs replace the key by a letter. `vietnamese.rs` in the core finds the key behind it.
- The settings and the page about SnapLite came to the front without the keyboard. macOS refuses `activate` to an app in the menu bar.
- New shortcuts worked only after a restart if **OK** was clicked with the mouse. The same was wrong on Linux and is corrected there, but not tried yet.
- Dialogs opened behind the overlay, such as the one for where to save: `runModal` puts them on a level of its own.
- While a message waited for an answer, a shortcut opened an overlay that did nothing.

For later releases:

- The certificate "Developer ID Application" runs out on 2027-02-01. What was signed before stays valid because of its time stamp; what comes after needs a new certificate.
- The credentials for Apple are in the keychain of the Mac that made this one. On another Mac, store them again with `xcrun notarytool store-credentials`.

What the recorder taught:

- **Frames by the time of the display.** ScreenCaptureKit delivers a picture up to 9 ms after the display showed it, unevenly. The video is therefore made 20 ms late, and each frame takes the picture that was on the display at its moment. The first moment is put between two refreshes; otherwise movement stutters by chance.
- Asked for exactly as many pictures as the video has, ScreenCaptureKit leaves some out. It is asked for 120 a second.
- The list of sound buffers has to have exactly the size that macOS names; more room is an error (-12737).
- Without the marks of BT.709 on every picture, VideoToolbox converts the colours, and players on other systems show them too dark.
- On a display with 120 Hz an even movement of 60 pictures a second is still not always even in the video: up to a third of the frames of one recording at 60 fps showed the picture before or after. At 60 Hz it is even.

Browsers made from Chromium tell about the inside of a page only 2.5 s after the first question of every capture, because they are asked with `AXEnhancedUserInterface`, which is taken back when the overlay closes. Not tried: Safari and Firefox.
