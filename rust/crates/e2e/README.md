# End-to-end test

Tries the real SnapLite the way a user does: it presses the shortcuts, drags the mouse, reads the clipboard, opens the files and looks
into the videos. The scenarios are the same on Windows, Linux and macOS. What a system does not support is skipped, with the reason.

| System | Driver | State |
| --- | --- | --- |
| macOS 15 or newer | `src/platform/macos.rs` | written and run |
| Windows 10 and 11 | `src/platform/windows.rs` | written and run on Windows 11 |
| Ubuntu LTS with GNOME | `src/platform/linux.rs` | written and run on 24.04 with GNOME 46, X11 and Wayland, on a virtual screen in a container |

Other Linux desktops are not tried here. The app may work there, but nothing says so.

## Run it

In the folder `rust`:

```bash
cargo run -p snaplite-e2e                 # everything
cargo run -p snaplite-e2e -- copy save    # only these
cargo run -p snaplite-e2e -- --list       # what there is, and what this system leaves out
cargo run -p snaplite-e2e -- --app PATH   # a finished app instead of one built now
```

**It takes the mouse, the keyboard and the clipboard.** Ask whoever uses the computer first, and let them be away from it. It begins ten
seconds after the start, and not at all if somebody touches the computer in that time, if the screen is locked, or if SnapLite runs
already. During a call, `--quiet` leaves out the two scenarios that would record what others say; without it nothing is tried then. Moving the mouse stops it. The clipboard is put back at the end.

It needs `ffmpeg` and `ffprobe` in the `PATH`. On macOS, the app that it runs in (such as Terminal) needs Accessibility and Screen
Recording, and SnapLite needs its own permissions once. Only the user can give them.

The exit code is 0 if nothing failed, 1 if something did, and 2 if nothing could be tried. The report and a folder for each scenario are
in `snaplite-e2e` in the folder for temporary files; after a failure `failed.png` there shows the screen. Those pictures can show what
the user has open, so they stay on the computer.

While it runs, do nothing else that keeps the computer busy, or videos miss frames.

## The rules

- **SKIP is only for what cannot work here**: `platform::missing` names a feature that the system or this computer does not have. A
  feature that is broken, or a permission that was not given, is a FAIL. Never skip a scenario to make a run green.
- **Everything has a scenario.** `src/coverage.rs` takes its lists from the code of the app: buttons, settings, controls of the windows,
  endings of a recording. A new one breaks `cargo test` until it names its scenario, or the reason why only a person can try it.
- **The settings of the user are not touched.** Each scenario has a SnapLite with a folder of its own, and closes only that one.
- **A scenario checks what came out**, not that nothing crashed: pixels, files, `settings.ini`, frames of a video.
- **Nothing is typed blindly.** `Stage::key` fails if SnapLite has no window, because the key would go to what the user has open.

## How it works

- `scene.rs` shows a window whose every pixel is known: squares of 20 pixels, and a counter that goes on 60 times a second. `picture.rs`
  and `video.rs` compare with it. A picture that is off by one pixel fails.
- `stage.rs` is what scenarios are made of: `start`, `capture`, `copy_and_compare`, `click_tool`, `film`. Each step waits for its result.
- `scenarios/` has the scenarios, and `scenarios.rs` the list with what each of them needs.
- `platform/` is all that differs between the systems. `none.rs` has every function with what it has to do.

To add a scenario, write a function in `scenarios/`, put it into `ALL`, and name it in `coverage.rs`.

## Write the driver for another system

Copy `platform/none.rs` to a file named after the system and name it in `platform/mod.rs`; `macos.rs`, `windows.rs` and `linux.rs` are
examples. In this order, each step can be tried before the next one:

1. `build`, `settings_file`, `desktop_shortcut`, `start`, `start_again`, `is_running`, `ask_to_close`, `kill`, `recorder_of`, `problems`,
   `quiet_seconds`, `is_microphone_used`, and `missing` for what the system cannot do.
