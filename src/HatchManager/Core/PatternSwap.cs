namespace HatchManager.Core;

// One hatch, as the swap needs it. HatchApplier.cs has the AutoCAD one. The tests have
// stand-ins, including one that keeps its old pattern.
public interface IHatch
{
    string PatternName { get; }
    double Scale { get; set; }
    double AngleDeg { get; set; }
    (double X, double Y) Origin { get; set; }
    bool Doubled { get; set; }
    bool Annotative { get; }

    // Points the hatch at <name>.pat. AutoCAD may reset the settings above when it does.
    void SetPattern(string name);

    // Works out the hatch's lines again.
    void Evaluate();

    // The pattern lines the hatch stores now.
    IReadOnlyList<RawLine> Lines();
}

// Changes one hatch's pattern, and proves it: what AutoCAD stored is read back and compared
// with the file. Throws when it is not the same, and the caller then undoes the hatch.
public static class PatternSwap
{
    // Whether AutoCAD's own setting says that a hatch's starting point was set by hand.
    public static bool IsMoved((double X, double Y) origin) =>
        Math.Abs(origin.X) > 1e-9 || Math.Abs(origin.Y) > 1e-9;

    public const string KeptOldMessage = "AutoCAD did not take the new pattern";

    // `start` finds where the hatch's pattern starts now (see PatternStart), and the new
    // pattern starts there too.
    public static void Change(IHatch hatch, string name, IReadOnlyList<PatFamily> file, PatternStart start)
    {
        var at = start.Of(hatch);
        var before = (hatch.Scale, hatch.AngleDeg, hatch.Doubled, hatch.Annotative);

        // The order measured in AutoCAD on October 16, 2026: the pattern, then the settings.
        hatch.SetPattern(name);
        hatch.Scale = before.Scale;
        hatch.AngleDeg = before.AngleDeg;
        hatch.Origin = at;
        if (hatch.Doubled != before.Doubled) hatch.Doubled = before.Doubled;
        hatch.Evaluate();
        if (Took()) return;

        // The order Autodesk documents: settings count only once the pattern is set again.
        hatch.SetPattern(name);
        hatch.Evaluate();
        if (!Took()) throw new InvalidOperationException(KeptOldMessage);

        bool Took() =>
            string.Equals(hatch.PatternName, name, StringComparison.OrdinalIgnoreCase)
            && PatternCheck.Close(hatch.Scale, before.Scale)
            && PatternCheck.SameAngle(hatch.AngleDeg, before.AngleDeg)
            && PatternCheck.Close(hatch.Origin.X, at.X)
            && PatternCheck.Close(hatch.Origin.Y, at.Y)
            && hatch.Doubled == before.Doubled
            && hatch.Annotative == before.Annotative
            && PatternCheck.Matches(
                PatternCheck.Expected(file, before.Scale, before.AngleDeg), hatch.Lines(), at);
    }
}
