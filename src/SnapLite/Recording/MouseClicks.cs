using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// Notices mouse clicks in the recorded area by asking for the state of the buttons every few milliseconds, on a
/// thread that is awake then anyway. Unlike a mouse hook this cannot slow down the mouse for the whole system.
/// </summary>
/// <param name="area">In screen pixels; clicks elsewhere are not in the picture, so they are neither seen nor heard.</param>
internal sealed class MouseClicks(RectI area)
{
    private static readonly int[] s_buttons = [1, 2, 4]; // left, right, middle
    private readonly bool[] _down = new bool[s_buttons.Length];

    /// <summary>Where a button was pressed in the area since the last call, or null.</summary>
    public PointI? Poll()
    {
        bool pressed = false;
        for (int i = 0; i < s_buttons.Length; i++)
        {
            bool down = Win32.GetAsyncKeyState(s_buttons[i]) < 0;
            pressed |= down && !_down[i];
            _down[i] = down;
        }
        return pressed && Win32.GetCursorPos(out var p) != 0 && area.Contains(p) && !IsOurs(p) ? p : null;
    }

    /// <summary>The recording bar is not in the video, so clicks on it must not be either.</summary>
    private static bool IsOurs(PointI p)
    {
        Win32.GetWindowThreadProcessId(Win32.WindowFromPoint(p), out uint pid);
        return pid == Environment.ProcessId;
    }

    /// <summary>
    /// The click that is heard in the video, as interleaved stereo samples: two short tones that die away within
    /// 25 ms, close to the switch of a mouse. Made here, so that there is no sound file to ship.
    /// </summary>
    public static float[] Sound()
    {
        const int frames = AudioMixer.Rate / 40;
        var samples = new float[frames * AudioMixer.Channels];
        for (int f = 0; f < frames; f++)
        {
            float t = (float)f / AudioMixer.Rate, end = 1 - (float)f / frames;
            float tone = 0.30f * MathF.Sin(MathF.Tau * 3400 * t) * MathF.Exp(-t / 0.0022f)
                + 0.22f * MathF.Sin(MathF.Tau * 1700 * t) * MathF.Exp(-t / 0.0050f);
            samples[2 * f] = samples[2 * f + 1] = tone * end;
        }
        return samples;
    }
}
