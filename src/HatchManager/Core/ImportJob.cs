namespace HatchManager.Core;

// One pattern to save in the library. ExpectedLibraryText is the file it may replace, as in
// ApplyRequest.
public sealed record ImportItem(string Name, string PatText, string? ExpectedLibraryText);

// What became of an import: the names that were saved, and the ones that were not, with why.
public sealed record ImportResult(IReadOnlyList<string> Saved, IReadOnlyList<(string Name, string Reason)> Refused);

// Saves patterns in the library, and changes no hatch. Each one stands alone, so a bad one is
// reported and the rest are still saved. The checks are the ones an Apply makes (LibraryRules).
public static class ImportJob
{
    public static ImportResult Run(IHatchDrawing drawing, string folder, IReadOnlyList<ImportItem> items, DateTime now)
    {
        var rules = new LibraryRules(drawing, folder);
        var saved = new List<string>();
        var refused = new List<(string Name, string Reason)>();
        foreach (var item in items)
        {
            try
            {
                PatternLibrary.ValidateName(item.Name);
                var text = PatternLibrary.ToPatText(item.PatText);
                PatternCheck.Parse(text);
                if (rules.Refusal(item.Name) is { } reason)
                {
                    refused.Add((item.Name, reason));
                    continue;
                }
                var existing = PatternLibrary.ReadExisting(folder, item.Name);
                if (existing is not null && PatternLibrary.IsClash(existing, text, item.ExpectedLibraryText))
                {
                    refused.Add((item.Name, "your library already has a different pattern with this name"));
                    continue;
                }
                PatternLibrary.Save(folder, item.Name, text, now);
                saved.Add(item.Name);
            }
            catch (Exception ex)
            {
                refused.Add((item.Name, ex.Message));
            }
        }
        return new ImportResult(saved, refused);
    }
}

// The rules for a name in the library, the same for an Apply and an import.
public sealed class LibraryRules
{
    private readonly IHatchDrawing _drawing;
    private readonly string _folder;
    private readonly HashSet<string>? _builtIn;
    private readonly IReadOnlyList<HatchRecord> _hatches;

    public LibraryRules(IHatchDrawing drawing, string folder)
    {
        (_drawing, _folder) = (drawing, folder);
        _hatches = drawing.Hatches().Select(h => h.Hatch).ToList();
        _builtIn = BuiltInPatterns.Load(drawing.ReadPatternFile);
    }

    // Why a pattern may not be saved under this name, or null when it may.
    public string? Refusal(string name)
    {
        // A built-in name is never shadowed by a library file, whether or not this drawing
        // uses it. Without AutoCAD's own list there is no telling, so the answer is no.
        if (_builtIn is null)
            return "AutoCAD's own pattern files (acad.pat and acadiso.pat) could not be read, so a built-in name cannot be ruled out. Nothing was changed.";
        if (_builtIn.Contains(name) || ApplyPlan.UsesBuiltIn(_hatches, name))
            return $"{name} is a built-in AutoCAD pattern. Save your edit under a new name. Hatches that use {name} now will not change.";

        // AutoCAD would read the other file, and the hatches would keep their old lines.
        if (PatternLibrary.OtherFile(_folder, name, _drawing.FindPatternFile(name + ".pat")) is { } other)
            return $"AutoCAD reads {name} from {System.IO.Path.GetDirectoryName(other)}, so it cannot be changed here. You can save your edit as a new pattern, under a new name. Hatches that use {name} now will not change.";
        return null;
    }

    // Why the saved pattern with this text may not take this new name, or null when it may.
    public string? RenameRefusal(string newName, string patText)
    {
        if (_builtIn is null)
            return "AutoCAD's own pattern files (acad.pat and acadiso.pat) could not be read, so a built-in name cannot be ruled out. Nothing was changed.";
        if (_builtIn.Contains(newName) || ApplyPlan.UsesBuiltIn(_hatches, newName))
            return $"{newName} is a built-in AutoCAD pattern. Pick another name.";
        // Those hatches would seem to have this pattern's lines, and they do not. A pattern that
        // only gets its old name back is what they were drawn with.
        if (_hatches.Any(h => string.Equals(h.Name, newName, StringComparison.OrdinalIgnoreCase))
            && !PatternLibrary.WasCalled(_folder, newName, patText))
            return $"This drawing already has a pattern called {newName}. Pick another name.";
        if (PatternLibrary.OtherFile(_folder, newName, _drawing.FindPatternFile(newName + ".pat")) is { } other)
            return $"AutoCAD already has a {newName} in {System.IO.Path.GetDirectoryName(other)}. Pick another name.";
        return null;
    }
}
