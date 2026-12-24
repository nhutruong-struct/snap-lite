using SnapLite.App;

namespace SnapLite.Tests;

public class ErrorLogTests
{
    /// <summary>When the disk is full, the recording and its sound fail at the same moment, each on its own thread.</summary>
    [Fact]
    public void Errors_of_several_threads_at_once_are_all_kept()
    {
        Assert.Equal(AppContext.BaseDirectory, Settings.Folder); // see settings.ini: never the folder of the user
        string file = Path.Combine(Settings.Folder, "error.log");
        File.Delete(file);
        const int threads = 8, each = 25;
        using var together = new Barrier(threads);
        var writers = Enumerable.Range(0, threads).Select(t => new Thread(() =>
        {
            together.SignalAndWait();
            for (int i = 0; i < each; i++) ErrorLog.Write(new InvalidOperationException($"error {t}-{i}."));
        })).ToList();
        writers.ForEach(t => t.Start());
        writers.ForEach(t => t.Join());
        string log = File.ReadAllText(file);
        File.Delete(file);
        Assert.All(Enumerable.Range(0, threads * each), n => Assert.Contains($"error {n / each}-{n % each}.", log));
    }
}