2. `displays`, `photograph`, `show_scene`. `show_scene` fails by itself if the pixels are not those of the scene.
3. Mouse, keys and the clipboard. Now `copy`, `save` and `draw_keys` have to pass.
4. `windows`, `tray_icon`, `front_title`, `close_front_window`: now the pins, the settings and the menus.
5. `play`, `usage`, `record_beside`: now the videos and `resources`. Without a program that records the screen by a command,
   `missing` leaves out `Feature::OtherRecorder`.

Then run everything, and find out for each failure whether the driver, the scenario or SnapLite is wrong. Look at `failed.png` first. Fix
what is wrong there; do not make a check weaker to get past it. If SnapLite is wrong, fix the app and keep the scenario.

Use only crates that the app has too. After a change of `Cargo.toml` run `python3 tools/third-party.py` in the main folder.

### Windows

- **The app**: copy the `.exe` into a folder `SnapLite` beside the folders of the scenarios, with `settings.ini` beside it. SnapLite
  prefers that file to the one of the user. It is one folder for all scenarios because Windows 11 makes a new, hidden icon for each
  program that it has not seen. `start_again` starts that copy. `SNAPLITE_DESKTOP` points the desktop shortcut to the folder of the
  scenario, so the desktop of the user is not touched.
- **Pixels**: make the process aware of the DPI of each monitor (V2) before the first window, or all places are wrong at 150 %.
- **Mouse and keys**: `SendInput`. Places are 0 to 65535 over the whole virtual desktop (`MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`);
  `SetCursorPos` alone gives no movement to some windows. A letter that the keyboard has goes as its key, with Shift if it needs it
  (`VkKeyScanExW`): a pin enlarges on `VK_OEM_PLUS`, which `KEYEVENTF_UNICODE` never sends. Other letters go as `KEYEVENTF_UNICODE`. A
  window that runs as administrator gets nothing from a process that does not, so no such window may be in front.
- **Photograph**: `BitBlt` from the screen. SnapLite leaves its own bar out of captures, so the bar is not in it.
- **Windows of a process**: `EnumWindows`, visible ones only, with `DWMWA_EXTENDED_FRAME_BOUNDS`, without those that are cloaked.
  Shadows (`SysShadow`) and tooltips (`tooltips_class32`, and `SnapLite.Tip` of the recorder) are windows of the process too; leave them
  out, or the tip of a button is taken for the bar of the recorder.
- **The scene**: a `WS_POPUP` window with `WS_EX_TOPMOST | WS_EX_NOACTIVATE`. The part inside is a child window without a picture, which UI
  Automation sees.
- **The icon**: `Shell_NotifyIconGetRect` wants the window and the number that SnapLite gave it. The menu is on the right button; the
  left one captures an area. Windows 11 hides a new icon behind the arrow, and then gives the place of the arrow: `IsPromoted` in
  `HKCU\Control Panel\NotifyIconSettings` says whether it is hidden. Open the list with the arrow first. But while a notification of
  the app shows, and a little after, Windows puts the icon beside the arrow and gives its place: the driver keeps where the arrow was,
  so that it does not click the icon with the left button.
- **Programs for typing Vietnamese**: run `change_tool`, `whole_areas` and `text` with UniKey switched to Vietnamese (Telex) too. UniKey
  takes the key away and sends a backspace and the letter it made instead, as `VK_PACKET` and `WM_CHAR`: `ả` for `A` and `R`, `ư` for
  `W`. The overlay finds the key behind what came at once with `snaplite_core::vietnamese`, as on macOS. All three passed with UniKey.
