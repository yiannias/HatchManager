#nullable enable
using System.Text.Json;
using HatchManager.Core;
using Xunit;

namespace HatchManager.Tests;

// A whole Apply, with stand-ins for AutoCAD. They follow what was measured in AutoCAD on
// October 16 and December 23, 2026, and also misbehave on purpose: one keeps its old pattern.
public class ApplyJobTests
{
    private static readonly DateTime Noon = new(2026, 12, 22, 12, 0, 0);
    private const string OldPat = "*BRICK\r\n0, 0,0, 0,2\r\n90, 0,0, 2,4, 2,-2\r\n\r\n";
    private const string NewPat = "*BRICK\n0, 0,0, 0,2\n90, 0,0, 2,4, 2,-2\n45, 1,0, 0,3\n";

    // How a stand-in AutoCAD behaves.
    private enum Behavior
    {
        Normal,           // settings count at once, as measured
        NeedsSecondSet,   // a new pattern resets the settings, and they count only when it is set again
        KeepsOldPattern,  // a cached file: the name changes and the lines do not
        LosesScale,       // the scale is never put back
        Refuses,          // AutoCAD throws, as for a hatch that is too dense
        IgnoresOrigin,    // the origin is stored, and the lines do not follow it
    }

    private sealed class FakeHatch : IHatch
    {
        private readonly string _folder;
        private readonly Behavior _behavior;
        private IReadOnlyList<PatFamily> _families = PatternCheck.Parse(OldPat);
        private double _scale, _linesScale, _angle, _linesAngle;
        private (double X, double Y) _origin;
        // Where the lines really start. A copy or a move changes this, and not the origin.
        private (double X, double Y) _start;

        public FakeHatch(string folder, Behavior behavior, double scale, double angle, (double, double) origin)
        {
            (_folder, _behavior, _origin, _start) = (folder, behavior, origin, origin);
            (_scale, _linesScale, _angle, _linesAngle) = (scale, scale, angle, angle);
        }

        public string PatternName { get; set; } = "BRICK";
        public (double X, double Y) Origin
        {
            get => _origin;
            set
            {
                var old = _origin;
                _origin = (value.X + OriginNoise, value.Y);
                if (_behavior is not (Behavior.IgnoresOrigin or Behavior.NeedsSecondSet))
                    _start = (_start.X + _origin.X - old.X, _start.Y + _origin.Y - old.Y);
            }
        }

        // AutoCAD's COPY and MOVE.
        public FakeHatch Moved(double x, double y)
        {
            var moved = Copy();
            moved._start = (_start.X + x, _start.Y + y);
            return moved;
        }

        public double OriginNoise { get; init; }
        public bool Doubled { get; set; }
        public bool Annotative { get; init; }
        public double AnnotationFactor { get; init; } = 1.0;

        public double Scale
        {
            get => _scale;
            set
            {
                if (_behavior == Behavior.LosesScale) return;
                _scale = value;
                if (_behavior != Behavior.NeedsSecondSet) _linesScale = value;
            }
        }

        public double AngleDeg
        {
            get => _angle;
            set
            {
                _angle = value;
                if (_behavior != Behavior.NeedsSecondSet) _linesAngle = value;
            }
        }

        public void SetPattern(string name)
        {
            PatternName = name;
            var before = _families;
            if (_behavior != Behavior.KeepsOldPattern)
                _families = PatternCheck.Parse(File.ReadAllText(Path.Combine(_folder, name + ".pat")));
            bool isNew = !PatternCheck.Matches(
                PatternCheck.Expected(before, 1, 0), PatternCheck.Expected(_families, 1, 0));
            if (_behavior != Behavior.NeedsSecondSet || isNew) (_scale, _angle) = (1, 0);
            (_linesScale, _linesAngle) = (_scale, _angle);
            _start = _behavior == Behavior.IgnoresOrigin ? (0, 0) : _origin;
        }

        public void Evaluate()
        {
            if (_behavior == Behavior.Refuses) throw new InvalidOperationException("eHatchTooDense");
        }

        public IReadOnlyList<RawLine> Lines() =>
            PatternCheck.Expected(_families, _linesScale * AnnotationFactor, _linesAngle)
                .Select(l => l with { BaseX = l.BaseX + _start.X, BaseY = l.BaseY + _start.Y }).ToList();

        public FakeHatch Copy() => (FakeHatch)MemberwiseClone();
    }

    private sealed class FakeDrawing : IHatchDrawing
    {
        public readonly Dictionary<long, FakeHatch> ById = new();
        public readonly HashSet<long> Locked = new();
        public double MmPerUnit { get; set; } = 25.4;
        public string? AcadPat { get; set; } = "*ANSI31\n45, 0,0, 0,.125\n";
        public string? FoundElsewhere { get; set; }
        public Action? DuringChange { get; set; }
        public int Changes { get; private set; }

        public IReadOnlyList<(HatchRecord Hatch, bool LayerLocked)> Hatches() =>
            ById.Select(h => (new HatchRecord(h.Value.PatternName, PatternKind.CustomDefined, false, false, false,
                h.Value.Scale, h.Value.AngleDeg, h.Key), Locked.Contains(h.Key))).ToList();

        public string? FindPatternFile(string fileName) => FoundElsewhere;
        public string? ReadPatternFile(string fileName) => fileName == "acad.pat" ? AcadPat : null;

        // As AcadHatchDrawing does it: every hatch on its own, inside one whole.
        public ApplyEachResult Change(IReadOnlyList<HatchRecord> hatches, Action<IHatch> change)
        {
            Changes++;
            DuringChange?.Invoke();
            return ApplyEach.Run(hatches, record =>
            {
                var trial = ById[record.Id].Copy();
                change(trial);
                ById[record.Id] = trial;
            });
        }
    }

