//! What goes into a video and how it starts: chosen in the settings or on the bar at the area, and kept for the next recording.

use crate::stamp::StampPlace;

/// Frames per second of a GIF. More would only make it larger.
pub const GIF_FPS: i32 = 15;

/// Seconds to choose from before the first frame.
pub const COUNTDOWNS: [i32; 4] = [0, 3, 5, 10];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordingSetup {
    /// Frames per second: 30 or 60.
    pub fps: i32,
    /// Seconds to wait before the first frame, one of [`COUNTDOWNS`].
    pub countdown: i32,
    /// Records what the computer plays.
    pub system_sound: bool,
    /// Off unless the user turns it on: the microphone picks up the room.
    pub microphone: bool,
    /// Shows the mouse pointer in the video.
    pub pointer: bool,
    /// Shows a circle in the video wherever the mouse is clicked.
    pub click_mark: bool,
    /// Adds a short click to the sound for every mouse click in the area.
    pub click_sound: bool,
    /// Saves an animated picture instead of a video: it plays anywhere by itself, but has no sound.
    pub gif: bool,
    /// Where the date and time run along in the video, if at all.
    pub stamp: StampPlace,
}

impl Default for RecordingSetup {
    fn default() -> Self {
        Self {
            fps: 30,
            countdown: 3,
            system_sound: true,
            microphone: false,
            pointer: true,
            click_mark: false,
            click_sound: false,
            gif: false,
            stamp: StampPlace::None,
        }
    }
}

impl RecordingSetup {
    /// What is really recorded: a GIF has no sound, and a frame rate of its own.
    pub fn effective(self) -> Self {
        if self.gif { Self { fps: GIF_FPS, system_sound: false, microphone: false, click_sound: false, ..self } } else { self }
    }

    pub fn next_countdown(self) -> Self {
        let next = COUNTDOWNS.iter().position(|&c| c == self.countdown).map_or(0, |i| (i + 1) % COUNTDOWNS.len());
        Self { countdown: COUNTDOWNS[next], ..self }
    }

    pub fn next_fps(self) -> Self {
        Self { fps: if self.fps == 60 { 30 } else { 60 }, ..self }
    }
}
