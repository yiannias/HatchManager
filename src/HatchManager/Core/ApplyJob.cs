using System.IO;

namespace HatchManager.Core;

// The drawing, as an Apply needs it. HatchApplier.cs has the AutoCAD one.
public interface IHatchDrawing
{
    double MmPerUnit { get; }

    // Every hatch outside linked drawings, and whether its layer is locked.
    IReadOnlyList<(HatchRecord Hatch, bool LayerLocked)> Hatches();

    // Where AutoCAD finds a pattern file, or null. AutoCAD uses the first one it finds.
    string? FindPatternFile(string fileName);

    // The text of one of AutoCAD's own pattern files, or null when it cannot be read.
    string? ReadPatternFile(string fileName);

    // Changes each hatch on its own, all inside one UNDO step. A hatch whose change throws
    // goes back to what it was. When none could be changed, or anything else fails, it
    // throws and the drawing is as it was.
    ApplyEachResult Change(IReadOnlyList<HatchRecord> hatches, Action<IHatch> change);
}

// What the window asks for. ExpectedLibraryText is the file it may replace (see
// PatternLibrary.IsClash). MmPerUnit is the unit size the pattern was written for. ReadFrom holds
// the lines the edit started from, as the pattern's file had them then, unscaled and not moved.
// Null for a new pattern.
public sealed record ApplyRequest(string Name, string PatText, string? ExpectedLibraryText, double? MmPerUnit,
    RawSample? ReadFrom = null);

// One Apply, start to finish, in the order that keeps the library and the drawing safe:
// every check, then the file, then the hatches. Returns the pipe's reply. Throws when
// nothing was changed.
public static class ApplyJob
{
    public static string Run(IHatchDrawing drawing, string folder, ApplyRequest request, DateTime now)
    {
        var name = request.Name;
        PatternLibrary.ValidateName(name);
        var text = PatternLibrary.ToPatText(request.PatText);
        var file = PatternCheck.Parse(text);

        // The window reloads the drawing after any refusal, and so picks up the new unit.
        if (request.MmPerUnit is { } mm && !PatternCheck.Close(mm / drawing.MmPerUnit, 1.0))
            return Refuse("The drawing's units changed since this pattern was opened. Nothing was changed. Press Apply again. If the editor is empty, open the pattern first.");

        if (new LibraryRules(drawing, folder).Refusal(name) is { } refusal) return Refuse(refusal);
        var hatches = drawing.Hatches();

        // Every drawing shares the library, so a different pattern is not replaced until the
        // window says it may be.
        var existing = PatternLibrary.ReadExisting(folder, name);
        if (existing is not null && PatternLibrary.IsClash(existing, text, request.ExpectedLibraryText))
            return Protocol.NameTaken(name, existing);

        var start = new PatternStart(request.ReadFrom, FamiliesOf(existing));
        var decision = ApplyPlan.Decide(hatches, name);
        var saved = PatternLibrary.Save(folder, name, text, now);
        try
        {
            var result = drawing.Change(decision.ToApply, hatch => PatternSwap.Change(hatch, name, file, start));
            return Protocol.Applied(result, decision.SkippedLocked);
        }
        catch (Exception applyError)
        {
            try
            {
                saved.Restore();
            }
            catch (Exception restoreError)
            {
                throw new InvalidOperationException(
                    $"{applyError.Message} The pattern file could not be put back either: {restoreError.Message} {saved.HowToRecover}",
                    applyError);
            }
            throw;
        }
    }

    // The library's own version of the pattern, or null when there is none that can be read.
    private static IReadOnlyList<PatFamily>? FamiliesOf(string? patText)
    {
        if (patText is null) return null;
        try
        {
            return PatternCheck.Parse(patText);
        }
        catch (ArgumentException)
        {
            return null;
        }
    }

    private static string Refuse(string message) => Protocol.Error(message);
}
