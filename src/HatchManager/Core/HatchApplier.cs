using System.IO;
using Autodesk.AutoCAD.ApplicationServices;
using Autodesk.AutoCAD.DatabaseServices;
using Autodesk.AutoCAD.Geometry;

namespace HatchManager.Core;

// AutoCAD's side of an Apply. The steps and checks are in ApplyJob and PatternSwap, which
// the tests run with stand-ins. Must run on AutoCAD's thread, with the drawing locked (see
// HatchManagerHost).
internal sealed class AcadHatchDrawing(Document document) : IHatchDrawing
{
    private readonly Database _db = document.Database;

    // True once an Apply has changed a hatch, so the screen needs a redraw. HatchManagerHost
    // does that after the drawing's lock is gone.
    public bool Changed { get; private set; }

    // The changed hatches that are inside blocks (see UndoRedraw).
    public List<ObjectId> ChangedInBlocks { get; } = new();

    public double MmPerUnit => DrawingUnits.From((int)_db.Insunits, (int)_db.Measurement).MmPerUnit;

    public IReadOnlyList<(HatchRecord Hatch, bool LayerLocked)> Hatches()
    {
        using var tr = _db.TransactionManager.StartTransaction();
        var layerLocked = new Dictionary<ObjectId, bool>();
        var hatches = new List<(HatchRecord Hatch, bool LayerLocked)>();
        foreach (var (record, layerId) in HatchReader.CollectWithLayers(tr, _db))
        {
            if (!layerLocked.TryGetValue(layerId, out bool locked))
            {
                locked = ((LayerTableRecord)tr.GetObject(layerId, OpenMode.ForRead)).IsLocked;
                layerLocked.Add(layerId, locked);
            }
            hatches.Add((record, locked));
        }
        tr.Commit();
        return hatches;
    }

    // The whole change is one transaction, so one UNDO reverses it. Each hatch has its own
    // transaction inside that one, so a hatch that fails goes back to what it was.
    public ApplyEachResult Change(IReadOnlyList<HatchRecord> hatches, Action<IHatch> change)
    {
        using var tr = _db.TransactionManager.StartTransaction();
        var changed = new List<(ObjectId Hatch, ObjectId Owner)>();
        var result = ApplyEach.Run(hatches, record =>
        {
            // Disposed without a Commit, this puts the hatch back.
            using var one = _db.TransactionManager.StartTransaction();
            // A locked layer's hatch never gets here (ApplyPlan filtered it out).
            var id = _db.GetObjectId(false, new Handle(record.Id), 0);
            var hatch = (Hatch)one.GetObject(id, OpenMode.ForWrite);
            change(new AcadHatch(hatch));
            var owner = hatch.BlockId;
            one.Commit();
            changed.Add((id, owner));
        });
        ChangedInBlocks.AddRange(changed
            .Where(c => !((BlockTableRecord)tr.GetObject(c.Owner, OpenMode.ForRead)).IsLayout)
            .Select(c => c.Hatch));
        tr.Commit();
        Changed = true;
        return result;
    }

    public string? FindPatternFile(string fileName)
    {
        try
        {
            var path = HostApplicationServices.Current.FindFile(fileName, _db, FindFileHint.PatternFile);
            return string.IsNullOrEmpty(path) ? null : path;
        }
        catch (System.Exception)
        {
            return null; // FindFile throws when there is no such file
        }
    }

    public string? ReadPatternFile(string fileName)
    {
        if (FindPatternFile(fileName) is not { } path) return null;
        try
        {
            return File.ReadAllText(path);
        }
        catch (System.Exception ex)
        {
            BridgeServer.Log($"Could not read {path}: {ex.Message}");
            return null;
        }
    }
}

// One AutoCAD hatch, open for write.
internal sealed class AcadHatch(Hatch hatch) : IHatch
{
    public string PatternName => hatch.PatternName;

    public double Scale
    {
        get => hatch.PatternScale;
        set => hatch.PatternScale = value;
    }

    public double AngleDeg
    {
        get => hatch.PatternAngle * 180.0 / Math.PI;
        set => hatch.PatternAngle = value * Math.PI / 180.0;
    }

    public (double X, double Y) Origin
    {
        get => (hatch.Origin.X, hatch.Origin.Y);
        set => hatch.Origin = new Point2d(value.X, value.Y);
    }

    public bool Doubled
    {
        get => hatch.PatternDouble;
        set => hatch.PatternDouble = value;
    }

    public bool Annotative => hatch.Annotative == AnnotativeStates.True;

    public void SetPattern(string name) => hatch.SetHatchPattern(HatchPatternType.CustomDefined, name);

    public void Evaluate() => hatch.EvaluateHatch(true);

    public IReadOnlyList<RawLine> Lines() => HatchReader.ReadLines(hatch);
}