- **The clipboard**: SnapLite writes only `CF_DIB`, 32 bits, from the bottom up. Read that.
- **Closing**: `WM_CLOSE` may only close a window; `ask_to_close` has to end the app as logging out does.
- `Feature::Mp4` is missing only in editions without Media Foundation (N), `Feature::Microphone` only without a microphone.
  `Feature::WarningWindow` is missing while Windows shows notifications: SnapLite tells of a recording that stopped by itself in one
  then, which no program can read. So `recorder_killed` shows the scene on the whole display, in front: Windows takes it for a game or
  a presentation, holds notifications back, and SnapLite shows its dialog. Only a scene on a whole display comes to the front; any
  other one leaves the keyboard where it is.
- **Remote Desktop** works, at 60 pictures a second too. Windows.Graphics.Capture waits 16 ms between pictures by default, which gave
  some 36 a second on the computer that was tried; SnapLite asks for a third of a frame, or `record_60` fails. Its display has 66
  refreshes a second: a scene that changed 60 times a second by a clock of its own showed up to a quarter of its pictures twice, so it
  now changes with each refresh.
- **The keyboard**: once, a whole run had overlays that never got the keyboard, and Escape did not close them: the Start menu was open,
  which keeps the keyboard. The overlay closes it now. `trace.txt` of a scenario says which window had the keyboard
  (`the keyboard is with ...`). A notification keeps it too when no other window is open, and Escape does not help there: SnapLite clicks
  into a window of its own, and has the keyboard up to a third of a second after its window shows. Wait for it before a key.

### Linux

- **One system**: Ubuntu LTS with GNOME. It has run so far only in a container, with GNOME Shell on a virtual screen (Xvfb for X11,
  `--headless --virtual-monitor` for Wayland): no real computer, no graphics card. Say in the report which release, which session
  (`XDG_SESSION_TYPE`) and how many monitors were tried. Read [Linux in the design notes](../../../PLAN.md#linux) first: it says how SnapLite works there.
- **The app**: set `HOME`, `XDG_CONFIG_HOME` and the other `XDG_…_HOME` to the folder of the scenario. `HOME` alone is not enough where
  the others are set. Leave `XDG_RUNTIME_DIR` as it is: the bus of the desktop is there.
- **X11 first**: XTest for the mouse and the keys, `GetImage` for the photograph. Letters that the keyboard does not have need a key that
  is mapped to them for that moment. On Wayland the windows of SnapLite are X11 windows too, through XWayland, so the way to find them is
  the same: the tree of windows with `_NET_WM_PID`.
- **Wayland**: XTest reaches no window there. The driver takes Mutter's own remote desktop (`org.gnome.Mutter.RemoteDesktop`, with one
  stream of `ScreenCast` per monitor for absolute positions) for the mouse and the keys, which asks nobody; the remote pointer is the real
  one, so switch the hot corner off (`enable-hot-corners false`) or the overview opens. Mutter drops characters that no key of its own
  has: those go to a spare key of XWayland, pressed by its number, never key 8, which Linux does not have. The windows come from
  `org.gnome.Shell.Eval`, which needs `gnome-shell --unsafe-mode`, as a computer for tests may have it; photographs from
  `org.gnome.Shell.Screenshot`, the time without input from Mutter's `IdleMonitor`. The shortcuts are `snaplite --capture` and the
  others, as a user binds them where GNOME gives apps none.
- **The questions of the desktop**: SnapLite asks once whether it may take pictures, and before each recording which screen to share. A
  thread of the driver answers both dialogs as a user would, by Shell Eval, and remembers when, so that `countdown` counts from the answer.
  These dialogs open behind windows that stay on top and without the keyboard. GNOME 46's portal crashes when a question for sharing the
  screen is withdrawn while it is open; GNOME starts it again.
- **The overlay dims everything** where there are no places of windows (Wayland): `magnifier` and `crosshair` compare with the dimmed
  scene there.
