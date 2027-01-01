//! What not every system or computer has. A scenario names what it needs, and `platform::missing` says why it is not there. Only what
//! cannot be there belongs in it; a feature that is broken, or a permission that is missing, has to fail.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// Selecting a window with a click. GNOME on Wayland tells no app where windows are.
    PickWindows,
    /// Windows whose corners the system rounds.
    RoundWindows,
    /// Selecting a part of an app.
    PickParts,
    /// Pictures of the screen several times a second, for long ones. GNOME on Wayland flashes or asks each time.
    LongPictures,
    /// The mouse pointer in a picture of the screen. GNOME on Wayland gives apps pictures without it.
    PointerInPictures,
    /// Shortcuts that SnapLite takes by itself, whatever the user chooses.
    OwnShortcuts,
    /// Videos as MP4, for which the system needs an encoder.
    Mp4,
    /// Rings and sounds for clicks in videos. Wayland tells no app about clicks elsewhere.
    Clicks,
    /// The bar of a recording left out of the video wherever it is. Linux leaves no window out of the pictures of the screen.
    BarLeftOut,
    /// An input that records sound.
    Microphone,
    /// Another program that records the whole screen meanwhile, and may take the encoder of the computer away.
    OtherRecorder,
    /// An icon in the taskbar or the menu bar.
    TrayIcon,
    /// A shortcut to SnapLite on the desktop, which some desktops do not show.
    DesktopShortcut,
    SecondDisplay,
    /// A connection to GitHub, which knows the latest version.
    Network,
    /// A window for a warning. Windows tells it in a notification instead while it shows notifications, and no program can read
    /// those.
    WarningWindow,
}
