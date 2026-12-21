using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;

// MSI runs this before checking for locks. Only request a normal close on the
// visible editor, never on event-loop windows or on another installation.
internal static class RequestEditorClose
{
    private static int Main(string[] args)
    {
        if (args.Length != 1 || !Path.IsPathRooted(args[0]) ||
            !String.Equals(Path.GetFileName(args[0]), "easypdf.exe", StringComparison.OrdinalIgnoreCase))
            return 1;

        var target = Path.GetFullPath(args[0]);
        var session = Process.GetCurrentProcess().SessionId;
        var clock = Stopwatch.StartNew();
        var editors = Process.GetProcessesByName("easypdf");
        try
        {
            foreach (var editor in editors)
            {
                try
                {
                    if (editor.HasExited || editor.SessionId != session) continue;
                    var module = editor.MainModule;
                    if (module == null || !String.Equals(module.FileName, target, StringComparison.OrdinalIgnoreCase) ||
                        !String.Equals(module.FileVersionInfo.ProductName, "easyPDF", StringComparison.OrdinalIgnoreCase))
                        continue;

                    if (editor.CloseMainWindow())
                    {
                        var remaining = 60000 - (int)clock.ElapsedMilliseconds;
                        if (remaining > 0) editor.WaitForExit(remaining);
                    }
                }
                // A process can exit during inspection or deny access. The MSI
                // checks for running editors independently and blocks if needed.
                catch (InvalidOperationException) { }
                catch (Win32Exception) { }
            }
        }
        finally
        {
            foreach (var editor in editors) editor.Dispose();
        }
        return 0;
    }
}
