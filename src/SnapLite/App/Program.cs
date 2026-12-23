using SnapLite.Interop;

namespace SnapLite.App;

internal static class Program
{
    [STAThread]
    private static int Main()
    {
        // The recorder runs as a second process of the same exe, started by the tray app.
        string[] args = Environment.GetCommandLineArgs();
        if (args.Length > 1 && args[1] == Recording.Recorder.Argument)
        {
            try { return Recording.Recorder.Run(args); }
            catch (Exception ex)
            {
                ErrorLog.Write(ex);
                return 1;
            }
        }

        bool silent = args.Contains(AutoStart.Argument);
        try
        {
            if (!SingleInstance.Enter(silent)) return 0;
            Win32.OleInitialize(0);
            bool firstRun = !File.Exists(Settings.FilePath);
            var settings = Settings.Load();
            (Strings.Language, Appearance.Choice) = (settings.Language, settings.Theme);
            if (firstRun) settings.Save();
            AutoStart.Refresh();
            MainWindow.Create(settings, silent);
        }
        catch (Exception ex)
        {
            ErrorLog.Write(ex);
            Win32.MessageBoxW(0, Strings.StartFailed(ex.Message), "SnapLite", 0x10);
            return 1;
        }

        Win32.SetProcessWorkingSetSize(Win32.GetCurrentProcess(), -1, -1);
        while (Win32.GetMessageW(out var msg, 0, 0, 0) > 0)
        {
            if (SettingsWindow.HandleDialogMessage(msg)) continue;
            Win32.TranslateMessage(msg);
            Win32.DispatchMessageW(msg);
        }
        return 0;
    }
}
