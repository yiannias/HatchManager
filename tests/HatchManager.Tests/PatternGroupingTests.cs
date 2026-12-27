using HatchManager.Core;
using Xunit;

namespace HatchManager.Tests;

public class PatternGroupingTests
{
    private static HatchRecord Hatch(
        string name,
        long id,
        double scale = 1.0,
        double angle = 0.0,
        bool solid = false,
        bool gradient = false,
        bool xref = false,
        PatternKind kind = PatternKind.Predefined) =>
        new(name, kind, solid, gradient, xref, scale, angle, id);

    [Fact]
    public void Names_group_case_insensitively_and_keep_the_first_spelling()
    {
        var result = PatternGrouping.Group(new[]
        {
            Hatch("ANSI31", 1),
            Hatch("ansi31", 2),
            Hatch("Ansi31", 3),
            Hatch("NET", 4),
        });

        Assert.Collection(result.Patterns,
            use =>
            {
                Assert.Equal("ANSI31", use.Name);
                Assert.Equal(3, use.Count);
            },
            use =>
            {
                Assert.Equal("NET", use.Name);
                Assert.Equal(1, use.Count);
            });
    }

    [Fact]
    public void Names_sort_naturally()
    {
        var result = PatternGrouping.Group(new[]
        {
            Hatch("ANSI10", 1),
            Hatch("ANSI2", 2),
            Hatch("ansi1", 3),
        });

        Assert.Equal(new[] { "ansi1", "ANSI2", "ANSI10" }, result.Patterns.Select(p => p.Name));
    }

    [Fact]
    public void Xref_hatches_are_excluded_from_names_and_gradients()
    {
        var result = PatternGrouping.Group(new[]
        {
            Hatch("ANSI31", 1),
            Hatch("ANSI37", 2, xref: true),
            Hatch("GRADIENT", 3, gradient: true, xref: true),
        });

        Assert.Single(result.Patterns);
        Assert.Equal("ANSI31", result.Patterns[0].Name);
        Assert.Equal(0, result.GradientsSkipped);
    }

    [Fact]
    public void Gradients_are_counted_in_GradientsSkipped_and_not_listed()
    {
        var result = PatternGrouping.Group(new[]
        {
            Hatch("LINEAR", 1, gradient: true),
            Hatch("LINEAR", 2, gradient: true),
            Hatch("ANSI31", 3),
        });

        Assert.Equal(2, result.GradientsSkipped);
        Assert.Single(result.Patterns);
        Assert.Equal("ANSI31", result.Patterns[0].Name);
    }

    [Fact]
    public void A_solid_hatch_is_marked_solid()
    {
        var result = PatternGrouping.Group(new[]
        {
            Hatch("SOLID", 1, solid: true),
            Hatch("SOLID", 2, solid: true),
            Hatch("ANSI31", 3),
        });

        var solid = result.Patterns.Single(p => p.Name == "SOLID");
        Assert.True(solid.Solid);
        Assert.Equal(2, solid.Count);
        Assert.False(result.Patterns.Single(p => p.Name == "ANSI31").Solid);
    }

    [Fact]
    public void Two_scales_give_two_sample_keys_with_the_first_hatch_first()
    {
        var result = PatternGrouping.Group(new[]
        {
            Hatch("ANSI31", 10, scale: 2.0),
            Hatch("ANSI31", 11, scale: 1.0),
            Hatch("ANSI31", 12, scale: 2.0),
        });

        var samples = result.Patterns.Single().Samples;
        Assert.Collection(samples,
            key =>
            {
                Assert.Equal(2.0, key.Scale);
                Assert.Equal(10, key.FirstHatchId);
            },
            key =>
            {
                Assert.Equal(1.0, key.Scale);
                Assert.Equal(11, key.FirstHatchId);
            });
    }

    [Fact]
    public void Scales_and_angles_within_1e9_count_as_the_same_sample()
    {
        var result = PatternGrouping.Group(new[]
        {
            Hatch("ANSI31", 1, scale: 1.0, angle: 45.0),
            Hatch("ANSI31", 2, scale: 1.0 + 1e-12, angle: 45.0 - 1e-12),
        });

        Assert.Single(result.Patterns.Single().Samples);
    }

    [Fact]
    public void A_different_angle_is_a_different_sample()
    {
        var result = PatternGrouping.Group(new[]
        {
            Hatch("ANSI31", 1, angle: 0.0),
            Hatch("ANSI31", 2, angle: 90.0),
        });

        Assert.Equal(2, result.Patterns.Single().Samples.Count);
    }

    [Fact]
    public void Kind_comes_from_the_first_hatch_of_a_name()
    {
        var result = PatternGrouping.Group(new[]
        {
            Hatch("MYPAT", 1, kind: PatternKind.UserDefined),
            Hatch("MYPAT", 2, kind: PatternKind.CustomDefined),
        });

        Assert.Equal(PatternKind.UserDefined, result.Patterns.Single().Kind);
    }
}
