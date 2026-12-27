using System.IO;

namespace HatchManager.Core;

// The hatch library that comes with the plug-in: Contents\Library in the bundle. AutoCAD finds
// its patterns through SupportPath in PackageContents.xml. The person's own patterns stay in
// PatternLibrary.Folder, and nothing here writes to either.
public static class ShippedLibrary
{
    public const string NotesFile = "Hatch Library Notes.txt";

    // The notes, beside the folder of the DLL (Contents\R26), or null when this copy has none.
    public static string? NotesPath(string dllFolder)
    {
        var path = Path.GetFullPath(Path.Combine(dllFolder, "..", "Library", NotesFile));
        return File.Exists(path) ? path : null;
    }
}
