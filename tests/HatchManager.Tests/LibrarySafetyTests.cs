using AcadBridge;
using HatchManager.Core;
using Xunit;

namespace HatchManager.Tests;

// The rules that keep an Apply from taking a built-in name, replacing another drawing's
// pattern, leaving a file behind, or stopping at one bad hatch.
public class LibrarySafetyTests
{
    private const string Old = "*BRICK, old\r\n0,0,0,0,2\r\n\r\n";
    private static readonly DateTime Noon = new(2026, 12, 22, 12, 0, 0);
    private const string New = "*BRICK, new\n0,0,0,0,8\n";

    [Fact]
    public void Built_in_names_are_known_even_when_the_drawing_does_not_use_them()
    {
        var names = BuiltInPatterns.Load(file => file switch
        {
            "acad.pat" => ";;*NOTREAL, a comment\r\n*SOLID, Solid fill\r\n45, 0,0, 0,.125\r\n*ONE,First\r\n0,0,0,0,1\r\n",
            "acadiso.pat" => "*Two ; no description\n0,0,0,0,1\n",
            _ => null,
        })!;

        Assert.Contains("one", names);
        Assert.Contains("TWO", names);
        Assert.Contains("SOLID", names);
        Assert.DoesNotContain("NOTREAL", names);
        Assert.DoesNotContain("BRICK", names);
    }

    [Fact]
    public void Without_either_pattern_file_the_names_are_unknown()
    {
        Assert.Null(BuiltInPatterns.Load(_ => null));
        Assert.NotNull(BuiltInPatterns.Load(file => file == "acadiso.pat" ? "*A\n0,0,0,0,1" : null));
    }

    [Fact]
    public void A_different_library_file_is_a_clash_until_its_exact_text_is_agreed_to()
    {
        Assert.True(PatternLibrary.IsClash(Old, New, null));
        Assert.True(PatternLibrary.IsClash(Old, New, "*BRICK, something else\r\n"));
        Assert.False(PatternLibrary.IsClash(Old, New, Old));
    }

    [Fact]
    public void No_file_or_the_same_pattern_is_not_a_clash()
    {
        Assert.False(PatternLibrary.IsClash(null, New, null));
        Assert.False(PatternLibrary.IsClash(PatternLibrary.ToPatText(New), New, null));
    }

    [Fact]
    public void A_pattern_file_elsewhere_is_reported_and_the_librarys_own_is_not()
    {
        Assert.Null(PatternLibrary.OtherFile(@"C:\Lib", "BRICK", null));
        Assert.Null(PatternLibrary.OtherFile(@"C:\Lib", "BRICK", @"c:\lib\brick.pat"));
        Assert.Equal(@"D:\Office\BRICK.pat", PatternLibrary.OtherFile(@"C:\Lib", "BRICK", @"D:\Office\BRICK.pat"));
    }

    [Fact]
    public void Restore_puts_the_old_file_back()
    {
        InTempFolder(dir =>
        {
            string path = Path.Combine(dir, "BRICK.pat");
            File.WriteAllText(path, Old);

            var saved = PatternLibrary.Save(dir, "BRICK", New, Noon);
            Assert.Equal(PatternLibrary.ToPatText(New), File.ReadAllText(path));
            string backup = Path.Combine(dir, "backups", "BRICK_2026-12-22_120000.pat");
            Assert.Equal(backup, saved.BackupPath);
            saved.Restore();

            Assert.Equal(Old, File.ReadAllText(path));
            Assert.Equal(Old, File.ReadAllText(backup));
            Assert.Equal(new[] { path }, Directory.GetFiles(dir));
        });
    }

    [Fact]
    public void Restore_removes_a_file_that_was_new()
    {
        InTempFolder(dir =>
        {
            var saved = PatternLibrary.Save(dir, "BRICK", New, Noon);
            Assert.Null(saved.BackupPath);
            saved.Restore();
            Assert.Empty(Directory.GetFiles(dir));
        });
    }

    [Fact]
    public void Every_version_is_kept_through_many_edits_and_only_once()
    {
        InTempFolder(dir =>
        {
            File.WriteAllText(Path.Combine(dir, "BRICK.pat"), Old);
            for (int spacing = 3; spacing <= 5; spacing++)
                PatternLibrary.Save(dir, "BRICK", $"*BRICK\n0,0,0,0,{spacing}", Noon); // all in one second
            // Back to a version that is already kept.
            PatternLibrary.Save(dir, "BRICK", "*BRICK\n0,0,0,0,3", Noon.AddHours(1));
            PatternLibrary.Save(dir, "BRICK", "*BRICK\n0,0,0,0,9", Noon.AddHours(2));

            var kept = Directory.GetFiles(Path.Combine(dir, "backups")).Select(File.ReadAllText).ToList();
            Assert.Equal(4, kept.Count); // the original, 3, 4, and 5
            Assert.Contains(Old, kept);
        });
    }

