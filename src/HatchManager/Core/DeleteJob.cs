namespace HatchManager.Core;

// Removes one saved pattern from the library, and keeps its file as a backup. No hatch changes:
// each drawing holds its own copy of the lines.
public static class DeleteJob
{
    // Answers with a response for the window. `expectedText` is the file as the window listed
    // it, so a file that somebody changed since then is never deleted by mistake.
    public static string Run(IHatchDrawing drawing, string folder, string name, string expectedText, DateTime now)
    {
        PatternLibrary.ValidateName(name);
        if (PatternLibrary.ReadExisting(folder, name) is not { } existing)
            return Protocol.Error($"{name} is no longer in your saved patterns.");
        if (!string.Equals(existing, expectedText, StringComparison.Ordinal))
            return Protocol.Error($"{name} was changed since this list was read, so it was not deleted. Look at it again first.");
        int uses = drawing.Hatches().Count(h =>
            !h.Hatch.InXref && string.Equals(h.Hatch.Name, name, StringComparison.OrdinalIgnoreCase));
        if (uses > 0)
            return Protocol.Error($"{name} was not deleted: {(uses == 1 ? "1 hatch" : $"{uses} hatches")} in this drawing use it.");
        return Protocol.Deleted(name, PatternLibrary.Delete(folder, name, now));
    }
}
