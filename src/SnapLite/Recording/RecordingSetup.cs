using System.Runtime.InteropServices;
using SnapLite.Imaging;

namespace SnapLite.Recording;

/// <summary>
/// What goes into a video and how it starts: chosen in the settings or on the bar at the area, and kept for the
/// next recording. It holds no references, so the recorder process gets it as it is in memory.
/// </summary>
/// <param name="Fps">Frames per second: 30 or 60.</param>
/// <param name="Countdown">Seconds to wait before the first frame, one of <see cref="Countdowns"/>.</param>
/// <param name="SystemSound">Records what the computer plays.</param>
/// <param name="Microphone">Off unless the user turns it on: the microphone picks up the room.</param>
/// <param name="Pointer">Shows the mouse pointer in the video.</param>
/// <param name="ClickMark">Shows a circle in the video wherever the mouse is clicked.</param>
/// <param name="ClickSound">Adds a short click to the sound for every mouse click in the area.</param>
/// <param name="Gif">Saves an animated picture instead of a video: it plays anywhere by itself, but has no sound.</param>
/// <param name="Stamp">Where the date and time run along in the video, if at all.</param>
[StructLayout(LayoutKind.Sequential)]
internal readonly record struct RecordingSetup(int Fps, int Countdown, bool SystemSound, bool Microphone, bool Pointer, bool ClickMark, bool ClickSound, bool Gif,
    StampPlace Stamp = StampPlace.None)
{
    public static readonly RecordingSetup Default = new(Fps: 30, Countdown: 3, SystemSound: true, Microphone: false, Pointer: true, ClickMark: false, ClickSound: false, Gif: false);
    public static readonly int[] Countdowns = [0, 3, 5, 10];

    /// <summary>What is really recorded: a GIF has no sound, and more frames would only make it larger.</summary>
    public RecordingSetup Effective() => Gif ? this with { Fps = GifWriter.Fps, SystemSound = false, Microphone = false, ClickSound = false } : this;

    public RecordingSetup NextCountdown() => this with { Countdown = Countdowns[(Array.IndexOf(Countdowns, Countdown) + 1) % Countdowns.Length] };
    public RecordingSetup NextFps() => this with { Fps = Fps == 60 ? 30 : 60 };
}

/// <summary>One recording the user asked for.</summary>
/// <param name="Area">In screen pixels.</param>
internal readonly record struct RecordingRequest(RectI Area, RecordingSetup Setup, string Path);
