using HatchManager.Core;
using Xunit;

namespace HatchManager.Tests;

public class CopiedShapesTests
{
    private static Spot At(CopiedShape.Arc arc, double angle) =>
        arc.Center + new Spot(Math.Cos(angle), Math.Sin(angle)) * arc.Radius;

    private static void Near(Spot expected, Spot actual) => Assert.True((expected - actual).Length < 1e-9, $"{expected} and {actual}");

    [Fact]
    public void A_cubic_comes_out_as_itself()
    {
        var curve = new CopiedShape.Curve(new(0, 0), new(1, 3), new(4, -2), new(6, 1));
        Spot Slope(double t) => (curve.Handle1 - curve.From) * (3 * (1 - t) * (1 - t))
            + (curve.Handle2 - curve.Handle1) * (6 * (1 - t) * t) + (curve.To - curve.Handle2) * (3 * t * t);
        var piece = Assert.IsType<CopiedShape.Curve>(Assert.Single(
            CurveFit.Fit(t => CurveFit.Along(curve, t), Slope, new[] { 0.0, 1.0 }, 1e-6)));
        Assert.True((piece.Handle1 - curve.Handle1).Length < 1e-6);
        Assert.True((piece.Handle2 - curve.Handle2).Length < 1e-6);
    }

    [Fact]
    public void An_ellipse_is_followed_within_the_tolerance_with_no_gaps()
    {
        static Spot At(double t) => new(40 * Math.Cos(t), 10 * Math.Sin(t));
        static Spot Slope(double t) => new(-40 * Math.Sin(t), 10 * Math.Cos(t));
        var pieces = CurveFit.Fit(At, Slope, new[] { 0, 2 * Math.PI }, 0.01).Cast<CopiedShape.Curve>().ToList();
        Assert.InRange(pieces.Count, 4, 32);
        for (int i = 0; i < pieces.Count; i++)
        {
            Near(pieces[i].To, pieces[(i + 1) % pieces.Count].From);
            for (double t = 0; t <= 1; t += 0.05)
            {
                var p = CurveFit.Along(pieces[i], t);
                Assert.InRange(Math.Sqrt(p.X * p.X / 1600 + p.Y * p.Y / 100), 0.999, 1.001);
            }
        }
    }

    [Fact]
    public void A_straight_curve_is_a_line_and_a_jump_still_ends()
    {
        Assert.Equal(new CopiedShape.Line(new(0, 0), new(3, 6)), Assert.Single(
            CurveFit.Fit(t => new(3 * t, 6 * t), _ => new(3, 6), new[] { 0.0, 1.0 }, 0.01)));
        // Straight, but it runs past its end and comes back.
        CopiedShape.Curve past = new(new(0, 0), new(3, 0), new(0.5, 0), new(1, 0));
        Assert.DoesNotContain(CurveFit.Fit(t => CurveFit.Along(past, t),
            t => new(9 * (1 - t) * (1 - t) - 15 * (1 - t) * t + 1.5 * t * t, 0), new[] { 0.0, 1.0 }, 0.01),
            piece => piece == new CopiedShape.Line(new(0, 0), new(1, 0)));
        Assert.NotEmpty(CurveFit.Fit(t => new(t < 0.4 ? 0 : 9, t), _ => new(0, 1), new[] { 0.0, 1.0 }, 0.01));
    }

    [Theory]
    [InlineData(1)]
    [InlineData(-1)]
    [InlineData(0.3)]
    [InlineData(-2.5)]
    public void A_bulge_is_an_arc_between_the_same_points(double bulge)
    {
        Spot from = new(2, 1), to = new(5, 7);
        var arc = Assert.IsType<CopiedShape.Arc>(CurveFit.Stretch(from, to, bulge));
        Assert.Equal(4 * Math.Atan(Math.Abs(bulge)), arc.End - arc.Start, 9);
        Near(bulge > 0 ? from : to, At(arc, arc.Start));
        Near(bulge > 0 ? to : from, At(arc, arc.End));
        // Counterclockwise from `from` to `to` passes to the right of the chord.
        var middle = At(arc, (arc.Start + arc.End) / 2);
        double side = (to.X - from.X) * (middle.Y - from.Y) - (to.Y - from.Y) * (middle.X - from.X);
        Assert.Equal(-Math.Sign(bulge), Math.Sign(side));
    }

