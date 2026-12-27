using System.Linq;
using System.Text.Json;

namespace HatchManager.Core;

// The pipe's JSON, as the window's Rust side reads it (hatch_manager_protocol in
// HatchManager/rust). Every message is {"type": "<Variant>", "payload": ...} with
// snake_case field names, so the names here must match that crate exactly.
//
// Pure on purpose: no AutoCAD types, so the tests can call it without AutoCAD.
public static class Protocol
{
    // The pipe the window connects to. Passed to the window as --pipe.
    public const string PipeName = "HatchManager_IPC";

    // Unit names as the Rust DrawingUnit serializes them (no serde rename).
    public const string InchesUnit = "Inches";
    public const string MillimetersUnit = "Millimeters";

    // The same shape as the kit's BridgeServer.Error, for code the tests run without it.
    public static string Error(string message) => Serialize(new { type = "Error", payload = message });

    public static string Pong() => Serialize(new { type = "Pong" });

    // The answer to GetActiveDrawing, from what the tracker last published.
    public static string ActiveDrawingFrom(ActiveDrawingState? state)
    {
        if (state is null) return ActiveDrawing(null);
        return DrawingUnits.FromText(state.Fingerprint) is { } units
            ? ActiveDrawing(new DrawingInfo(state.DrawingId, state.DisplayName, units.DisplayUnit, units.MmPerUnit,
                DrawingUnits.LookOf(state.Fingerprint)))
            : Error("The drawing's units are not known yet. Try again.");
    }

    // A null drawing means AutoCAD has no active drawing.
    public static string ActiveDrawing(DrawingInfo? drawing) => Serialize(new
    {
        type = "ActiveDrawing",
        payload = drawing is null ? null : new
        {
            drawing_id = drawing.DrawingId,
            drawing_name = drawing.DrawingName,
            unit = drawing.Unit,
            mm_per_unit = drawing.MmPerUnit,
            background = drawing.Look?.Background,
            cursor = drawing.Look?.Cursor is not { } cursor ? null : new
            {
                size = cursor.Size,
                pick_box = cursor.PickBox,
                color = cursor.Color,
                tint = cursor.Tint,
            },
            selection = drawing.Look?.Selection is not { } selection ? null : new
            {
                window = selection.Window,
                crossing = selection.Crossing,
                opacity = selection.Opacity,
            },
            title = drawing.Look?.Title is not { } title ? null : new
            {
                active = title.Active,
                inactive = title.Inactive,
            },
        },
    });

    // The pattern list for the window. Every name carries its count, kind and solid flag.
    public static string DrawingPatterns(string drawingId, GroupResult result) => Serialize(new
    {
        type = "DrawingPatterns",
        payload = new
        {
            drawing_id = drawingId,
            patterns = result.Patterns.Select(p => new
            {
                name = p.Name,
                count = p.Count,
                kind = p.Kind.ToString(),
                solid = p.Solid,
            }),
            gradients_skipped = result.GradientsSkipped,
        },
    });

    // Pattern lines for the requested names. Numbers AutoCAD reports as NaN or infinity
    // become 0, because JSON cannot carry them (the Rust side reads 0 the same way).
    public static string Definitions(IReadOnlyList<PatternDefinitions> definitions) => Serialize(new
    {
        type = "Definitions",
        payload = definitions.Select(d => new
        {
            name = d.Name,
            samples = d.Samples.Select(s => new
            {
                scale = Finite(s.Scale),
                angle_deg = Finite(s.AngleDeg),
                lines = s.Lines.Select(l => new
                {
                    angle_deg = Finite(l.AngleDeg),
                    @base = new[] { Finite(l.BaseX), Finite(l.BaseY) },
                    offset = new[] { Finite(l.OffsetX), Finite(l.OffsetY) },
                    dashes = l.Dashes.Select(Finite).ToArray(),
                }),
            }),
        }),
    });

    // One page of the change feed, as the Rust side's Response::Events reads it: head is the
    // since to send next, reset asks the window to resync. Same shape as Layer Herder's.
    public static string Events(FeedPage page) => Serialize(new
    {
        type = "Events",
        payload = new
        {
            head = page.Head,
            reset = page.Reset,
            events = page.Events.Select(e => new { seq = e.Seq, type = e.Type, payload = e.Payload }),
        },
    });

    // The result of an ApplyPattern. Skipped counts the hatches on locked layers, and
    // failed counts the ones left as they were, with every reason.
    public static string Applied(ApplyEachResult result, int skippedLocked) => Serialize(new
    {
        type = "Applied",
        payload = new
        {
            applied = result.Applied,
            skipped_locked = skippedLocked,
            failed = result.Failed,
            failure_reasons = result.Reasons,
        },
    });

    // The library has a different pattern under this name, so nothing was written. The
    // window may send the Apply again with this exact text as expected_library_text.
    public static string NameTaken(string name, string libraryText) => Serialize(new
    {
        type = "NameTaken",
        payload = new { name, library_text = libraryText },
    });

    // Every pattern in the library, with the text of its file.
    public static string Library(IReadOnlyList<(string Name, string PatText)> patterns) => Serialize(new
    {
        type = "Library",
        payload = patterns.Select(p => new { name = p.Name, pat_text = p.PatText }),
    });

