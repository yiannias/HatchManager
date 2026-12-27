namespace HatchManager.Core;

// A shape copied in AutoCAD, flat and in millimetres, as the window's tile can hold it. Pure on
// purpose: ClipboardShapes reads them out of AutoCAD, and the tests need no AutoCAD.
public abstract record CopiedShape
{
    public sealed record Line(Spot From, Spot To) : CopiedShape;
    // Counterclockwise from Start to End, in radians. A circle ends one full turn after it starts.
    public sealed record Arc(Spot Center, double Radius, double Start, double End) : CopiedShape;
    // A cubic Bezier: its two ends, and the two handles between them.
    public sealed record Curve(Spot From, Spot Handle1, Spot Handle2, Spot To) : CopiedShape;
    public sealed record Point(Spot At) : CopiedShape;
}

public readonly record struct Spot(double X, double Y)
{
    public static Spot operator +(Spot a, Spot b) => new(a.X + b.X, a.Y + b.Y);
    public static Spot operator -(Spot a, Spot b) => new(a.X - b.X, a.Y - b.Y);
    public static Spot operator *(Spot a, double k) => new(a.X * k, a.Y * k);
    public double Length => Math.Sqrt(X * X + Y * Y);
    public bool IsFinite => !(double.IsNaN(X) || double.IsInfinity(X) || double.IsNaN(Y) || double.IsInfinity(Y));
}

public static class CurveFit
{
    // Halvings of one stretch at the most, so that a curve with a jump in it still ends.
    private const int MaxDepth = 10;

    // Bezier pieces that follow a curve within `tolerance`. `at` and `slope` give its place and
    // its first derivative at a parameter. `breaks` are the parameters where pieces must meet,
    // from its start to its end: at a spline's knots its formula changes, and between them a
    // plain cubic spline comes out exact. The pieces come one at a time, so that the caller can
    // stop at a limit.
    public static IEnumerable<CopiedShape> Fit(Func<double, Spot> at, Func<double, Spot> slope, IReadOnlyList<double> breaks, double tolerance)
    {
        for (int i = 0; i + 1 < breaks.Count; i++)
            if (breaks[i + 1] > breaks[i])
                foreach (var piece in Between(at, slope, breaks[i], breaks[i + 1], tolerance, MaxDepth))
                    yield return piece;
    }

    private static IEnumerable<CopiedShape> Between(Func<double, Spot> at, Func<double, Spot> slope, double from, double to, double tolerance, int depth)
    {
        // A slope may differ on the two sides of a knot, so each is taken just inside its stretch.
        double inside = (to - from) * 1e-9, third = (to - from) / 3;
        var (start, end) = (at(from), at(to));
        var piece = new CopiedShape.Curve(start, start + slope(from + inside) * third, end - slope(to - inside) * third, end);
        if (depth > 0 && !Follows(piece, at, from, to, tolerance))
        {
            double middle = (from + to) / 2;
            foreach (var half in Between(at, slope, from, middle, tolerance, depth - 1)) yield return half;
            foreach (var half in Between(at, slope, middle, to, tolerance, depth - 1)) yield return half;
            yield break;
        }
        // Straight pieces are lines, which the editor can trim and extend.
        yield return IsStraight(piece, tolerance * 1e-3) ? new CopiedShape.Line(start, end) : piece;
    }

    private static bool Follows(CopiedShape.Curve piece, Func<double, Spot> at, double from, double to, double tolerance)
    {
        for (int i = 1; i < 8; i++)
        {
            double t = i / 8.0;
            if (!((Along(piece, t) - at(from + (to - from) * t)).Length <= tolerance)) return false;
        }
        return true;
    }

    public static Spot Along(CopiedShape.Curve c, double t)
    {
        double u = 1 - t;
        return c.From * (u * u * u) + c.Handle1 * (3 * u * u * t) + c.Handle2 * (3 * u * t * t) + c.To * (t * t * t);
    }

