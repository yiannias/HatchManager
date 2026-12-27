namespace HatchManager.Core;

// Finds how far a hatch's pattern was moved, so a change can keep it in place.
//
// Copying or moving a hatch moves its pattern lines, and AutoCAD's own origin setting does
// not say so (seen in AutoCAD on December 23, 2026). The only trace is in the stored lines.
// So the lines are compared with the pattern the edit was made from: the same lines, all
// moved by the same distance, give that distance. Pure on purpose, so the tests need no AutoCAD.
//
//   readFrom: the lines the edit started from, as the pattern's file had them then. It is never
//             a hatch's own lines, which may be moved.
//   library:  the pattern file the hatches may have now, from an earlier Apply.
public sealed class PatternStart(RawSample? readFrom, IReadOnlyList<PatFamily>? library)
{
    public const string UnknownMessage =
        "it has a different version of this pattern, so where its pattern starts is not known";

    public const string AnnotativeMessage =
        "it is annotative and stored at another scale, which this version cannot change";

    // The distance, in the drawing, from where the edited pattern would start to where this
    // hatch's pattern starts. Throws when the hatch has some other pattern.
    public (double X, double Y) Of(IHatch hatch)
    {
        var lines = hatch.Lines();
        var fromLibrary = library is null ? null
            : PatternCheck.ShiftBetween(PatternCheck.Expected(library, hatch.Scale, hatch.AngleDeg), lines);
        var fromRead = readFrom is null ? null
            : PatternCheck.ShiftBetween(PatternCheck.AtScaleAndAngle(readFrom, hatch.Scale, hatch.AngleDeg), lines);

        // Both can match: an edit that moved every line by one distance gives the old lines,
        // moved. Lines that are exactly where the edit started are those: an Undo brought them
        // back.
        if (IsNone(fromRead)) return fromRead!.Value;

        // Else the file is what the hatch has now. For a moved hatch after an Undo that can be
        // wrong, and then the pattern stays where it is. The other way round, every Apply would
        // slide it on (found in review, December 24, 2026).
        if ((fromLibrary ?? fromRead) is { } shift) return shift;

        throw new InvalidOperationException(hatch.Annotative ? AnnotativeMessage : UnknownMessage);
    }

    private static bool IsNone((double X, double Y)? shift) =>
        shift is { } s && PatternCheck.Close(s.X, 0) && PatternCheck.Close(s.Y, 0);
}
