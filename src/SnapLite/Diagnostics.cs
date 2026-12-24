using System.Diagnostics;
using System.Text;

namespace SnapLite;

/// <summary>
/// Timing log, off unless the SNAPLITE_TRACE environment variable names a file. Steps are marked from the recorder's
/// recording, sound and warm-up threads at once; the rest happens on one thread, the others being over by then.
/// </summary>
internal static class Trace
{
    private static readonly string? s_file = Environment.GetEnvironmentVariable("SNAPLITE_TRACE");
    private static readonly StringBuilder s_pending = new();
    private static long s_start;
    private static int s_paints;
    private static double s_paintTotal, s_paintMax;

    public static void Start(string name)
    {
        if (s_file == null) return;
        s_start = Stopwatch.GetTimestamp();
        s_pending.Append($"-- {name}\n");
    }

    /// <summary>Only remembers the time; writing here would slow down the steps being measured.</summary>
    public static void Mark(string step)
    {
        if (s_file == null) return;
        lock (s_pending) s_pending.Append($"{Stopwatch.GetElapsedTime(s_start).TotalMilliseconds,8:F1} ms  {step}\n");
    }

    /// <summary>Records how long one repaint took; the summary is written when the capture ends.</summary>
    public static void Paint(long since)
    {
        if (s_file == null) return;
        double ms = Stopwatch.GetElapsedTime(since).TotalMilliseconds;
        s_paints++;
        s_paintTotal += ms;
        s_paintMax = Math.Max(s_paintMax, ms);
    }

    public static void Flush(string note = "")
    {
        if (s_file == null) return;
        if (s_paints > 0) s_pending.Append($"   {s_paints} repaints: average {s_paintTotal / s_paints:F1} ms, longest {s_paintMax:F1} ms\n");
        (s_paints, s_paintTotal, s_paintMax) = (0, 0, 0);
        if (note != "") s_pending.Append(note).Append('\n');
        File.AppendAllText(s_file, s_pending.ToString());
        s_pending.Clear();
    }
}

/// <summary>What went wrong, in error.log next to the settings.</summary>
internal static class ErrorLog
{
    private const long MaxBytes = 256 * 1024;
    private static readonly Lock s_writing = new();

    public static void Write(Exception ex)
    {
        try
        {
            string file = Path.Combine(App.Settings.Folder, "error.log");
            lock (s_writing) // when the disk is full, picture and sound of a recording fail at the same moment
            {
                Directory.CreateDirectory(App.Settings.Folder);
                if (File.Exists(file) && new FileInfo(file).Length > MaxBytes) File.Delete(file);
                File.AppendAllText(file, $"{DateTime.Now:yyyy-MM-dd HH:mm:ss} {ex}\n\n");
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // Logging is best effort; there is nowhere left to report this.
        }
    }
}