    [Fact]
    public void ReadExisting_is_null_without_a_file_and_refuses_a_bad_name()
    {
        InTempFolder(dir =>
        {
            Assert.Null(PatternLibrary.ReadExisting(dir, "BRICK"));
            Assert.Throws<ArgumentException>(() => PatternLibrary.ReadExisting(dir, "..\\x"));
        });
    }

    [Fact]
    public void One_refused_hatch_does_not_stop_the_rest()
    {
        var changed = new List<int>();
        var result = ApplyEach.Run(new[] { 1, 2, 3, 4 }, n =>
        {
            if (n % 2 == 0) throw new InvalidOperationException($"bad {n}");
            changed.Add(n);
        });

        Assert.Equal(new[] { 1, 3 }, changed);
        Assert.Equal(new ApplyEachResult(2, 2, "bad 2 (1); bad 4 (1)"), result);
    }

    [Fact]
    public void An_apply_where_every_hatch_is_refused_fails_as_a_whole()
    {
        var error = Assert.Throws<InvalidOperationException>(() =>
            ApplyEach.Run(new[] { 1, 2 }, _ => throw new InvalidOperationException("too dense")));
        Assert.Contains("nothing was changed", error.Message);
        Assert.Contains("too dense", error.Message);
    }

    [Fact]
    public void An_apply_with_no_hatches_is_fine()
    {
        Assert.Equal(new ApplyEachResult(0, 0, null), ApplyEach.Run(Array.Empty<int>(), _ => { }));
    }

    [Theory]
    [InlineData(1, 1, "Inches", 25.4)]        // the drawing's unit wins over MEASUREMENT
    [InlineData(2, 0, "Inches", 304.8)]       // feet
    [InlineData(4, 0, "Millimeters", 1.0)]
    [InlineData(5, 1, "Millimeters", 10.0)]
    [InlineData(6, 1, "Millimeters", 1000.0)] // metres
    [InlineData(0, 0, "Inches", 25.4)]        // no unit: MEASUREMENT decides
    [InlineData(0, 1, "Millimeters", 1.0)]
    [InlineData(18, 1, "Millimeters", 1.0)]   // astronomical units: not a building
    public void Drawing_units_come_from_insunits_first(int insunits, int measurement, string unit, double mm)
    {
        Assert.Equal((unit, mm), DrawingUnits.From(insunits, measurement));
    }

    [Fact]
    public void ToPatText_refuses_lines_AutoCAD_cannot_read()
    {
        string longest = "0,0,0,0," + new string('1', 72);
        Assert.Equal(80, longest.Length);
        PatternLibrary.ToPatText("*A\n" + longest);
        Assert.Contains("80 characters",
            Assert.Throws<ArgumentException>(() => PatternLibrary.ToPatText("*A\n" + longest + "1")).Message);

        PatternLibrary.ToPatText("*A\n0,0,0,0,1,1,-1,1,-1,1,-1");
        Assert.Contains("6 dashes",
            Assert.Throws<ArgumentException>(() => PatternLibrary.ToPatText("*A\n0,0,0,0,1,1,-1,1,-1,1,-1,1")).Message);
    }

    [Fact]
    public void Work_either_runs_or_is_given_up_never_both()
    {
        var late = new WorkTicket();
        Assert.True(late.TryAbandon());
        Assert.False(late.TryStart());

        var running = new WorkTicket();
        Assert.True(running.TryStart());
        Assert.False(running.TryAbandon()); // so the user is told it may still finish
        Assert.Contains("may still finish", WorkTicket.StillWorkingMessage);
    }

    [Fact]
    public void The_pattern_is_read_from_the_most_certain_hatch()
    {
        HatchRecord Hatch(long id, double scale, bool moved, bool annotative = false) =>
            new("BRICK", PatternKind.CustomDefined, false, false, false, scale, 0.0, id, moved, annotative);

        var use = Assert.Single(PatternGrouping.Group(new[]
        {
            Hatch(1, 1.0, true), Hatch(2, 2.0, true), Hatch(3, 1.0, false), Hatch(4, 3.0, false),
        }).Patterns);
        Assert.Equal(new long[] { 3, 4, 2 }, use.Samples.Select(s => s.FirstHatchId));

        // Annotative hatches come after plain ones, even at the same scale, and before moved ones.
        use = Assert.Single(PatternGrouping.Group(new[]
        {
            Hatch(1, 1.0, true), Hatch(2, 2.0, false, true), Hatch(3, 3.0, false, true), Hatch(4, 3.0, false),
        }).Patterns);
        Assert.Equal(new long[] { 4, 2, 1 }, use.Samples.Select(s => s.FirstHatchId));
    }

    private static void InTempFolder(Action<string> test)
    {
        var dir = Path.Combine(Path.GetTempPath(), "hm-tests-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        try { test(dir); }
        finally { Directory.Delete(dir, recursive: true); }
    }
}
