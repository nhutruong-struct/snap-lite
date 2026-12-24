using SnapLite.Interop;
using SnapLite.Recording;

namespace SnapLite.Tests;

/// <summary>The thread that writes the sound, with nothing but the clicks of the mouse to record: that needs no sound device.</summary>
public class AudioCaptureTests
{
    private static AudioCapture Clicks() => new(system: false, microphone: false) { Clicks = new MouseClicks(new RectI(0, 0, 1, 1)) };

    [Fact]
    public void Sound_is_written_without_gaps_up_to_the_end_of_the_video()
    {
        using var sound = Clicks();
        long next = 0, frames = 0;
        sound.Start(new RecordingClock(RecordingClock.Now), (samples, time) =>
        {
            Assert.Equal(next, time);
            frames += samples.Length / AudioMixer.Channels;
            next = AudioMixer.TimeOf(frames);
        });
        Thread.Sleep(400);
        sound.Finish(RecordingClock.Second);
        Assert.Equal(AudioMixer.Rate, frames);
        Assert.Equal(RecordingIssues.None, sound.Issues);
    }

    /// <summary>What comes after the sound is the end of the video file, which must be written in any case.</summary>
    [Fact]
    public void Sound_that_cannot_be_written_is_reported_and_does_not_stop_the_end_of_the_video()
    {
        using var sound = Clicks();
        sound.Start(new RecordingClock(RecordingClock.Now), (_, _) => throw new ComException(unchecked((int)0x80070070), "WriteSample audio"));
        sound.Finish(RecordingClock.Second);
        Assert.Equal(RecordingIssues.AudioFailed, sound.Issues);
    }
}
