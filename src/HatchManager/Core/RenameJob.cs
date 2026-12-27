namespace HatchManager.Core;

// Gives one saved pattern another name, and keeps its old file as a backup. No hatch changes:
// each drawing holds its own copy of the lines, under the old name.
public static class RenameJob
{
    // Answers with a response for the window. `expectedText` is the file as the window listed
    // it, so a file that somebody changed since then is never renamed by mistake. `inTime` is asked
    // last, before any file changes: once the window has stopped waiting, nothing may be renamed.
    public static string Run(IHatchDrawing drawing, string folder, string name, string newName, string expectedText, DateTime now, Func<bool> inTime)
    {
        PatternLibrary.ValidateName(name);
        PatternLibrary.ValidateName(newName);
        if (PatternLibrary.ReadExisting(folder, name) is not { } existing)
            return Protocol.Error($"{name} is no longer in your saved patterns.");
        if (!string.Equals(existing, expectedText, StringComparison.Ordinal))
            return Protocol.Error($"{name} was changed since this list was read, so it was not renamed. Look at it again first.");

        // Only capitals changed, so it is the same pattern to AutoCAD.
        bool sameToAutoCad = string.Equals(name, newName, StringComparison.OrdinalIgnoreCase);
        if (!sameToAutoCad)
        {
            if (PatternLibrary.ReadExisting(folder, newName) is not null)
                return Protocol.Error($"You already have a pattern called {newName}.");
            if (new LibraryRules(drawing, folder).RenameRefusal(newName, existing) is { } reason)
                return Protocol.Error(reason);
        }
        if (!inTime())
            return Protocol.Error($"AutoCAD was busy for too long, so {name} was not renamed. Try again.");
        var (text, backup) = PatternLibrary.Rename(folder, name, newName, now);
        return Protocol.Renamed(newName, text, backup);
    }
}
