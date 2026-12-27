using HatchManager.Core;
using Xunit;

namespace HatchManager.Tests;

public class ApplyPlanTests
{
    private static HatchRecord Hatch(string name, long id, bool inXref = false) =>
        new(name, PatternKind.Predefined, false, false, inXref, 1.0, 0.0, id);

    [Fact]
    public void Decide_skips_hatches_on_locked_layers_and_counts_them()
    {
        var hatches = new[]
        {
            (Hatch("ANSI31", 1), false),
            (Hatch("ANSI31", 2), true),
            (Hatch("ANSI31", 3), true),
        };

        var decision = ApplyPlan.Decide(hatches, "ANSI31");

        Assert.Equal(new long[] { 1 }, decision.ToApply.Select(h => h.Id));
        Assert.Equal(2, decision.SkippedLocked);
    }

    [Fact]
    public void Decide_matches_names_case_insensitively()
    {
        var hatches = new[]
        {
            (Hatch("ansi31", 1), false),
            (Hatch("ANSI31", 2), false),
            (Hatch("ANSI32", 3), false),
        };

        var decision = ApplyPlan.Decide(hatches, "Ansi31");

        Assert.Equal(new long[] { 1, 2 }, decision.ToApply.Select(h => h.Id));
        Assert.Equal(0, decision.SkippedLocked);
    }

    [Fact]
    public void Decide_excludes_xref_hatches_from_both_lists()
    {
        var hatches = new[]
        {
            (Hatch("ANSI31", 1, inXref: true), false),
            (Hatch("ANSI31", 2, inXref: true), true),
            (Hatch("ANSI31", 3), false),
        };

        var decision = ApplyPlan.Decide(hatches, "ANSI31");

        Assert.Equal(new long[] { 3 }, decision.ToApply.Select(h => h.Id));
        Assert.Equal(0, decision.SkippedLocked);
    }

    [Fact]
    public void Decide_excludes_solid_and_gradient_hatches()
    {
        var solid = new HatchRecord("ANSI31", PatternKind.Predefined, true, false, false, 1.0, 0.0, 1);
        var gradient = new HatchRecord("ANSI31", PatternKind.Predefined, false, true, false, 1.0, 0.0, 2);
        var pattern = Hatch("ANSI31", 3);

        var decision = ApplyPlan.Decide(new[] { (solid, false), (gradient, false), (pattern, false) }, "ANSI31");

        Assert.Equal(new long[] { 3 }, decision.ToApply.Select(h => h.Id));
        Assert.Equal(0, decision.SkippedLocked);
    }

    [Theory]
    [InlineData("")]
    [InlineData("   ")]
    [InlineData(".")]
    [InlineData("..")]
    [InlineData("..\\x")]
    [InlineData("a/b")]
    [InlineData("a\\b")]
    [InlineData("a:b")]
    [InlineData("a b")]
    [InlineData("a.b")]
    [InlineData("café")]
    [InlineData("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456")] // 33 characters
    [InlineData("-BRICK")]
    [InlineData("_BRICK")]
    [InlineData("$BRICK")]
    public void ValidateName_rejects_names_outside_the_autocad_rule(string name)
    {
        var error = Assert.Throws<ArgumentException>(() => PatternLibrary.ValidateName(name));
        Assert.Equal(
            "Pattern names for AutoCAD start with a letter or a digit, and can use letters, digits, -, _ and $ (up to 31 characters).",
            error.Message);
    }

    [Theory]
    [InlineData("ANSI31")]
    [InlineData("JUMBO_MODULAR_M")]
    [InlineData("my-pat$2")]
    [InlineData("ABCDEFGHIJKLMNOPQRSTUVWXYZ01234")] // 31 characters
    public void ValidateName_accepts_names_within_the_rule(string name)
    {
        PatternLibrary.ValidateName(name);
    }

    [Theory]
    [InlineData("C:\\Support", "C:\\Support", "C:\\Support")]
    [InlineData("C:\\Support;D:\\Other", "d:\\other\\", "C:\\Support;D:\\Other")]
    [InlineData("C:\\Support;D:\\Other", "d:\\support\\", "C:\\Support;D:\\Other;d:\\support\\")]
    [InlineData("C:\\Support\\", "C:\\Support", "C:\\Support\\")]
    [InlineData("C:\\Other", "C:\\Support", "C:\\Other;C:\\Support")]
    [InlineData("C:\\Other;", "C:\\Support", "C:\\Other;C:\\Support")]
    [InlineData("", "C:\\Support", "C:\\Support")]
    public void MergeSupportPath_appends_only_when_missing(string current, string folder, string expected)
    {
        Assert.Equal(expected, PatternLibrary.MergeSupportPath(current, folder));
    }

    [Fact]
    public void MergeSupportPath_keeps_existing_entries_in_order()
    {
        Assert.Equal("B;A;C", PatternLibrary.MergeSupportPath("B;A", "C"));
    }

    [Theory]
    [InlineData("*A, x", "*A, x\r\n\r\n")]
    [InlineData("*A, x\n", "*A, x\r\n\r\n")]
    [InlineData("*A, x\r\n", "*A, x\r\n\r\n")]
    [InlineData("*A\n1,0,0,0,1\n", "*A\r\n1,0,0,0,1\r\n\r\n")]
    [InlineData("*A\r\n1,0,0,0,1\r\n\r\n", "*A\r\n1,0,0,0,1\r\n\r\n")]
    public void ToPatText_normalizes_to_crlf_with_one_blank_last_line(string input, string expected)
    {
        Assert.Equal(expected, PatternLibrary.ToPatText(input));
    }

    [Fact]
    public void ToPatText_refuses_non_ascii_text()
    {
        var error = Assert.Throws<ArgumentException>(() => PatternLibrary.ToPatText("*A, café"));
        Assert.Contains("plain ASCII", error.Message);
    }

    [Fact]
    public void Save_refuses_non_ascii_text_and_writes_nothing()
    {
        var dir = NewTempFolder();
        try
        {
            Assert.Throws<ArgumentException>(() => PatternLibrary.Save(dir, "HMTEST", "*HMTEST, –", DateTime.Now));
            Assert.Empty(Directory.GetFiles(dir));
        }
        finally { Directory.Delete(dir, recursive: true); }
    }

    [Fact]
    public void UsesBuiltIn_finds_predefined_names_case_insensitively_and_ignores_custom_ones()
    {
        var hatches = new[]
        {
            new HatchRecord("Ansi31", PatternKind.Predefined, false, false, false, 1.0, 0.0, 1),
            new HatchRecord("MYPAT", PatternKind.CustomDefined, false, false, false, 1.0, 0.0, 2),
        };

        Assert.True(ApplyPlan.UsesBuiltIn(hatches, "ANSI31"));
        Assert.False(ApplyPlan.UsesBuiltIn(hatches, "MYPAT"));
        Assert.False(ApplyPlan.UsesBuiltIn(hatches, "NEWNAME"));
    }

    [Fact]
    public void Save_refuses_a_bad_name_and_writes_nothing()
    {
        var dir = NewTempFolder();
        try
        {
            Assert.Throws<ArgumentException>(() => PatternLibrary.Save(dir, "..\\x", "*x", DateTime.Now));
            Assert.Empty(Directory.GetFiles(dir));
        }
        finally { Directory.Delete(dir, recursive: true); }
    }

    private static string NewTempFolder()
    {
        var dir = Path.Combine(Path.GetTempPath(), "hm-tests-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        return dir;
    }
}
