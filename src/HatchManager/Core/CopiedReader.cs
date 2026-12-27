using Autodesk.AutoCAD.DatabaseServices;
using Autodesk.AutoCAD.Geometry;

namespace HatchManager.Core;

// Reads the shapes out of a drawing that AutoCAD's Copy wrote. It opens the file on its own, and
// changes neither it nor the drawing on screen. Must run on AutoCAD's thread.
internal static class CopiedReader
{
    // How far a Bezier may stray from an AutoCAD curve, in millimetres.
    private const double Tolerance = 0.01;
    // A tile holds far fewer. Past this, reading only keeps AutoCAD waiting.
    public const int MostShapes = 5000;
    // Objects looked at, with the ones left out, and the time for all of it.
    private const int MostObjects = 20000;
    private static readonly TimeSpan MostTime = TimeSpan.FromSeconds(5);
    private const int MostNesting = 16;
    // Opening the file is one step that cannot be stopped, so a very large one is not opened.
    private const long MostBytes = 25_000_000;

    public static CopiedResult Read(CopiedFile copied)
    {
        if (new System.IO.FileInfo(copied.Path).Length > MostBytes) throw TooMuch();
        using var database = new Database(false, true);
        database.ReadDwgFile(copied.Path, FileOpenMode.OpenForReadAndAllShare, true, "");
        double mm = DrawingUnits.From((int)database.Insunits, (int)database.Measurement).MmPerUnit;
        return Shapes(database, mm).From(copied.PickedUpAt is { } point ? point * mm : null);
    }

    private static InvalidOperationException TooMuch() =>
        new($"That is too much for one tile (over {MostShapes:N0} shapes, or too detailed). Copy less and try again.");

    // Every shape in model space, in millimetres.
    public static CopiedResult Shapes(Database database, double mmPerUnit)
    {
        using var transaction = database.TransactionManager.StartTransaction();
        var found = new Found(mmPerUnit, transaction);
        var space = (BlockTableRecord)transaction.GetObject(
            SymbolUtilityServices.GetBlockModelSpaceId(database), OpenMode.ForRead);
        foreach (ObjectId id in space)
            if (transaction.GetObject(id, OpenMode.ForRead) is Entity entity)
                found.Add(entity, MostNesting);
        transaction.Commit();
        return new CopiedResult(found.Shapes, found.LeftOut);
    }

    private sealed class Found(double mm, Transaction transaction)
    {
        private readonly System.Diagnostics.Stopwatch _time = System.Diagnostics.Stopwatch.StartNew();
        private int _objects;

        public List<CopiedShape> Shapes { get; } = new();
        public Dictionary<string, int> LeftOut { get; } = new();

        public void Add(Entity entity, int nesting)
        {
            CountObjects(1);
            if (!entity.Visible || IsHidden(entity)) return;
            try
            {
                switch (entity)
                {
                    case Line line: Keep(new CopiedShape.Line(At(line.StartPoint), At(line.EndPoint))); break;
                    case DBPoint point: Keep(new CopiedShape.Point(At(point.Position))); break;
                    case Circle circle when IsFlat(circle.Normal):
                        Keep(new CopiedShape.Arc(At(circle.Center), circle.Radius * mm, 0, 2 * Math.PI)); break;
                    case Arc arc when IsFlat(arc.Normal): Keep(FlatArc(arc)); break;
                    case Polyline polyline when IsFlat(polyline.Normal): AddPolyline(polyline); break;
                    case Ray or Xline: Leave("endless lines"); break;
                    case Spline spline: AddCurve(spline, spline.NurbsData.GetKnots().Cast<double>()); break;
                    case Circle or Arc or Ellipse: AddCurve((Curve)entity, Array.Empty<double>()); break;
                    // Taken apart into the kinds above.
                    case BlockReference or Polyline or Polyline2d or Polyline3d or Mline when nesting > 0:
                        AddParts(entity, nesting - 1); break;
                    default: Leave(KindOf(entity)); break;
                }
            }
            catch (Autodesk.AutoCAD.Runtime.Exception)
            {
                // One bad object must not lose the others.
                Leave(KindOf(entity));
            }
        }

