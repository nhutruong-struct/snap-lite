namespace SnapLite.Recording;

internal enum RecordingStage
{
    /// <summary>No recorder process.</summary>
    Idle,
    /// <summary>The user is choosing what to record while the recorder gets ready.</summary>
    Choosing,
    /// <summary>The area is chosen; waiting for the first frame.</summary>
    Starting,
    Recording,
    /// <summary>Finishing the file, or closing a recorder that was not needed.</summary>
    Stopping,
}

/// <summary>What the tray app does with the recorder process; Windows-specific, so behind an interface.</summary>
internal interface IRecorderProcess
{
    /// <summary>Starts the recorder; it says when it is ready. False when it could not be started.</summary>
    bool Launch();
    void Start(RecordingRequest request);
    /// <summary>Pauses the recording, or goes on with a paused one.</summary>
    void TogglePause();
    /// <summary>Stops the recording, or closes the recorder when nothing was started.</summary>
    void Stop();
}

/// <summary>
/// The tray app's side of a recording, without any Windows calls: the recorder process starts while the user
/// chooses the area, so that it is ready when they have chosen.
/// </summary>
internal sealed class RecordingFlow(IRecorderProcess process)
{
    private bool _launched, _ready, _stopSent, _queued;
    private RecordingRequest? _pending;

    public RecordingStage Stage { get; private set; }
    /// <summary>The file being recorded, once the area is chosen.</summary>
    public string? Path { get; private set; }
    /// <summary>Whether the recording stands still, as the recorder last said.</summary>
    public bool Paused { get; private set; }

    /// <summary>
    /// The user wants to choose an area: true to open the overlay now. A recorder left over from a choice that was
    /// just cancelled is used again if it has not been told to close yet. While one is closing or saving, the choice
    /// waits: <see cref="TakeQueued"/> says when to open the overlay.
    /// </summary>
    public bool Choose()
    {
        if (Stage == RecordingStage.Stopping && Path == null && !_stopSent)
        {
            Stage = RecordingStage.Choosing;
            return true;
        }
        if (Stage == RecordingStage.Stopping) _queued = true;
        if (Stage != RecordingStage.Idle) return false;
        Stage = RecordingStage.Choosing;
        _pending = null;
        Path = null;
        return true;
    }

    /// <summary>After a recorder has gone: whether the user asked to record again meanwhile. Asks only once.</summary>
    public bool TakeQueued()
    {
        if (!_queued || Stage != RecordingStage.Idle) return false;
        _queued = false;
        return true;
    }

    /// <summary>Starts the recorder once the overlay is up, unless one is already running. False when it could not be started.</summary>
    public bool Launch()
    {
        if (Stage != RecordingStage.Choosing || _launched) return true;
        if (process.Launch())
        {
            _launched = true;
            return true;
        }
        Stage = RecordingStage.Idle;
        return false;
    }

    private void StopProcess()
    {
        _stopSent = true;
        process.Stop();
    }

    /// <summary>
    /// The overlay closed: with something to record, or null when the user cancelled or the overlay could not be
    /// opened at all.
    /// </summary>
    public void Chosen(RecordingRequest? chosen)
    {
        if (Stage != RecordingStage.Choosing) return;
        if (chosen is not { } request)
        {
            // Without a recorder there is nothing to wait for.
            if (!_launched) Reset();
            else Stage = RecordingStage.Stopping;
            if (_ready) StopProcess();
            return;
        }
        Stage = RecordingStage.Starting;
        Path = request.Path;
        if (_ready) process.Start(request);
        else _pending = request;
    }

    /// <summary>The recorder has prepared the GPU and the encoder.</summary>
    public void Ready()
    {
        if (_ready) return;
        _ready = true;
        if (Stage == RecordingStage.Stopping) StopProcess();
        else if (_pending is { } request)
        {
            _pending = null;
            process.Start(request);
        }
    }

    public void Started()
    {
        if (Stage == RecordingStage.Starting) Stage = RecordingStage.Recording;
    }

    /// <summary>The user asked to pause or to go on. False when nothing is being recorded.</summary>
    public bool TogglePause()
    {
        if (Stage != RecordingStage.Recording) return false;
        process.TogglePause();
        return true;
    }

    /// <summary>The recorder paused or went on, also when the user used its own bar for that.</summary>
    public void PauseChanged(bool paused)
    {
        if (Stage == RecordingStage.Recording) Paused = paused;
    }

    /// <summary>The user asked to stop. False when there is nothing to stop.</summary>
    public bool RequestStop()
    {
        if (Stage is not (RecordingStage.Starting or RecordingStage.Recording)) return false;
        Stage = RecordingStage.Stopping;
        Paused = false;
        // Before it is ready the recorder has not been told the area yet: it just closes.
        _pending = null;
        if (_ready) StopProcess();
        return true;
    }

    /// <summary>
    /// The recorder said how it ended; it exits right after. True when it ended on its own while the user was still
    /// choosing, which only a failure does: the user has to be told, and the overlay closed.
    /// </summary>
    public bool Finished()
    {
        bool failed = Stage == RecordingStage.Choosing;
        Reset();
        return failed;
    }

    private void Reset()
    {
        Stage = RecordingStage.Idle;
        (_launched, _ready, _stopSent, _pending, Paused) = (false, false, false, null, false);
    }

    /// <summary>
    /// The recorder process is gone. True when that was not expected: what was recorded may be cut short, or, while
    /// the user is still choosing, it failed to start and the overlay has to close.
    /// </summary>
    public bool Exited()
    {
        bool unexpected = Stage is RecordingStage.Choosing or RecordingStage.Starting or RecordingStage.Recording
            || (Stage == RecordingStage.Stopping && Path != null);
        Reset();
        return unexpected;
    }
}

/// <summary>What the user is told when a recording ends, and which file a click on the notification opens.</summary>
internal readonly record struct RecordingReport(string Title, string Text, bool Warning, string? File)
{
    /// <summary>Null when there is nothing to say: the user cancelled, or nothing was recorded.</summary>
    /// <param name="exists">Whether the file is there.</param>
    public static RecordingReport? For(RecordingEnd end, RecordingIssues issues, string path, bool exists)
    {
        string notes = issues == RecordingIssues.None ? "" : "\n" + IssueText.Long(issues);
        return end switch
        {
            RecordingEnd.Saved => new(Strings.VideoSavedTitle, Strings.SavedText(path) + notes, issues != RecordingIssues.None, path),
            RecordingEnd.DisplayChanged => new(Strings.DisplayChangedTitle, Strings.SavedText(path) + notes, true, path),
            RecordingEnd.DiskFull => exists ? new(Strings.DiskFullTitle, Strings.SavedText(path), true, path) : new(Strings.DiskFullTitle, path, true, null),
            // Something broke after frames were written: they are in the file, which stays playable up to there.
            RecordingEnd.CutShort when exists => new(Strings.RecordingFailedTitle, Strings.RecordingCutShort(path), true, path),
            RecordingEnd.Failed or RecordingEnd.CutShort => new(Strings.RecordingFailedTitle, Strings.RecordingFailedText, true, null),
            RecordingEnd.NoMediaFoundation => new(Strings.NoMediaFoundationTitle, Strings.NoMediaFoundationText, true, null),
            _ => null,
        };
    }
}