    [Fact]
    public void No_bulge_is_a_line() =>
        Assert.Equal(new CopiedShape.Line(new(0, 0), new(1, 1)), CurveFit.Stretch(new(0, 0), new(1, 1), 0));

    // AutoCAD's own layout, as ClipboardInfo in clipdata.h.
    private static byte[] Clipboard(string path, double x, double y)
    {
        var data = new byte[1120];
        System.Text.Encoding.Unicode.GetBytes(path).CopyTo(data, 0);
        BitConverter.GetBytes(x).CopyTo(data, 1056);
        BitConverter.GetBytes(y).CopyTo(data, 1064);
        return data;
    }

    [Fact]
    public void The_clipboard_names_a_drawing_and_a_point()
    {
        const string path = @"C:\Temp\A$C1234.DWG";
        Assert.Equal(new CopiedFile(path, new Spot(12.5, -3)), CopiedFile.Read(Clipboard(path, 12.5, -3)));
        Assert.Equal(new CopiedFile(path, null), CopiedFile.Read(Clipboard(path, double.NaN, 0)));
        // Rhino writes the path alone, with no end mark.
        Assert.Equal(new CopiedFile(path, null), CopiedFile.Read(System.Text.Encoding.Unicode.GetBytes(path)));
    }

    [Theory]
    [InlineData("")]
    [InlineData(@"\server\share\a.dwg")]
    [InlineData(@"C:\Temp\a.exe")]
    [InlineData("a.dwg")]
    public void Anything_else_on_the_clipboard_is_not_a_copy(string text) =>
        Assert.Null(CopiedFile.Read(Clipboard(text, 0, 0)));

    [Fact]
    public void Whole_drawings_and_scraps_on_the_clipboard_are_not_a_copy()
    {
        Assert.Null(CopiedFile.Read(System.Text.Encoding.ASCII.GetBytes("AC1032 and then the rest of a drawing")));
        Assert.Null(CopiedFile.Read(new byte[] { 65 }));
        Assert.Null(CopiedFile.Read(Array.Empty<byte>()));
    }

    [Fact]
    public void The_newest_autocad_format_comes_first() =>
        Assert.Equal(new[] { "AutoCAD.r22", "AutoCAD-LT21", "AutoCAD.r9" },
            CopiedFile.FormatsIn(new[] { "Text", "AutoCAD.r9", "AutoCAD.r22", "AutoCAD.rx", "AutoCAD-LT21", "AutoCAD.r" }));

    [Fact]
    public void Shapes_hang_where_they_were_picked_up_or_on_their_corner()
    {
        var copied = new CopiedResult(new CopiedShape[] { new CopiedShape.Line(new(100, 200), new(110, 205)) },
            new Dictionary<string, int>());
        Assert.Equal(new CopiedShape.Line(new(-5, 0), new(5, 5)), copied.From(new Spot(105, 200)).Shapes[0]);
        // Too far to see, or not known.
        Assert.Equal(new CopiedShape.Line(new(0, 0), new(10, 5)), copied.From(new Spot(0, 0)).Shapes[0]);
        Assert.Equal(new CopiedShape.Line(new(0, 0), new(10, 5)), copied.From(null).Shapes[0]);
        Assert.Empty(new CopiedResult(Array.Empty<CopiedShape>(), new Dictionary<string, int>()).From(null).Shapes);
    }

    // The same text as copied_shapes_json_shape in the Rust protocol crate.
    [Fact]
    public void Copied_shapes_have_the_names_the_window_reads() =>
        Assert.Equal("""{"type":"Copied","payload":{"shapes":[{"kind":"line","from":[0,0],"to":[1,2]},{"kind":"arc","center":[3,4],"radius":5,"start":0,"end":1.5},{"kind":"curve","control":[[0,0],[1,1],[2,1],[3,0]]},{"kind":"point","at":[6,7]}],"left_out":[{"kind":"text","count":2}]}}""",
            Protocol.Copied(new CopiedResult(new CopiedShape[]
            {
                new CopiedShape.Line(new(0, 0), new(1, 2)),
                new CopiedShape.Arc(new(3, 4), 5, 0, 1.5),
                new CopiedShape.Curve(new(0, 0), new(1, 1), new(2, 1), new(3, 0)),
                new CopiedShape.Point(new(6, 7)),
            }, new Dictionary<string, int> { ["text"] = 2 })));
}