        private void AddParts(Entity entity, int nesting)
        {
            // AutoCAD takes a block apart in one go, so its size is checked before.
            if (entity is BlockReference block) CountObjects(SizeOf(block));
            using var parts = new DBObjectCollection();
            try
            {
                entity.Explode(parts);
                // AutoCAD does not take a MINSERT apart.
                if (parts.Count == 0) Leave(KindOf(entity));
                foreach (DBObject part in parts)
                    if (part is Entity shape) Add(shape, nesting);
            }
            finally
            {
                foreach (DBObject part in parts) part.Dispose();
            }
        }

        private void AddPolyline(Polyline polyline)
        {
            int stretches = polyline.Closed ? polyline.NumberOfVertices : polyline.NumberOfVertices - 1;
            for (int i = 0; i < stretches; i++)
            {
                Spot from = At(polyline.GetPoint3dAt(i)), to = At(polyline.GetPoint3dAt((i + 1) % polyline.NumberOfVertices));
                // Seen from behind, an arc turns the other way.
                if ((to - from).Length > 0)
                    Keep(CurveFit.Stretch(from, to, polyline.GetBulgeAt(i) * Math.Sign(polyline.Normal.Z)));
            }
        }

        private CopiedShape FlatArc(Arc arc)
        {
            Spot center = At(arc.Center), first = At(arc.StartPoint) - center, last = At(arc.EndPoint) - center;
            if (arc.Normal.Z < 0) (first, last) = (last, first);
            double start = Math.Atan2(first.Y, first.X), end = Math.Atan2(last.Y, last.X);
            if (end <= start) end += 2 * Math.PI;
            return new CopiedShape.Arc(center, arc.Radius * mm, start, end);
        }

        private void AddCurve(Curve curve, IEnumerable<double> knots)
        {
            double start = curve.StartParam, end = curve.EndParam;
            var breaks = knots.Where(k => k > start && k < end).Append(start).Append(end).Distinct().OrderBy(k => k).ToList();
            foreach (var piece in CurveFit.Fit(
                t => At(curve.GetPointAtParameter(t)),
                t => curve.GetFirstDerivative(t) is var d ? new Spot(d.X * mm, d.Y * mm) : default,
                breaks, Tolerance))
                Keep(piece);
        }

        private void Keep(CopiedShape shape)
        {
            // An upright line has no length seen from above.
            if (shape is CopiedShape.Line line && !((line.To - line.From).Length > 0)) return;
            if (Shapes.Count == MostShapes || _time.Elapsed > MostTime) throw TooMuch();
            Shapes.Add(shape);
        }

        private void CountObjects(long count)
        {
            if (_objects + count > MostObjects || _time.Elapsed > MostTime) throw TooMuch();
            _objects += (int)count;
        }

        // What is in the block itself, for each time an array repeats it. Blocks inside it count
        // when their turn comes.
        private long SizeOf(BlockReference block)
        {
            var definition = (BlockTableRecord)transaction.GetObject(block.BlockTableRecord, OpenMode.ForRead);
            long size = definition.Cast<ObjectId>().Take(MostObjects + 1).LongCount();
            return block is MInsertBlock array ? size * Math.Max(1, (long)array.Rows * array.Columns) : size;
        }

        // On a layer that is off or frozen. A block on a layer that is off still shows its parts
        // on other layers.
        private bool IsHidden(Entity entity) =>
            !entity.LayerId.IsNull
            && transaction.GetObject(entity.LayerId, OpenMode.ForRead) is LayerTableRecord layer
            && (layer.IsFrozen || (layer.IsOff && entity is not BlockReference));

        private void Leave(string kind) => LeftOut[kind] = LeftOut.TryGetValue(kind, out int count) ? count + 1 : 1;

        private Spot At(Point3d point) => new(point.X * mm, point.Y * mm);
    }

    // Lies in the plane of the drawing, or in it upside down.
    private static bool IsFlat(Vector3d normal) => Math.Abs(Math.Abs(normal.Z) - 1) < 1e-9;

    private static string KindOf(Entity entity) => entity switch
    {
        DBText or MText => "text",
        Hatch => "hatches",
        Dimension or Leader or MLeader => "dimensions and leaders",
        Image => "pictures",
        _ => "other objects",
    };
}
