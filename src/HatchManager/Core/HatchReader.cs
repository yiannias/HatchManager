using Autodesk.AutoCAD.ApplicationServices;
using Autodesk.AutoCAD.DatabaseServices;
using Autodesk.AutoCAD.Runtime;

namespace HatchManager.Core;

// Reads hatches out of a drawing. AutoCAD objects stay in this file: everything it
// returns is a plain record from PatternGrouping.cs. Must run
// on AutoCAD's thread (see HatchManagerHost).
internal static class HatchReader
{
    // Names and counts first (ADR 0015): one pass over every hatch.
    public static IReadOnlyList<HatchRecord> List(Document document)
    {
        var db = document.Database;
        using var tr = db.TransactionManager.StartTransaction();
        var hatches = CollectHatches(tr, db);
        tr.Commit();
        return hatches;
    }

    // Definitions for the requested names only. For each distinct (scale, angle) of
    // each name, the first hatch with that key supplies the pattern lines.
    public static IReadOnlyList<PatternDefinitions> Definitions(Document document, IEnumerable<string> names)
    {
        var wanted = new HashSet<string>(names, StringComparer.OrdinalIgnoreCase);
        var db = document.Database;
        var result = new List<PatternDefinitions>();

        using var tr = db.TransactionManager.StartTransaction();
        var groups = PatternGrouping.Group(CollectHatches(tr, db));
        foreach (var use in groups.Patterns)
        {
            if (!wanted.Contains(use.Name)) continue;
            var samples = new List<RawSample>();
            foreach (var key in use.Samples)
            {
                // One bad hatch must not fail the whole request: its sample is left out and logged.
                try
                {
                    var hatch = (Hatch)tr.GetObject(ToObjectId(db, key.FirstHatchId), OpenMode.ForRead);
                    if (hatch.IsSolidFill) continue; // a solid fill has no pattern lines to show
                    samples.Add(ReadSample(hatch, key));
                }
                catch (System.Exception ex)
                {
                    BridgeServer.Log($"HatchReader: skipped a sample of '{use.Name}' (scale {key.Scale}, angle {key.AngleDeg}): {ex.Message}");
                }
            }
            result.Add(new PatternDefinitions(use.Name, samples));
        }
        tr.Commit();
        return result;
    }

    // Walks every BlockTableRecord (model space, paper-space layouts and block
    // definitions). Xref blocks and xref-dependent blocks are skipped, so every record
    // has InXref false.
    private static List<HatchRecord> CollectHatches(Transaction tr, Database db) =>
        CollectWithLayers(tr, db).Select(entry => entry.Record).ToList();

    // The same walk as CollectHatches, with each hatch's layer id for the apply path,
    // which must check whether the layer is locked.
    internal static List<(HatchRecord Record, ObjectId LayerId)> CollectWithLayers(Transaction tr, Database db)
    {
        var hatchClass = RXObject.GetClass(typeof(Hatch));
        var hatches = new List<(HatchRecord Record, ObjectId LayerId)>();
        var table = (BlockTable)tr.GetObject(db.BlockTableId, OpenMode.ForRead);
        foreach (ObjectId btrId in table)
        {
            var btr = (BlockTableRecord)tr.GetObject(btrId, OpenMode.ForRead);
            if (btr.IsFromExternalReference || btr.IsDependent || btr.IsFromOverlayReference) continue;

            foreach (ObjectId id in btr)
            {
                if (!id.ObjectClass.IsDerivedFrom(hatchClass)) continue;
                var hatch = (Hatch)tr.GetObject(id, OpenMode.ForRead);
                var record = new HatchRecord(
                    Name: hatch.PatternName,
                    Kind: KindOf(hatch.PatternType),
                    IsSolid: hatch.IsSolidFill,
                    IsGradient: hatch.IsGradient,
                    InXref: false,
                    Scale: hatch.PatternScale,
                    AngleDeg: RadiansToDegrees(hatch.PatternAngle),
                    Id: id.Handle.Value,
                    OriginMoved: PatternSwap.IsMoved((hatch.Origin.X, hatch.Origin.Y)),
                    Annotative: hatch.Annotative == AnnotativeStates.True);
                hatches.Add((record, hatch.LayerId));
            }
        }
        return hatches;
    }

    private static RawSample ReadSample(Hatch hatch, SampleKey key) =>
        new(key.Scale, key.AngleDeg, ReadLines(hatch));

    // The pattern lines a hatch stores, with its scale and angle applied.
    internal static IReadOnlyList<RawLine> ReadLines(Hatch hatch)
    {
        var lines = new List<RawLine>();
        int count = hatch.NumberOfPatternDefinitions;
        for (int i = 0; i < count; i++)
        {
            var d = hatch.GetPatternDefinitionAt(i);
            lines.Add(new RawLine(
                AngleDeg: RadiansToDegrees(d.Angle),
                BaseX: d.BaseX,
                BaseY: d.BaseY,
                OffsetX: d.OffsetX,
                OffsetY: d.OffsetY,
                Dashes: d.GetDashes().Cast<double>().ToList()));
        }
        return lines;
    }

    private static ObjectId ToObjectId(Database db, long handleValue) =>
        db.GetObjectId(false, new Handle(handleValue), 0);

    private static PatternKind KindOf(HatchPatternType type) => type switch
    {
        HatchPatternType.UserDefined => PatternKind.UserDefined,
        HatchPatternType.CustomDefined => PatternKind.CustomDefined,
        _ => PatternKind.Predefined,
    };

    private static double RadiansToDegrees(double radians) => radians * 180.0 / Math.PI;
}
