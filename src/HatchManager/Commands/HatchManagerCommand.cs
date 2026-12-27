using Autodesk.AutoCAD.ApplicationServices;
using Autodesk.AutoCAD.Runtime;
using HatchManager.Core;

namespace HatchManager.Commands;

public static class HatchManagerCommand
{
    // The window's name and program file, as used in launch-failure messages.
    private const string WindowName = "Hatch Manager";
    private const string ProgramFile = "hatch_manager_ui.exe";

    // Shown when the window from this session is already open. The kit brings it forward.
    private const string AlreadyOpenMessage = "The Hatch Manager window is already open; it follows the active drawing.";

    [CommandMethod("HATCHMANAGER", CommandFlags.Session)]
    public static void ShowHatchManager()
    {
        var doc = Application.DocumentManager.MdiActiveDocument;
        if (doc is null) return;

        var ed = doc.Editor;
        if (HatchManagerHost.Refusal is { } refusal)
        {
            ed.WriteMessage("\n" + refusal);
            return;
        }
        try
        {
            // The window reads the pipe, so it must be up before the window starts.
            // beforeLaunch rechecks it in the command context, as Initialize may have
            // run before AutoCAD was ready.
            var outcome = UiLauncher.TryLaunch(
                doc,
                AlreadyOpenMessage,
                beforeLaunch: HatchManagerHost.Start,
                extraArguments: () => HatchManagerHost.Place is { } place
                    ? $" \"--data-folder={place.Window}\""
                    : string.Empty,
                onLaunched: () => { },
                out var detail);

            var message = LaunchGuard.DescribeFailure(outcome, detail, WindowName, ProgramFile);
            if (message is not null) ed.WriteMessage("\n" + message);
        }
        catch (System.Exception ex)
        {
            try { ed.WriteMessage($"\nThe Hatch Manager window could not start ({ex.GetType().Name}: {ex.Message})."); }
            catch (System.Exception) { /* the command line is unavailable: nothing else to do */ }
        }
    }
}
