using System.Reflection;
using SnapLite.Recording;

namespace SnapLite.Tests;

/// <summary>Whole recordings of a corner of the real screen, without the recorder's window.</summary>
public sealed class RecordingSessionTests : IDisposable
{
    private readonly string _folder = Directory.CreateTempSubdirectory("SnapLite").FullName;

    public void Dispose() => Directory.Delete(_folder, recursive: true);

    private RecordingSession Record(string name, bool gif, Action<RecordingSession> finish)
    {
        using var started = new ManualResetEventSlim();
        using var ended = new ManualResetEventSlim();
        var setup = RecordingSetup.Default with { Countdown = 0, SystemSound = false, ClickMark = true, ClickSound = true, Gif = gif, Stamp = Imaging.StampPlace.TopRight };
        var session = new RecordingSession(setup, started.Set, ended.Set);
        session.Begin(new RecordingRequest(new RectI(0, 0, 320, 240), setup, Path.Combine(_folder, name)), startsAt: 0);
        bool ok = WaitHandle.WaitAny([started.WaitHandle, ended.WaitHandle], 60_000) == 0;
        Thread.Sleep(500);
        finish(session);
        Assert.True(session.Wait(30_000));
        Assert.True(ok, $"no first frame: {session.End}, {session.Error}");
        return session;
    }

    [Fact]
    public void A_video_is_recorded_from_the_screen()
    {
        var session = Record("video.mp4", gif: false, s => s.Stop());
        Assert.Equal((RecordingEnd.Saved, null), (session.End, session.Error));
        Assert.True(new FileInfo(session.Path).Length > 1000);
    }

    [Fact]
    public void A_GIF_is_recorded_from_the_screen()
    {
        var session = Record("picture.gif", gif: true, s => s.Stop());
        Assert.Equal((RecordingEnd.Saved, null), (session.End, session.Error));
        using var gif = new GifReader(session.Path);
        Assert.Equal((320, 240), (gif.Width, gif.Height));
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void A_discarded_recording_leaves_no_file(bool gif)
    {
        var session = Record("discarded", gif, s => s.Discard());
        Assert.Equal((RecordingEnd.NothingRecorded, null), (session.End, session.Error));
        Assert.Empty(Directory.GetFiles(_folder));
    }

    /// <summary>
    /// The user stops, or the display changes, just as the countdown ends. The file without a frame is deleted, so
    /// nobody must be told that it was saved. The moment is short: most rounds hit it, and in the others there is a file.
    /// </summary>
    [Theory]
    [InlineData((int)RecordingEnd.NothingRecorded)]
    [InlineData((int)RecordingEnd.DisplayChanged)]
    public void A_recording_that_ends_before_its_first_frame_is_not_called_saved(int reason)
    {
        for (int round = 0; round < 6; round++)
        {
            var setup = RecordingSetup.Default with { Countdown = 0, SystemSound = false, Gif = true };
            var session = new RecordingSession(setup, () => { }, () => { });
            session.Begin(new RecordingRequest(new RectI(0, 0, 64, 64), setup, Path.Combine(_folder, $"{round}.gif")), startsAt: 0);
            for (long until = Environment.TickCount64 + 30_000; session.End != RecordingEnd.Saved && Environment.TickCount64 < until;) Thread.SpinWait(1);
            if (reason == (int)RecordingEnd.DisplayChanged) session.Stop(RecordingEnd.DisplayChanged); else session.Stop();
            Assert.True(session.Wait(30_000));
            Assert.Null(session.Error);
            Assert.Equal(File.Exists(session.Path), session.End is RecordingEnd.Saved or RecordingEnd.DisplayChanged);
        }
    }

    /// <summary>
    /// The compiler writes ToString for records, with every public property in it. One of the record's own type
    /// would be asked for its text in turn, and so on until the stack is full.
    /// </summary>
    [Fact]
    public void No_record_contains_itself()
    {
        const BindingFlags all = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
        var records = typeof(RecordingSetup).Assembly.GetTypes().Where(t => t.GetMethod("PrintMembers", all) != null).ToList();
        Assert.Contains(typeof(RecordingSetup), records);
        Assert.Empty(records.SelectMany(t => t.GetProperties(BindingFlags.Instance | BindingFlags.Public).Where(p => p.PropertyType == t)));
    }
}
