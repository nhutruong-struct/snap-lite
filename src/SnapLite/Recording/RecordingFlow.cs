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
    void Start(RectI area, string path);
    /// <summary>Stops the recording, or closes the recorder when nothing was started.</summary>
    void Stop();
}

/// <summary>
/// The tray app's side of a recording, without any Windows calls: the recorder process starts while the user
/// chooses the area, so that it is ready when they have chosen.
/// </summary>
internal sealed class RecordingFlow(IRecorderProcess process)
{
    private bool _ready;
    private (RectI Area, string Path)? _pending;

    public RecordingStage Stage { get; private set; }
    /// <summary>The file being recorded, once the area is chosen.</summary>
    public string? Path { get; private set; }

    /// <summary>The user wants to choose an area. False when a recorder is still busy.</summary>
    public bool Choose()
    {
        if (Stage != RecordingStage.Idle) return false;
        Stage = RecordingStage.Choosing;
        _ready = false;
        _pending = null;
        Path = null;
        return true;
    }

    /// <summary>Starts the recorder once the overlay is up. False when it could not be started.</summary>
    public bool Launch()
    {
        if (Stage != RecordingStage.Choosing) return true;
        if (process.Launch()) return true;
        Stage = RecordingStage.Idle;
        return false;
    }

    /// <summary>The overlay closed: with an area to record, or null when the user cancelled.</summary>
    public void Chosen(RectI? area, string path)
    {
        if (Stage != RecordingStage.Choosing) return;
        if (area is not { } a)
        {
            Stage = RecordingStage.Stopping;
            if (_ready) process.Stop();
            return;
        }
        Stage = RecordingStage.Starting;
        Path = path;
        if (_ready) process.Start(a, path);
        else _pending = (a, path);
    }

    /// <summary>The recorder has prepared the GPU and the encoder.</summary>
    public void Ready()
    {
        if (_ready) return;
        _ready = true;
        if (Stage == RecordingStage.Stopping) process.Stop();
        else if (_pending is { } p)
        {
            _pending = null;
            process.Start(p.Area, p.Path);
        }
    }

    public void Started()
    {
        if (Stage == RecordingStage.Starting) Stage = RecordingStage.Recording;
    }

    /// <summary>The user asked to stop. False when there is nothing to stop.</summary>
    public bool RequestStop()
    {
        if (Stage is not (RecordingStage.Starting or RecordingStage.Recording)) return false;
        Stage = RecordingStage.Stopping;
        // Before it is ready the recorder has not been told the area yet: it just closes.
        _pending = null;
        if (_ready) process.Stop();
        return true;
    }

    /// <summary>The recorder said how it ended; it exits right after.</summary>
    public void Finished() => Stage = RecordingStage.Idle;

    /// <summary>The recorder process is gone. True when that was not expected, so what was recorded may be cut short.</summary>
    public bool Exited()
    {
        bool unexpected = Stage is RecordingStage.Starting or RecordingStage.Recording
            || (Stage == RecordingStage.Stopping && Path != null);
        Stage = RecordingStage.Idle;
        return unexpected;
    }
}