    // A library with the old BRICK in it, and a drawing with these hatches.
    private static void With(Action<string, FakeDrawing> test, params (Behavior Behavior, double Scale, double Angle, (double, double) Origin)[] hatches)
    {
        var dir = Path.Combine(Path.GetTempPath(), "hm-tests-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(dir);
        try
        {
            File.WriteAllText(Path.Combine(dir, "BRICK.pat"), OldPat);
            var drawing = new FakeDrawing();
            foreach (var h in hatches)
                drawing.ById.Add(drawing.ById.Count + 1, new FakeHatch(dir, h.Behavior, h.Scale, h.Angle, h.Origin));
            test(dir, drawing);
        }
        finally
        {
            foreach (var file in Directory.GetFiles(dir)) File.SetAttributes(file, FileAttributes.Normal);
            Directory.Delete(dir, recursive: true);
        }
    }

    private static readonly (double, double) Still = (0, 0);

    private static (string Type, JsonElement Payload) Run(string dir, FakeDrawing drawing, string name = "BRICK",
        string pat = NewPat, string? expected = OldPat, double? mm = 25.4, RawSample? readFrom = null)
    {
        var reply = JsonDocument.Parse(ApplyJob.Run(drawing, dir, new ApplyRequest(name, pat, expected, mm, readFrom), Noon)).RootElement;
        return (reply.GetProperty("type").GetString()!, reply.GetProperty("payload"));
    }

    private static string LibraryText(string dir) => File.ReadAllText(Path.Combine(dir, "BRICK.pat"));
    private static int LineCount(FakeHatch hatch) => hatch.Lines().Count;

    [Fact]
    public void Every_hatch_gets_the_new_lines_at_its_own_scale_and_angle() =>
        With((dir, drawing) =>
        {
            var (type, payload) = Run(dir, drawing);
            Assert.Equal("Applied", type);
            Assert.Equal(2, payload.GetProperty("applied").GetInt32());
            Assert.All(drawing.ById.Values, h => Assert.Equal(3, LineCount(h)));
            Assert.Equal((2.5, 30.0), (drawing.ById[2].Scale, drawing.ById[2].AngleDeg));
        }, (Behavior.Normal, 1, 0, Still), (Behavior.Normal, 2.5, 30, Still));

    [Fact]
    public void An_apply_after_an_undo_brings_the_pattern_back() =>
        With((dir, drawing) =>
        {
            var before = drawing.ById[1].Moved(0, 0);
            // What the window read when it opened the pattern. It keeps sending this.
            var read = Sample(before);
            Assert.Equal("Applied", Run(dir, drawing, readFrom: read).Type);
            // AutoCAD's UNDO: the hatch is as it was, and the library file stays.
            drawing.ById[1] = before;
            Assert.Equal(2, LineCount(drawing.ById[1]));
            var (type, payload) = Run(dir, drawing, expected: null, readFrom: read);
            Assert.Equal("Applied", type);
            Assert.Equal(1, payload.GetProperty("applied").GetInt32());
            Assert.Equal(3, LineCount(drawing.ById[1]));
        }, (Behavior.Normal, 1, 0, Still));

    // The window keeps what was drawn as comments after the pattern (tile_text.rs).
    [Fact]
    public void A_kept_tile_is_saved_whole_and_is_no_other_pattern()
    {
        const string tile = ";%TILE 1 101.6 101.6 0.05\n;%ARC 50 50 10 0 6.28318530718\n;%+ 1\n;%END 1 6\n";
        Assert.False(PatternLibrary.IsClash(OldPat, OldPat + tile, null));
        Assert.False(PatternLibrary.IsClash(OldPat + tile, OldPat, null));
        Assert.True(PatternLibrary.IsClash(OldPat, NewPat + tile, null));
        Assert.True(PatternLibrary.IsClash(OldPat, ";%UNITS=INCH\n" + OldPat, null), "a unit is no tile");
        With((dir, drawing) =>
        {
            Assert.Equal("Applied", Run(dir, drawing, pat: NewPat + tile).Type);
            Assert.Equal((NewPat + tile).Replace("\n", "\r\n") + "\r\n", LibraryText(dir));
            Assert.Equal(3, LineCount(drawing.ById[1]));
        }, (Behavior.Normal, 1, 0, Still));
    }

    // An edit that moves every line of the tile by the same distance. The new lines are then the
    // old ones, moved, so a changed hatch looks like an old one that somebody moved.
    private const string MovedPat = "*BRICK\n0, 0.5,1, 0,2\n90, 0.5,1, 2,4, 2,-2\n";

    [Fact]
    public void Applying_a_moved_pattern_again_does_not_slide_the_hatches() =>
        With((dir, drawing) =>
        {
            drawing.ById[3] = drawing.ById[1].Moved(7, 3);
            var read = Sample(drawing.ById[1]);
            Assert.Equal("Applied", Run(dir, drawing, pat: MovedPat, readFrom: read).Type);
            var once = drawing.ById.ToDictionary(h => h.Key, h => h.Value.Lines());
            Assert.Equal(1, once[1][0].BaseY, 6);
            for (int again = 0; again < 3; again++)
            {
                Assert.Equal("Applied", Run(dir, drawing, pat: MovedPat, expected: null, readFrom: read).Type);
                Assert.All(drawing.ById, h => Assert.True(PatternCheck.Matches(once[h.Key], h.Value.Lines()), $"hatch {h.Key} slid"));
            }
        }, (Behavior.Normal, 1, 0, Still), (Behavior.Normal, 2.5, 30, Still));

    [Fact]
    public void A_moved_pattern_comes_back_after_an_undo() =>
        With((dir, drawing) =>
        {
            var before = drawing.ById[1].Moved(0, 0);
            var read = Sample(before);
            Run(dir, drawing, pat: MovedPat, readFrom: read);
            var after = drawing.ById[1].Lines();
            drawing.ById[1] = before;
            Assert.Equal("Applied", Run(dir, drawing, pat: MovedPat, expected: null, readFrom: read).Type);
            Assert.True(PatternCheck.Matches(after, drawing.ById[1].Lines()));
        }, (Behavior.Normal, 1, 0, Still));

    // The window was opened again after the Apply, so it read the new lines, and then came UNDO.
    // Where the old version starts is then not known. Refusing is safe: guessing could slide it.
    [Fact]
    public void An_undo_after_the_window_was_opened_again_is_refused_and_not_guessed() =>
        With((dir, drawing) =>
        {
            var before = drawing.ById[1].Moved(0, 0);
            Run(dir, drawing, readFrom: Sample(before));
            var read = Sample(drawing.ById[1]);
            drawing.ById[1] = before;
            var error = Assert.ThrowsAny<Exception>(() => Run(dir, drawing, expected: null, readFrom: read));
            Assert.Contains(PatternStart.UnknownMessage, error.Message);
            Assert.Equal(2, LineCount(drawing.ById[1]));
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void The_order_Autodesk_documents_works_too() =>
        With((dir, drawing) =>
        {
            drawing.ById[2] = drawing.ById[2].Moved(3, 1);
            Assert.Equal(2, Run(dir, drawing).Payload.GetProperty("applied").GetInt32());
            StartsAt(0, 0, drawing.ById[1]);
            StartsAt(3, 1, drawing.ById[2]);
        }, (Behavior.NeedsSecondSet, 2.5, 30, Still), (Behavior.NeedsSecondSet, 2.5, 30, Still));

    [Fact]
    public void A_hatch_that_keeps_its_old_pattern_is_undone_and_reported() =>
        With((dir, drawing) =>
        {
            var payload = Run(dir, drawing).Payload;
            Assert.Equal(1, payload.GetProperty("applied").GetInt32());
            Assert.Equal(1, payload.GetProperty("failed").GetInt32());
            Assert.Equal(PatternSwap.KeptOldMessage, payload.GetProperty("failure_reasons").GetString());
        }, (Behavior.Normal, 1, 0, Still), (Behavior.KeepsOldPattern, 1, 0, Still));

    [Theory]
    [InlineData((int)Behavior.KeepsOldPattern)]
    [InlineData((int)Behavior.LosesScale)]
    [InlineData((int)Behavior.Refuses)]
    public void When_no_hatch_takes_the_pattern_the_library_goes_back(int behavior) =>
        With((dir, drawing) =>
        {
            var before = drawing.ById[1];
            var error = Assert.Throws<InvalidOperationException>(() => Run(dir, drawing));
            Assert.Contains("nothing was changed", error.Message);
            Assert.Equal(OldPat, LibraryText(dir));
            Assert.Same(before, drawing.ById[1]);
            Assert.Equal(OldPat, File.ReadAllText(Path.Combine(dir, "backups", "BRICK_2026-12-22_120000.pat")));
        }, ((Behavior)behavior, 2, 30, Still));

    // What the window reads from a hatch, and sends back with an Apply.
    private static RawSample Sample(FakeHatch hatch) => new(hatch.Scale, hatch.AngleDeg, hatch.Lines());

    // Where a hatch with the new pattern starts, measured from where the edit was drawn.
    private static void StartsAt(double x, double y, FakeHatch hatch)
    {
        var shift = PatternCheck.ShiftBetween(
            PatternCheck.Expected(PatternCheck.Parse(NewPat), hatch.Scale, hatch.AngleDeg), hatch.Lines());
        Assert.NotNull(shift);
        Assert.Equal(x, shift.Value.X, 6);
        Assert.Equal(y, shift.Value.Y, 6);
    }

    // In AutoCAD, on December 23, 2026, hatches copied by 163, -119 and moved by 3, 101 both
    // started at 0, 0 after an Apply.
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public void A_copied_or_moved_hatch_keeps_its_pattern_in_place(bool windowSaysWhatItRead) =>
        With((dir, drawing) =>
        {
            drawing.ById[2] = drawing.ById[1].Moved(163, -119);
            drawing.ById[3] = drawing.ById[3].Moved(3, 101);
            var readFrom = windowSaysWhatItRead ? Sample(drawing.ById[1]) : null;
            Assert.Equal(4, Run(dir, drawing, readFrom: readFrom).Payload.GetProperty("applied").GetInt32());
            StartsAt(0, 0, drawing.ById[1]);
            StartsAt(163, -119, drawing.ById[2]);
            StartsAt(3, 101, drawing.ById[3]);
            StartsAt(323, 121, drawing.ById[4]);
        }, (Behavior.Normal, 1, 0, Still), (Behavior.Normal, 1, 0, Still),
           (Behavior.Normal, 2.5, 30, Still), (Behavior.Normal, 1, 0, (323, 121)));

    // The library file is newer than this drawing's hatches, so only the sample can tell.
    [Fact]
    public void The_hatch_the_window_read_is_enough_without_the_old_file() =>
        With((dir, drawing) =>
        {
            const string other = "*BRICK\n30, 0,0, 0,7\n";
            File.WriteAllText(Path.Combine(dir, "BRICK.pat"), other);
            drawing.ById[2] = drawing.ById[2].Moved(5, 6);
            var readFrom = Sample(drawing.ById[1]);
            Assert.Equal(2, Run(dir, drawing, expected: other, readFrom: readFrom).Payload.GetProperty("applied").GetInt32());
            StartsAt(5, 6, drawing.ById[2]);
        }, (Behavior.Normal, 1, 0, Still), (Behavior.Normal, 2, 90, Still));

    // The library measures the same distances, when the window's own sample does not fit a hatch.
    [Fact]
    public void The_library_file_measures_a_moved_hatch_that_the_sample_does_not_fit() =>
        With((dir, drawing) =>
        {
            var moved = drawing.ById[1].Moved(3, 1);
            var library = PatternCheck.Parse(OldPat);
            // A hatch with a version the window did not read: here, the one in the library.
            var older = new RawSample(1, 0, new[] { new RawLine(30, 3, 1, 0, 7, Array.Empty<double>()) });
            var (x, y) = new PatternStart(older, library).Of(moved);
            Assert.Equal((3.0, 1.0), (Math.Round(x, 9), Math.Round(y, 9)));
        }, (Behavior.Normal, 1, 0, Still));

    // Apply, edit again in the same window, and apply once more. The window still sends what it
    // read first, and the hatches now have the pattern in the library.
    [Fact]
    public void A_second_edit_in_the_same_window_keeps_every_hatch_in_place() =>
        With((dir, drawing) =>
        {
            drawing.ById[2] = drawing.ById[2].Moved(163, -119);
            var readFrom = Sample(drawing.ById[1]);
            const string first = "*BRICK\n0, 1,1, 0,5\n";
            Assert.Equal(2, Run(dir, drawing, pat: first, readFrom: readFrom).Payload.GetProperty("applied").GetInt32());
            Assert.Equal(2, Run(dir, drawing, expected: LibraryText(dir), readFrom: readFrom).Payload.GetProperty("applied").GetInt32());
            StartsAt(0, 0, drawing.ById[1]);
            StartsAt(163, -119, drawing.ById[2]);
        }, (Behavior.Normal, 1, 0, Still), (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_hatch_with_another_version_of_the_pattern_is_left_alone_and_reported() =>
        With((dir, drawing) =>
        {
            var readFrom = new RawSample(1, 0, new[] { new RawLine(30, 0, 0, 0, 7, Array.Empty<double>()) });
            const string other = "*BRICK\n30, 0,0, 0,9\n";
            File.WriteAllText(Path.Combine(dir, "BRICK.pat"), other);
            Assert.Contains(PatternStart.UnknownMessage, Assert.Throws<InvalidOperationException>(
                () => Run(dir, drawing, expected: other, readFrom: readFrom)).Message);
            Assert.Equal(other, LibraryText(dir));
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_hatch_whose_lines_do_not_follow_the_origin_is_undone_and_reported() =>
        With((dir, drawing) =>
        {
            drawing.ById[2] = drawing.ById[2].Moved(3, 1);
            var payload = Run(dir, drawing).Payload;
            Assert.Equal((1, 1), (payload.GetProperty("applied").GetInt32(), payload.GetProperty("failed").GetInt32()));
            Assert.Equal(PatternSwap.KeptOldMessage, payload.GetProperty("failure_reasons").GetString());
        }, (Behavior.Normal, 1, 0, Still), (Behavior.IgnoresOrigin, 1, 0, Still));

    // Far from zero, as in a site plan. A slide of a hundredth must still be seen.
    [Fact]
    public void A_far_away_hatch_is_checked_as_closely()
    {
        var lines = PatternCheck.Expected(PatternCheck.Parse(NewPat), 1, 0);
        RawLine[] MovedBy(double x, double secondLineSlips) => lines
            .Select((l, i) => l with { BaseX = l.BaseX + x + (i == 1 ? secondLineSlips : 0) }).ToArray();
        Assert.Equal((1000000.0, 0.0), PatternCheck.ShiftBetween(lines, MovedBy(1000000, 0)));
        Assert.Null(PatternCheck.ShiftBetween(lines, MovedBy(1000000, 0.01)));
        Assert.False(PatternCheck.Matches(lines, MovedBy(1000000.01, 0), (1000000, 0)));
    }

    [Fact]
    public void An_annotative_hatch_stored_at_its_real_size_changes() =>
        With((dir, drawing) =>
        {
            drawing.ById[1] = new FakeHatch(dir, Behavior.Normal, 2, 30, (0, 0)) { Annotative = true };
            Assert.Equal(1, Run(dir, drawing).Payload.GetProperty("applied").GetInt32());
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void An_annotative_hatch_stored_at_another_scale_is_left_alone() =>
        With((dir, drawing) =>
        {
            drawing.ById[2] = new FakeHatch(dir, Behavior.Normal, 1, 0, (0, 0)) { Annotative = true, AnnotationFactor = 48 };
            var payload = Run(dir, drawing).Payload;
            Assert.Equal((1, 1), (payload.GetProperty("applied").GetInt32(), payload.GetProperty("failed").GetInt32()));
            Assert.Equal(PatternStart.AnnotativeMessage, payload.GetProperty("failure_reasons").GetString());
            Assert.Equal(2, LineCount(drawing.ById[2]));
        }, (Behavior.Normal, 1, 0, Still), (Behavior.Normal, 1, 0, Still));

    // The same lines, twice as large. A hatch that kept the old ones must not pass.
    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public void An_edit_that_only_resizes_the_pattern_is_still_checked(bool annotative) =>
        With((dir, drawing) =>
        {
            const string twice = "*BRICK\n0, 0,0, 0,4\n90, 0,0, 4,8, 4,-4\n";
            drawing.ById[1] = new FakeHatch(dir, Behavior.KeepsOldPattern, 1, 0, (0, 0)) { Annotative = annotative };
            Assert.Contains(PatternSwap.KeptOldMessage,
                Assert.Throws<InvalidOperationException>(() => Run(dir, drawing, pat: twice)).Message);
            Assert.Equal(OldPat, LibraryText(dir));

            drawing.ById[1] = new FakeHatch(dir, Behavior.Normal, 1, 0, (0, 0)) { Annotative = annotative };
            Assert.Equal(1, Run(dir, drawing, pat: twice).Payload.GetProperty("applied").GetInt32());
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void Float_noise_in_the_origin_is_not_a_failure() =>
        With((dir, drawing) =>
        {
            drawing.ById[1] = new FakeHatch(dir, Behavior.Normal, 1, 0, (0, 0)) { OriginNoise = 1e-12 };
            Assert.Equal(1, Run(dir, drawing).Payload.GetProperty("applied").GetInt32());
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void Every_different_reason_is_reported() =>
        With((dir, drawing) =>
        {
            foreach (var id in new long[] { 2, 4 })
                drawing.ById[id] = new FakeHatch(dir, Behavior.Normal, 1, 0, (0, 0)) { Annotative = true, AnnotationFactor = 48 };
            var reasons = Run(dir, drawing).Payload.GetProperty("failure_reasons").GetString();
            Assert.Equal($"{PatternStart.AnnotativeMessage} (2); {PatternSwap.KeptOldMessage} (1)", reasons);
        }, (Behavior.Normal, 1, 0, Still), (Behavior.Normal, 1, 0, Still),
           (Behavior.KeepsOldPattern, 1, 0, Still), (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void Locked_layers_are_left_alone_and_counted() =>
        With((dir, drawing) =>
        {
            drawing.Locked.Add(2);
            var payload = Run(dir, drawing).Payload;
            Assert.Equal((1, 1), (payload.GetProperty("applied").GetInt32(), payload.GetProperty("skipped_locked").GetInt32()));
            Assert.Equal(2, LineCount(drawing.ById[2]));
        }, (Behavior.Normal, 1, 0, Still), (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_name_no_hatch_uses_is_saved_and_reported_as_zero() =>
        With((dir, drawing) =>
        {
            var (type, payload) = Run(dir, drawing, name: "BRICK2", expected: null);
            Assert.Equal(("Applied", 0), (type, payload.GetProperty("applied").GetInt32()));
            Assert.True(File.Exists(Path.Combine(dir, "BRICK2.pat")));
            Assert.Equal(2, LineCount(drawing.ById[1]));
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void Another_pattern_in_the_library_is_not_replaced_without_leave() =>
        With((dir, drawing) =>
        {
            var (type, payload) = Run(dir, drawing, expected: null);
            Assert.Equal("NameTaken", type);
            Assert.Equal(OldPat, payload.GetProperty("library_text").GetString());
            Untouched(dir, drawing);
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_built_in_name_is_refused_even_when_no_hatch_uses_it() =>
        With((dir, drawing) =>
        {
            RefusedWith(Run(dir, drawing, name: "ansi31"), "built-in");
            Untouched(dir, drawing);
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void Without_AutoCADs_own_list_of_names_nothing_is_changed() =>
        With((dir, drawing) =>
        {
            drawing.AcadPat = null;
            RefusedWith(Run(dir, drawing), "could not be read");
            Untouched(dir, drawing);
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_pattern_from_another_folder_is_refused_and_says_what_a_new_name_does() =>
        With((dir, drawing) =>
        {
            drawing.FoundElsewhere = @"D:\Office\BRICK.pat";
            var reply = Run(dir, drawing);
            RefusedWith(reply, @"D:\Office");
            RefusedWith(reply, "Hatches that use BRICK now will not change");
            Untouched(dir, drawing);
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_pattern_written_for_other_units_is_refused() =>
        With((dir, drawing) =>
        {
            drawing.MmPerUnit = 304.8;
            RefusedWith(Run(dir, drawing), "units changed");
            Untouched(dir, drawing);
            // .NET Framework's 25.4 is still 25.4.
            drawing.MmPerUnit = 25.4;
            Assert.Equal("Applied", Run(dir, drawing, mm: 25.399999999999995).Type);
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void Text_that_is_not_a_pattern_is_refused_before_anything_is_written() =>
        With((dir, drawing) =>
        {
            foreach (var bad in new[] { "", "*BRICK\n", "*BRICK\n0,0,0,0", "*BRICK\n0,0,x,0,1" })
                Assert.Throws<ArgumentException>(() => Run(dir, drawing, pat: bad));
            Untouched(dir, drawing);
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_restore_that_fails_is_shown_with_where_the_old_version_is() =>
        With((dir, drawing) =>
        {
            // Something makes the new file read-only while the hatches change.
            drawing.DuringChange = () => File.SetAttributes(Path.Combine(dir, "BRICK.pat"), FileAttributes.ReadOnly);
            var error = Assert.Throws<InvalidOperationException>(() => Run(dir, drawing));
            Assert.Contains("could not be put back", error.Message);
            Assert.Contains(Path.Combine(dir, "backups", "BRICK_2026-12-22_120000.pat"), error.Message);
        }, (Behavior.Refuses, 1, 0, Still));

    // The two hatches measured in AutoCAD: ANSI31 at scale 1, and at scale 2.5 and 30 degrees.
    [Fact]
    public void Expected_lines_match_what_AutoCAD_stored()
    {
        var ansi31 = PatternCheck.Parse(";%UNITS=INCH\n*X, y\n45, 0,0, 0,.125 ; comment\n");
        double degrees = 180 / Math.PI;
        var plain = new RawLine(0.7853981633974483 * degrees, 0, 0, -0.08838834764831845, 0.08838834764831845, Array.Empty<double>());
        var tilted = new RawLine(1.308996938995747 * degrees, 0, 0, -0.30185182071533384, 0.08088095159453777, Array.Empty<double>());

        Assert.True(PatternCheck.Matches(PatternCheck.Expected(ansi31, 1, 0), new[] { plain }));
        Assert.True(PatternCheck.Matches(PatternCheck.Expected(ansi31, 2.5, 30), new[] { tilted }));
        Assert.False(PatternCheck.Matches(PatternCheck.Expected(ansi31, 2.5, 30), new[] { plain }));
    }

    [Fact]
    public void An_import_saves_what_it_can_and_changes_no_hatch() =>
        With((dir, drawing) =>
        {
            const string plank = "*PLANK\n0, 0,0, 0,6\n";
            var result = ImportJob.Run(drawing, dir, new[]
            {
                new ImportItem("PLANK", plank, null),
                new ImportItem("ANSI31", "*ANSI31\n45, 0,0, 0,1\n", null),
                new ImportItem("BRICK", NewPat, null),
                new ImportItem("two words", plank, null),
                new ImportItem("EMPTY", "*EMPTY\n", null),
                new ImportItem("LAST", "*LAST\n0, 0,0, 0,3\n", null),
            }, Noon);
            Assert.Equal(new[] { "PLANK", "LAST" }, result.Saved);
            Assert.Equal(new[] { "ANSI31", "BRICK", "two words", "EMPTY" }, result.Refused.Select(r => r.Name));
            Assert.Contains("built-in", result.Refused[0].Reason);
            Assert.Contains("already has", result.Refused[1].Reason);
            Assert.Equal(OldPat, LibraryText(dir));
            Assert.Equal("*PLANK\r\n0, 0,0, 0,6\r\n\r\n", File.ReadAllText(Path.Combine(dir, "PLANK.pat")));
            Assert.Equal(0, drawing.Changes);
            Assert.Equal(new[] { "BRICK", "LAST", "PLANK" }, PatternLibrary.ReadAll(dir).Select(p => p.Name));
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void An_import_may_replace_the_file_it_was_told_about_and_keeps_the_old_one() =>
        With((dir, drawing) =>
        {
            Assert.Equal(new[] { "BRICK" }, ImportJob.Run(drawing, dir, new[] { new ImportItem("BRICK", NewPat, OldPat) }, Noon).Saved);
            Assert.NotEqual(OldPat, LibraryText(dir));
            Assert.Equal(OldPat, File.ReadAllText(Path.Combine(dir, "backups", "BRICK_2026-12-22_120000.pat")));
            Assert.Equal(2, LineCount(drawing.ById[1]));
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void An_import_is_refused_when_AutoCAD_reads_that_name_elsewhere_or_has_no_list() =>
        With((dir, drawing) =>
        {
            var item = new[] { new ImportItem("PLANK", "*PLANK\n0, 0,0, 0,6\n", null) };
            drawing.FoundElsewhere = @"D:\Office\PLANK.pat";
            Assert.Contains(@"D:\Office", ImportJob.Run(drawing, dir, item, Noon).Refused.Single().Reason);
            drawing.FoundElsewhere = null;
            drawing.AcadPat = null;
            Assert.Contains("could not be read", ImportJob.Run(drawing, dir, item, Noon).Refused.Single().Reason);
            Assert.False(File.Exists(Path.Combine(dir, "PLANK.pat")));
        }, (Behavior.Normal, 1, 0, Still));

    // DeleteJob's answer, as RefusedWith reads it.
    private static (string Type, JsonElement Payload) DeleteAs(FakeDrawing drawing, string dir, string name, string expected)
    {
        using var reply = JsonDocument.Parse(DeleteJob.Run(drawing, dir, name, expected, Noon));
        return (reply.RootElement.GetProperty("type").GetString()!, reply.RootElement.GetProperty("payload").Clone());
    }

    [Fact]
    public void A_deleted_pattern_is_gone_and_its_exact_file_is_kept_as_a_backup() =>
        With((dir, drawing) =>
        {
            var (type, payload) = DeleteAs(drawing, dir, "BRICK", OldPat);
            var backup = Path.Combine(dir, "backups", "BRICK_2026-12-22_120000.pat");
            Assert.Equal("Deleted", type);
            Assert.Equal("BRICK", payload.GetProperty("name").GetString());
            Assert.Equal(backup, payload.GetProperty("backup").GetString());
            Assert.Equal(OldPat, File.ReadAllText(backup));
            Assert.Empty(Directory.GetFiles(dir));
            Assert.Empty(PatternLibrary.ReadAll(dir));
            Assert.Equal(0, drawing.Changes);
        });

    [Fact]
    public void A_pattern_the_drawing_uses_is_not_deleted_whatever_the_case_of_its_name() =>
        With((dir, drawing) =>
        {
            RefusedWith(DeleteAs(drawing, dir, "brick", OldPat), "1 hatch in this drawing");
            Untouched(dir, drawing);
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_pattern_that_changed_since_it_was_listed_is_not_deleted() =>
        With((dir, drawing) =>
        {
            RefusedWith(DeleteAs(drawing, dir, "BRICK", OldPat + " "), "was changed");
            RefusedWith(DeleteAs(drawing, dir, "BRICK", ""), "was changed");
            Untouched(dir, drawing);
        });

    [Fact]
    public void Only_a_saved_pattern_with_a_proper_name_can_be_deleted() =>
        With((dir, drawing) =>
        {
            RefusedWith(DeleteAs(drawing, dir, "PLANK", OldPat), "no longer");
            Assert.Throws<ArgumentException>(() => DeleteJob.Run(drawing, dir, @"backups\BRICK", OldPat, Noon));
            Assert.Throws<ArgumentException>(() => DeleteJob.Run(drawing, dir, @"..\BRICK", OldPat, Noon));
            Untouched(dir, drawing);
        });

    [Fact]
    public void Without_a_backup_nothing_is_deleted() =>
        With((dir, drawing) =>
        {
            // A file where the backup folder belongs, so no backup can be written.
            File.WriteAllText(Path.Combine(dir, "backups"), "in the way");
            Assert.ThrowsAny<Exception>(() => DeleteJob.Run(drawing, dir, "BRICK", OldPat, Noon));
            Assert.Equal(OldPat, LibraryText(dir));
        });

    // RenameJob's answer, as RefusedWith reads it.
    private static (string Type, JsonElement Payload) RenameAs(FakeDrawing drawing, string dir, string name, string newName, string expected)
    {
        using var reply = JsonDocument.Parse(RenameJob.Run(drawing, dir, name, newName, expected, Noon, () => true));
        return (reply.RootElement.GetProperty("type").GetString()!, reply.RootElement.GetProperty("payload").Clone());
    }

    private static string[] Files(string dir) => Directory.GetFiles(dir).Select(f => Path.GetFileName(f)!).ToArray();

    [Fact]
    public void A_renamed_pattern_has_its_new_name_in_the_file_too_and_the_old_file_is_kept() =>
        With((dir, drawing) =>
        {
            var before = drawing.ById[1];
            var (type, payload) = RenameAs(drawing, dir, "BRICK", "My-Brick", OldPat);
            Assert.Equal("Renamed", type);
            Assert.Equal("My-Brick", payload.GetProperty("name").GetString());
            var text = File.ReadAllText(Path.Combine(dir, "My-Brick.pat"));
            Assert.Equal(text, payload.GetProperty("library_text").GetString());
            Assert.StartsWith("*My-Brick", text);
            Assert.Equal(OldPat.Substring(OldPat.IndexOf('\n')), text.Substring(text.IndexOf('\n')));
            Assert.Equal(new[] { "My-Brick.pat" }, Files(dir));
            Assert.Equal(OldPat, File.ReadAllText(Path.Combine(dir, "backups", "BRICK_2026-12-22_120000.pat")));
            // A hatch that is already drawn keeps its name and its lines.
            Assert.Equal(0, drawing.Changes);
            Assert.Same(before, drawing.ById[1]);
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_rename_can_change_the_capitals_alone() =>
        With((dir, drawing) =>
        {
            Assert.Equal("Renamed", RenameAs(drawing, dir, "BRICK", "Brick", OldPat).Type);
            Assert.Equal(new[] { "Brick.pat" }, Files(dir));
            Assert.StartsWith("*Brick", File.ReadAllText(Path.Combine(dir, "Brick.pat")));
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void A_name_that_is_taken_is_refused() =>
        With((dir, drawing) =>
        {
            RefusedWith(RenameAs(drawing, dir, "BRICK", "ansi31", OldPat), "built-in");
            drawing.ById.Add(1, new FakeHatch(dir, Behavior.Normal, 1, 0, Still) { PatternName = "PLANK" });
            RefusedWith(RenameAs(drawing, dir, "BRICK", "plank", OldPat), "This drawing already has");
            drawing.FoundElsewhere = @"D:\Office\TILE.pat";
            RefusedWith(RenameAs(drawing, dir, "BRICK", "TILE", OldPat), @"D:\Office");
            drawing.FoundElsewhere = null;
            drawing.AcadPat = null;
            RefusedWith(RenameAs(drawing, dir, "BRICK", "TILE", OldPat), "could not be read");
            Untouched(dir, drawing);
            File.WriteAllText(Path.Combine(dir, "WOOD.pat"), "*WOOD\n0, 0,0, 0,6\n");
            RefusedWith(RenameAs(drawing, dir, "BRICK", "wood", OldPat), "already have");
            Assert.Equal(OldPat, LibraryText(dir));
            Assert.StartsWith("*WOOD", File.ReadAllText(Path.Combine(dir, "WOOD.pat")));
        });

    [Fact]
    public void Only_the_listed_pattern_is_renamed_and_only_to_a_proper_name() =>
        With((dir, drawing) =>
        {
            RefusedWith(RenameAs(drawing, dir, "BRICK", "TILE", OldPat + " "), "was changed");
            RefusedWith(RenameAs(drawing, dir, "PLANK", "TILE", OldPat), "no longer");
            foreach (var bad in new[] { "", "two words", @"..\TILE", @"backups\TILE", new string('A', 32) })
                Assert.Throws<ArgumentException>(() => RenameJob.Run(drawing, dir, "BRICK", bad, OldPat, Noon, () => true));
            Assert.Throws<ArgumentException>(() => RenameJob.Run(drawing, dir, @"..\BRICK", "TILE", OldPat, Noon, () => true));
            Untouched(dir, drawing);
        });

    [Fact]
    public void After_the_time_is_up_nothing_is_renamed() =>
        With((dir, drawing) =>
        {
            // The time is asked for last, after all that reads the drawing.
            string Late(string newName) => RenameJob.Run(drawing, dir, "BRICK", newName, OldPat, Noon, () => false);
            Assert.Contains("built-in", Late("ANSI31"));
            foreach (var free in new[] { "TILE", "Brick" })
                Assert.Contains("was not renamed", Late(free));
            Untouched(dir, drawing);
            Assert.Equal(new[] { "BRICK.pat" }, Files(dir));
        });

    [Fact]
    public void A_pattern_the_drawing_uses_can_have_its_old_name_back() =>
        With((dir, drawing) =>
        {
            Assert.Equal("Renamed", RenameAs(drawing, dir, "BRICK", "BRIKC", OldPat).Type);
            var text = File.ReadAllText(Path.Combine(dir, "BRIKC.pat"));
            // Another pattern may not have it.
            const string other = "*WOOD\n0, 0,0, 0,6\n";
            File.WriteAllText(Path.Combine(dir, "WOOD.pat"), other);
            RefusedWith(RenameAs(drawing, dir, "WOOD", "BRICK", other), "This drawing already has");
            Assert.Equal("Renamed", RenameAs(drawing, dir, "BRIKC", "BRICK", text).Type);
            Assert.Equal(OldPat, LibraryText(dir));
        }, (Behavior.Normal, 1, 0, Still));

    [Fact]
    public void Letters_that_are_not_ASCII_keep_their_bytes() =>
        With((dir, drawing) =>
        {
            var bytes = System.Text.Encoding.UTF8.GetBytes("; Caf\u00e9\n*BRICK, caf\u00e9\n0, 0,0, 0,6\n");
            File.WriteAllBytes(Path.Combine(dir, "BRICK.pat"), bytes);
            Assert.Equal("Renamed", RenameAs(drawing, dir, "BRICK", "TILE", PatternLibrary.ReadExisting(dir, "BRICK")!).Type);
            Assert.Equal("; Caf\u00e9\n*TILE, caf\u00e9\n0, 0,0, 0,6\n",
                System.Text.Encoding.UTF8.GetString(File.ReadAllBytes(Path.Combine(dir, "TILE.pat"))));
        });

    [Theory]
    [InlineData("utf-8")]
    [InlineData("utf-16")]
    public void A_file_with_a_mark_before_its_first_line_can_be_renamed(string kind) =>
        With((dir, drawing) =>
        {
            const string rest = "\n0, 0,0, 0,6\n";
            File.WriteAllText(Path.Combine(dir, "BRICK.pat"), "*BRICK" + rest + "*SECOND" + rest, System.Text.Encoding.GetEncoding(kind));
            Assert.Equal("Renamed", RenameAs(drawing, dir, "BRICK", "TILE", PatternLibrary.ReadExisting(dir, "BRICK")!).Type);
            Assert.Equal("*TILE" + rest + "*SECOND" + rest, File.ReadAllText(Path.Combine(dir, "TILE.pat")));
        });

    [Fact]
    public void A_name_inside_the_same_file_is_refused() =>
        Assert.Throws<ArgumentException>(() => PatternLibrary.WithName("*OLD\n0, 0,0, 0,6\n*Other, b\n0, 0,0, 0,6\n", "OLD", "OTHER"));

    [Fact]
    public void Without_a_backup_nothing_is_renamed() =>
        With((dir, drawing) =>
        {
            File.WriteAllText(Path.Combine(dir, "backups"), "in the way");
            Assert.ThrowsAny<Exception>(() => RenameJob.Run(drawing, dir, "BRICK", "TILE", OldPat, Noon, () => true));
            Assert.Equal(OldPat, LibraryText(dir));
            Assert.False(File.Exists(Path.Combine(dir, "TILE.pat")));
        });

    [Fact]
    public void A_file_that_cannot_be_removed_keeps_its_old_name_alone() =>
        With((dir, drawing) =>
        {
            using (new FileStream(Path.Combine(dir, "BRICK.pat"), FileMode.Open, FileAccess.Read, FileShare.Read))
                Assert.ThrowsAny<Exception>(() => RenameJob.Run(drawing, dir, "BRICK", "TILE", OldPat, Noon, () => true));
            Assert.Equal(OldPat, LibraryText(dir));
            Assert.Equal(new[] { "BRICK.pat" }, Files(dir));
        });

    [Theory]
    [InlineData(";%UNITS=INCH\r\n*OLD, words\r\n0, 0,0, 0,6\r\n", ";%UNITS=INCH\r\n*NEW, words\r\n0, 0,0, 0,6\r\n")]
    [InlineData("*old\n0, 0,0, 0,6\n", "*NEW\n0, 0,0, 0,6\n")]
    [InlineData("*FIRST\n0, 0,0, 0,6\n*OLD, b\n0, 0,0, 0,6\n", "*FIRST\n0, 0,0, 0,6\n*NEW, b\n0, 0,0, 0,6\n")]
    public void Only_the_name_in_a_file_changes(string text, string renamed) =>
        Assert.Equal(renamed, PatternLibrary.WithName(text, "OLD", "NEW"));

    [Fact]
    public void A_description_that_no_longer_fits_is_cut_to_AutoCADs_line_length()
    {
        var text = PatternLibrary.WithName("*A, " + new string('d', 76) + "\r\n0, 0,0, 0,6\r\n", "A", new string('N', 31));
        var header = text.Split('\r')[0];
        Assert.Equal(80, header.Length);
        Assert.StartsWith("*" + new string('N', 31) + ", dd", header);
        Assert.EndsWith("\r\n0, 0,0, 0,6\r\n", text);
    }

    private static void RefusedWith((string Type, JsonElement Payload) reply, string text)
    {
        Assert.Equal("Error", reply.Type);
        Assert.Contains(text, reply.Payload.GetString());
    }

    private static void Untouched(string dir, FakeDrawing drawing)
    {
        Assert.Equal(0, drawing.Changes);
        Assert.Equal(OldPat, LibraryText(dir));
        Assert.Equal(new[] { Path.Combine(dir, "BRICK.pat") }, Directory.GetFiles(dir));
        Assert.False(Directory.Exists(Path.Combine(dir, "backups")));
    }
}
