namespace HatchManager.Core;

// Which hatches an Apply changes, and how many it skips because their layer is locked.
// Pure on purpose: the caller reads the layer lock and passes it in.
public sealed record ApplyDecision(IReadOnlyList<HatchRecord> ToApply, int SkippedLocked);

public static class ApplyPlan
{
    // True when any hatch uses `name` as a predefined (built-in) AutoCAD pattern.
    // Name matching is case-insensitive, as in Decide.
    public static bool UsesBuiltIn(IEnumerable<HatchRecord> hatches, string name) =>
        hatches.Any(h => h.Kind == PatternKind.Predefined
            && string.Equals(h.Name, name, StringComparison.OrdinalIgnoreCase));

    // Name matching is case-insensitive. Xref hatches are never changed. A hatch on a
    // locked layer is counted in SkippedLocked and is not written.
    public static ApplyDecision Decide(IEnumerable<(HatchRecord Hatch, bool LayerLocked)> hatches, string name)
    {
        var toApply = new List<HatchRecord>();
        int skipped = 0;
        foreach (var (hatch, layerLocked) in hatches)
        {
            // Solid and gradient fills are not pattern hatches, so Apply never changes them.
            if (hatch.InXref || hatch.IsSolid || hatch.IsGradient) continue;
            if (!string.Equals(hatch.Name, name, StringComparison.OrdinalIgnoreCase)) continue;
            if (layerLocked)
            {
                skipped++;
                continue;
            }
            toApply.Add(hatch);
        }
        return new ApplyDecision(toApply, skipped);
    }
}