- **Skips**, as [the table in the design notes](../../../PLAN.md#what-each-system-allows) has them. On GNOME with Wayland: `PickWindows`, `PickParts`, `LongPictures`, `Clicks`,
  `PointerInPictures` (GNOME's pictures never have it, so SnapLite does not offer it) and `OwnShortcuts`. On X11 nothing of these.
  `BarLeftOut` everywhere on Linux: no window can be left out of the pictures of the screen, so the bar goes beside the area or hides.
  `Mp4` only where no encoder for H.264 is installed; SnapLite writes WebM then. On Ubuntu, `gstreamer1.0-plugins-ugly` has one.
- **Windows that stay on top** keep new windows of other programs behind them on GNOME Wayland, without the keyboard, and SnapLite, an
  X11 program there, cannot bring those forward as it does on X11. The scene is such a window: `show_video` has it stop staying on top
  first (`platform::let_others_come_forward`), as no window of a user does, and Files then comes to the front by itself. Pins of the
  user do the same to Files and to the dialog for saving; the shortcut withdraws that dialog and brings the overlay back (tried by
  hand, with two monitors).
- **The title bar comes later** on GNOME: another program (`mutter-x11-frames`) draws it, and until then the window is in the list of
  the shell, hidden and without the 37 pixels of the bar, so that a click counted from its lower edge lands a row above.
  Hidden windows do not count, and `Stage::wait_for_window` waits until the place stays the same.
- **Leftovers**: a Files window from an earlier run keeps the keyboard and gets the next folder instead of a new window. Close all
  windows of the desktop before a run, as the user who runs the session.
- **The session**: switch the banners of notifications off (`org.gnome.desktop.notifications show-banners false`), as Do Not Disturb
  does: a banner at the top would lie over the scene. Where the session was not started by GDM, set `GNOME_DESKTOP_SESSION_ID`, or
  `xdg-open` does not take GNOME's programs for folders.
- **The icon** is a menu in the top bar, made by the AppIndicator extension, found through what GNOME tells screen readers. It opens
  the menu on one click and has the app do what it does on a click on two: `clicks_on_tray_icon()` is 2 here.
- **Shortcuts on GNOME before 48** are in its own list, after a click on **Add keys**. That list is the user's: put it back as it was.
- Small areas are not enlarged in videos; `Video::expect_size` accepts both.
- **Updates by hand** (GNOME X11 in the container, a debug 2.0.0 against a 2.0.1 from `tools/try-update.py`): a copy from `install.sh`
  replaced itself and restarted, with nothing left beside it; also with `wget` and no `curl`; a changed file and no network were refused
  with their messages; while recording it asked to finish first, and updated after. A `.deb` went to `~/Downloads` and `dpkg -i` of it
  gave 2.0.1, but the container has no program for packages, so whether one opens is untried; `xdg-open` does not say,
  so SnapLite tells that the package is in the Downloads folder. Stopping with SIGTERM while recording leaves a whole video.

## What only a person can try

`coverage.rs` has the reasons. Before a release, try these by hand on each system:

- messages of the system after saving, and a click on them
- the buttons for the website and the folder of the program; choosing a folder in the dialog of the system
- a whole update, which `update_check` leaves out because it replaces the app. Build SnapLite for debugging, put it into a folder of its
  own, run `tools/try-update.py` with a file of a higher version, and start SnapLite with the address that it prints in
  `SNAPLITE_UPDATES`. Afterwards the new version runs, and nothing named `.old`, `.new` or `-update` is left beside it. Try it once more
  where SnapLite may not write, and with a file that was changed after the script was started
- starting with the system; sleeping and waking up; logging out while something is recorded
- unplugging a display while the overlay is open and while something is recorded; a full disk
- a shortcut that another app has already; the first start without any permission
- the usual shortcuts: the scenarios use others, because another app for pictures of the screen may have the usual ones too
- typing with an input method into a text: OpenKey or UniKey for Vietnamese, and Japanese
- on Windows, an app that runs as administrator in front

## Ask Claude to do it

On the other computer, from the main folder of the repository:

> Read rust/crates/e2e/README.md. Write the driver for this system, run all scenarios, and fix what fails. Ask me before each run, because
> it takes my mouse and keyboard.
