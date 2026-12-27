namespace HatchManager.Core;

// Where a hatch pattern comes from. Names match the Rust PatternKind (no serde rename).
public enum PatternKind
{
    Predefined,
    UserDefined,
    CustomDefined,
}

// One hatch as the reader sees it. Pure on purpose: the AutoCAD ObjectId is kept as
// its handle value (ObjectId.Handle.Value), so the tests need no AutoCAD types.
// Angles are in degrees; the reader converts from AutoCAD's radians.
public sealed record HatchRecord(
    string Name,
    PatternKind Kind,
    bool IsSolid,
    bool IsGradient,
    bool InXref,
    double Scale,
    double AngleDeg,
    long Id,
    bool OriginMoved = false,
    bool Annotative = false);

// One distinct (scale, angle) a pattern name is used with, and the first hatch that
// has it. The window reads definitions from that hatch.
public sealed record SampleKey(double Scale, double AngleDeg, long FirstHatchId);

// One pattern name with how many hatches use it. Names are case-insensitive and keep
// the spelling of the first hatch. Samples are in the order their first hatch appears, with
// the least certain ones last: annotative hatches, which AutoCAD stores at their annotation
// scale, then hatches whose starting point was set by hand, so that an edited pattern starts at
// the drawing's zero when it can.
public sealed record PatternUse(
    string Name,
    int Count,
    PatternKind Kind,
    bool Solid,
    IReadOnlyList<SampleKey> Samples);

public sealed record GroupResult(IReadOnlyList<PatternUse> Patterns, int GradientsSkipped);

// One pattern line as AutoCAD reports it: angle in degrees, base point, offset and
// dashes as stored, with no unit or scale math applied.
public sealed record RawLine(
    double AngleDeg,
    double BaseX,
    double BaseY,
    double OffsetX,
    double OffsetY,
    IReadOnlyList<double> Dashes);

// One hatch's pattern lines plus the scale and angle it was drawn with.
public sealed record RawSample(double Scale, double AngleDeg, IReadOnlyList<RawLine> Lines);

// The samples of one requested pattern name, one per distinct (scale, angle).
public sealed record PatternDefinitions(string Name, IReadOnlyList<RawSample> Samples);

public static class PatternGrouping
{
    // Scale and angle agree when they differ by less than this (the same tolerance the
    // Rust side uses for its sample comparison).
    public const double SampleTolerance = 1e-9;

    // Groups hatches by pattern name. Xref hatches are left out. Gradients are not
    // supported, so they are only counted in GradientsSkipped.
    public static GroupResult Group(IEnumerable<HatchRecord> hatches)
    {
        var byName = new Dictionary<string, Accumulator>(StringComparer.OrdinalIgnoreCase);
        int gradients = 0;

        foreach (var hatch in hatches)
        {
            if (hatch.InXref) continue;
            if (hatch.IsGradient)
            {
                gradients++;
                continue;
            }
            if (!byName.TryGetValue(hatch.Name, out var accumulator))
            {
                accumulator = new Accumulator(hatch.Name, hatch.Kind);
                byName.Add(hatch.Name, accumulator);
            }
            accumulator.Add(hatch);
        }

        var patterns = byName.Values
            .OrderBy(a => a.Name, NaturalComparer.Instance)
            .Select(a => a.ToUse())
            .ToList();
        return new GroupResult(patterns, gradients);
    }

    private sealed class Accumulator(string name, PatternKind kind)
    {
        private int _count;
        private bool _solid;
        private readonly List<(SampleKey Key, int Doubt)> _samples = new();

        private const int Annotative = 1, Moved = 2;

        public string Name { get; } = name;

        public void Add(HatchRecord hatch)
        {
            _count++;
            _solid |= hatch.IsSolid;
            int seen = _samples.FindIndex(s =>
                Math.Abs(s.Key.Scale - hatch.Scale) < SampleTolerance
                && Math.Abs(s.Key.AngleDeg - hatch.AngleDeg) < SampleTolerance);
            int doubt = hatch.OriginMoved ? Moved : hatch.Annotative ? Annotative : 0;
            var sample = (new SampleKey(hatch.Scale, hatch.AngleDeg, hatch.Id), doubt);
            if (seen < 0) _samples.Add(sample);
            else if (doubt < _samples[seen].Doubt) _samples[seen] = sample;
        }

        public PatternUse ToUse() =>
            new(Name, _count, kind, _solid,
                // OrderBy keeps the order of equals, so the first hatch stays first.
                _samples.OrderBy(s => s.Doubt).Select(s => s.Key).ToList());
    }
}

// Orders pattern names so that ANSI2 comes before ANSI10. Digit runs compare by value;
// other characters compare case-insensitively. Ties fall back to an ordinal compare so
// the order is total.
internal sealed class NaturalComparer : IComparer<string>
{
    public static readonly NaturalComparer Instance = new();

    public int Compare(string? x, string? y)
    {
        if (x is null || y is null) return Comparer<string?>.Default.Compare(x, y);

        int i = 0, j = 0;
        while (i < x.Length && j < y.Length)
        {
            if (char.IsDigit(x[i]) && char.IsDigit(y[j]))
            {
                int startX = i, startY = j;
                while (i < x.Length && char.IsDigit(x[i])) i++;
                while (j < y.Length && char.IsDigit(y[j])) j++;
                var numberX = x[startX..i].TrimStart('0');
                var numberY = y[startY..j].TrimStart('0');
                int byLength = numberX.Length.CompareTo(numberY.Length);
                int c = byLength != 0 ? byLength : string.CompareOrdinal(numberX, numberY);
                if (c != 0) return c;
            }
            else
            {
                int c = char.ToUpperInvariant(x[i]).CompareTo(char.ToUpperInvariant(y[j]));
                if (c != 0) return c;
                i++;
                j++;
            }
        }

        int rest = (x.Length - i).CompareTo(y.Length - j);
        return rest != 0 ? rest : string.CompareOrdinal(x, y);
    }
}