    private static bool IsStraight(CopiedShape.Curve c, double tolerance)
    {
        var along = c.To - c.From;
        double length = along.Length;
        if (length == 0) return false;
        double Off(Spot p) => Math.Abs((p.X - c.From.X) * along.Y - (p.Y - c.From.Y) * along.X) / length;
        double Far(Spot p) => ((p.X - c.From.X) * along.X + (p.Y - c.From.Y) * along.Y) / length;
        return Off(c.Handle1) <= tolerance && Off(c.Handle2) <= tolerance
            // A handle past an end would carry the curve past it too.
            && Between01(Far(c.Handle1) / length) && Between01(Far(c.Handle2) / length);
    }

    private static bool Between01(double part) => part >= -1e-9 && part <= 1 + 1e-9;

    // One stretch of a polyline. A bulge is the tangent of a quarter of its arc's angle, and
    // positive when the arc turns counterclockwise.
    public static CopiedShape Stretch(Spot from, Spot to, double bulge)
    {
        var chord = to - from;
        if (Math.Abs(bulge) < 1e-9) return new CopiedShape.Line(from, to);
        double radius = chord.Length * (1 + bulge * bulge) / (4 * Math.Abs(bulge));
        // From the middle of the chord to the center, to the left of the way it runs.
        double k = (1 - bulge * bulge) / (4 * bulge);
        var center = new Spot((from.X + to.X) / 2 - chord.Y * k, (from.Y + to.Y) / 2 + chord.X * k);
        var (first, last) = bulge > 0 ? (from, to) : (to, from);
        double start = Math.Atan2(first.Y - center.Y, first.X - center.X);
        double end = Math.Atan2(last.Y - center.Y, last.X - center.X);
        if (end <= start) end += 2 * Math.PI;
        return new CopiedShape.Arc(center, radius, start, end);
    }
}

// What was copied: the shapes, and how many things were left out, by kind.
public sealed record CopiedResult(IReadOnlyList<CopiedShape> Shapes, IReadOnlyDictionary<string, int> LeftOut)
{
    // Moves the shapes so that the point they hang on is 0, 0. That is where they were picked up
    // in AutoCAD, or their lower left corner when that is nowhere near them.
    public CopiedResult From(Spot? pickedUpAt)
    {
        var spots = Shapes.SelectMany(Corners).ToList();
        if (spots.Count == 0) return this;
        Spot low = new(spots.Min(s => s.X), spots.Min(s => s.Y)), high = new(spots.Max(s => s.X), spots.Max(s => s.Y));
        double near = Math.Max(high.X - low.X, high.Y - low.Y);
        bool useIt = pickedUpAt is { } p
            && p.X >= low.X - near && p.X <= high.X + near && p.Y >= low.Y - near && p.Y <= high.Y + near;
        var origin = useIt ? pickedUpAt!.Value : low;
        return this with { Shapes = Shapes.Select(shape => Moved(shape, origin)).ToList() };
    }

    // Points around a shape. An arc counts as its whole circle, which is close enough here.
    private static IEnumerable<Spot> Corners(CopiedShape shape) => shape switch
    {
        CopiedShape.Line l => new[] { l.From, l.To },
        CopiedShape.Arc a => new[] { a.Center - new Spot(a.Radius, a.Radius), a.Center + new Spot(a.Radius, a.Radius) },
        CopiedShape.Curve c => new[] { c.From, c.Handle1, c.Handle2, c.To },
        CopiedShape.Point p => new[] { p.At },
        _ => Array.Empty<Spot>(),
    };

    private static CopiedShape Moved(CopiedShape shape, Spot o) => shape switch
    {
        CopiedShape.Line l => new CopiedShape.Line(l.From - o, l.To - o),
        CopiedShape.Arc a => a with { Center = a.Center - o },
        CopiedShape.Curve c => new CopiedShape.Curve(c.From - o, c.Handle1 - o, c.Handle2 - o, c.To - o),
        CopiedShape.Point p => new CopiedShape.Point(p.At - o),
        _ => shape,
    };
}
