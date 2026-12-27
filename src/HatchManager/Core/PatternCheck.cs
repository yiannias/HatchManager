using System.Globalization;

namespace HatchManager.Core;

// One line of a .pat file, as written: angle in degrees, start point, the step to the next
// line (along it and across it), and dashes.
public sealed record PatFamily(double AngleDeg, double X, double Y, double Along, double Across, IReadOnlyList<double> Dashes);

// Works out what AutoCAD should store for a hatch, and compares it with what it did store.
// Pure on purpose, so the tests need no AutoCAD.
public static class PatternCheck
{
    // The pattern lines of a file with one pattern. Throws when a line cannot be read.
    public static IReadOnlyList<PatFamily> Parse(string patText)
    {
        var families = new List<PatFamily>();
        foreach (var raw in patText.Split('\n'))
        {
            var line = raw.Split(';')[0].Trim();
            if (line.Length == 0 || line[0] == '*') continue;
            var numbers = new List<double>();
            foreach (var field in line.Split(','))
            {
                if (!double.TryParse(field.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var number)
                    || double.IsNaN(number) || double.IsInfinity(number))
                    throw new ArgumentException($"The pattern has a line that cannot be read: {line}");
                numbers.Add(number);
            }
            if (numbers.Count < 5)
                throw new ArgumentException($"The pattern has a line that cannot be read: {line}");
            families.Add(new PatFamily(numbers[0], numbers[1], numbers[2], numbers[3], numbers[4], numbers.Skip(5).ToList()));
        }
        if (families.Count == 0) throw new ArgumentException("The pattern has no lines.");
        return families;
    }

    // The lines AutoCAD should store for a hatch with this scale and angle. AutoCAD keeps
    // them with both already applied, and the step as a direction in the drawing (measured
    // in AutoCAD on October 16, 2026, spike/fixtures/capture.json).
    public static IReadOnlyList<RawLine> Expected(IReadOnlyList<PatFamily> families, double scale, double angleDeg) =>
        families.Select(f =>
        {
            var start = Turned(f.X * scale, f.Y * scale, angleDeg);
            var step = Turned(f.Along * scale, f.Across * scale, angleDeg + f.AngleDeg);
            return new RawLine(f.AngleDeg + angleDeg, start.X, start.Y, step.X, step.Y,
                f.Dashes.Select(d => d * scale).ToList());
        }).ToList();

    // A hatch's lines as another hatch with the same pattern would store them, at its own scale
    // and angle.
    public static IReadOnlyList<RawLine> AtScaleAndAngle(RawSample sample, double scale, double angleDeg)
    {
        double size = scale / sample.Scale, turn = angleDeg - sample.AngleDeg;
        return sample.Lines.Select(l =>
        {
            var start = Turned(l.BaseX * size, l.BaseY * size, turn);
            var step = Turned(l.OffsetX * size, l.OffsetY * size, turn);
            return new RawLine(l.AngleDeg + turn, start.X, start.Y, step.X, step.Y,
                l.Dashes.Select(d => d * size).ToList());
        }).ToList();
    }

    // How far the actual lines are from the expected ones, when they are the same lines, all
    // moved by one distance. Null when they are not.
    public static (double X, double Y)? ShiftBetween(IReadOnlyList<RawLine> expected, IReadOnlyList<RawLine> actual)
    {
        if (expected.Count == 0 || expected.Count != actual.Count) return null;
        var shift = (X: actual[0].BaseX - expected[0].BaseX, Y: actual[0].BaseY - expected[0].BaseY);
        return Matches(expected, actual, shift) ? shift : null;
    }

    public static bool Matches(IReadOnlyList<RawLine> expected, IReadOnlyList<RawLine> actual) =>
        Matches(expected, actual, (0, 0));

    // True when the stored lines are the expected ones, moved by `shift`, at the expected size.
    // An annotative hatch gets no allowance: AutoCAD stores it at its annotation scale, and
    // allowing one would hide an edit that only changes the pattern's size.
    public static bool Matches(IReadOnlyList<RawLine> expected, IReadOnlyList<RawLine> actual, (double X, double Y) shift) =>
        expected.Count > 0
        && expected.Count == actual.Count
        && expected.Zip(actual, (e, a) => SameLine(e, a, shift)).All(same => same);

    private static bool SameLine(RawLine e, RawLine a, (double X, double Y) shift) =>
        SameAngle(e.AngleDeg, a.AngleDeg)
        && CloseAfter(shift.X, e.BaseX, a.BaseX) && CloseAfter(shift.Y, e.BaseY, a.BaseY)
        && Close(e.OffsetX, a.OffsetX) && Close(e.OffsetY, a.OffsetY)
        && e.Dashes.Count == a.Dashes.Count
        && e.Dashes.Zip(a.Dashes, Close).All(same => same);

    // Far above float noise, and far below a change anybody could draw.
    public static bool Close(double a, double b) =>
        Math.Abs(a - b) <= 1e-6 * Math.Max(1.0, Math.Max(Math.Abs(a), Math.Abs(b)));

    // Close, for a number that was moved. Far from the drawing's zero, a little precision is
    // lost, but the distance itself must not loosen the check.
    private static bool CloseAfter(double shift, double expected, double actual) =>
        Math.Abs(actual - shift - expected)
        <= 1e-6 * Math.Max(1.0, Math.Abs(expected)) + 1e-9 * Math.Abs(shift);

    public static bool SameAngle(double a, double b)
    {
        double turn = Math.Abs(a - b) % 360.0;
        return Math.Min(turn, 360.0 - turn) <= 1e-6;
    }

    public static (double X, double Y) Turned(double x, double y, double degrees)
    {
        double turn = degrees * Math.PI / 180.0;
        double sin = Math.Sin(turn), cos = Math.Cos(turn);
        return (x * cos - y * sin, x * sin + y * cos);
    }
}
