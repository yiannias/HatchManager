using System.Diagnostics;
using System.IO;
using Autodesk.AutoCAD.ApplicationServices;
using Autodesk.AutoCAD.Runtime;
using HatchManager.Core;

namespace HatchManager.Commands;

public static class HatchLibraryNotesCommand
{
    // Opens the notes of the hatch library in the person's text editor.
    [CommandMethod("HATCHLIBRARYNOTES", CommandFlags.Session)]
    public static void ShowNotes()
    {
        var editor = Application.DocumentManager.MdiActiveDocument?.Editor;
        try
        {
            var folder = Path.GetDirectoryName(typeof(HatchLibraryNotesCommand).Assembly.Location);
            if (folder is null || ShippedLibrary.NotesPath(folder) is not { } notes)
            {
                editor?.WriteMessage("\nThis copy of Hatch Manager has no hatch library. Install it again to get one.");
                return;
            }
            using var opened = Process.Start(new ProcessStartInfo(notes) { UseShellExecute = true });
        }
        catch (System.Exception ex)
        {
            editor?.WriteMessage($"\nThe hatch library notes could not open: {ex.Message}");
        }
    }
}