    // What became of an ImportPatterns, name by name.
    public static string Imported(ImportResult result) => Serialize(new
    {
        type = "Imported",
        payload = new
        {
            saved = result.Saved,
            refused = result.Refused.Select(r => new { name = r.Name, reason = r.Reason }),
        },
    });

    // A saved pattern has its new name: the file's new text, and where the old file's backup is.
    public static string Renamed(string name, string libraryText, string backup) => Serialize(new
    {
        type = "Renamed",
        payload = new { name, library_text = libraryText, backup },
    });

    // A saved pattern was removed from the library, and where its backup is.
    public static string Deleted(string name, string backup) => Serialize(new
    {
        type = "Deleted",
        payload = new { name, backup },
    });

    // Shapes copied in AutoCAD, in millimetres, around the point they hang on.
    public static string Copied(CopiedResult result) => Serialize(new
    {
        type = "Copied",
        payload = new
        {
            shapes = result.Shapes.Select(Shape),
            left_out = result.LeftOut.Select(kind => new { kind = kind.Key, count = kind.Value }),
        },
    });

    // As the Rust side's CopiedShape reads it.
    private static object Shape(CopiedShape shape) => shape switch
    {
        CopiedShape.Line l => new { kind = "line", from = Pair(l.From), to = Pair(l.To) },
        CopiedShape.Arc a => new { kind = "arc", center = Pair(a.Center), radius = a.Radius, start = a.Start, end = a.End },
        CopiedShape.Curve c => new { kind = "curve", control = new[] { Pair(c.From), Pair(c.Handle1), Pair(c.Handle2), Pair(c.To) } },
        CopiedShape.Point p => new { kind = "point", at = Pair(p.At) },
        _ => throw new ArgumentOutOfRangeException(nameof(shape)),
    };

    private static double[] Pair(Spot spot) => new[] { Finite(spot.X), Finite(spot.Y) };

    // The patterns of an ImportPatterns. Throws when the message is not one.
    public static IReadOnlyList<ImportItem> ImportItems(JsonElement payload) =>
        payload.GetProperty("patterns").EnumerateArray().Select(p => new ImportItem(
            p.GetProperty("name").GetString() ?? string.Empty,
            p.GetProperty("pat_text").GetString() ?? string.Empty,
            p.TryGetProperty("expected_library_text", out var text) ? text.GetString() : null)).ToList();

    // The hatch an edit started from, from an ApplyPattern's `read_from`: the same shape as a
    // sample in Definitions. Null when it is missing, or not a sample that can be used.
    public static RawSample? ReadFrom(JsonElement payload)
    {
        if (!payload.TryGetProperty("read_from", out var sample) || sample.ValueKind != JsonValueKind.Object)
            return null;
        var lines = sample.GetProperty("lines").EnumerateArray().Select(l => new RawLine(
            l.GetProperty("angle_deg").GetDouble(),
            l.GetProperty("base")[0].GetDouble(), l.GetProperty("base")[1].GetDouble(),
            l.GetProperty("offset")[0].GetDouble(), l.GetProperty("offset")[1].GetDouble(),
            l.GetProperty("dashes").EnumerateArray().Select(d => d.GetDouble()).ToList())).ToList();
        double scale = sample.GetProperty("scale").GetDouble();
        return scale > 0 ? new RawSample(scale, sample.GetProperty("angle_deg").GetDouble(), lines) : null;
    }

    // Null when the request is for AutoCAD's active drawing. Otherwise the whole answer to send,
    // an Error the window can read. Plain text here would show as "expected value at line 1".
    public static string? RefuseDrawing(string? activeDrawingId, string requestDrawingId, string? requestDrawingName) =>
        CheckDrawingTarget(activeDrawingId, requestDrawingId, requestDrawingName) is { } reason ? Error(reason) : null;

    // Null when the request is for AutoCAD's active drawing. Otherwise the refusal text.
    // requestDrawingName is the open drawing's file name, or null when that drawing is no
    // longer open; the message then names the window instead.
    public static string? CheckDrawingTarget(string? activeDrawingId, string requestDrawingId, string? requestDrawingName)
    {
        if (!string.IsNullOrEmpty(requestDrawingId) && activeDrawingId == requestDrawingId) return null;
        if (string.IsNullOrEmpty(activeDrawingId)) return "No drawing is open in AutoCAD. Open one and try again.";
        var switchTo = string.IsNullOrWhiteSpace(requestDrawingName)
            ? "the drawing shown in the Hatch Manager window"
            : requestDrawingName;
        return "AutoCAD is working on a different drawing than the Hatch Manager window. "
            + $"Switch to {switchTo} in AutoCAD and try again.";
    }

    // double.IsFinite is not on .NET Framework 4.8, so test NaN and infinity directly.
    private static double Finite(double value) =>
        double.IsNaN(value) || double.IsInfinity(value) ? 0.0 : value;

    private static string Serialize<T>(T value) => JsonSerializer.Serialize(value);
}

// The drawing AutoCAD has active. Unit is one of the Protocol unit names, and says how to
// show sizes. MmPerUnit is the real size of one drawing unit (see DrawingUnits).
// Look is how its model space looks. What is not known in it is null.
public sealed record DrawingInfo(string DrawingId, string DrawingName, string Unit, double MmPerUnit,
    ModelLook? Look = null);
