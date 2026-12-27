using System.Runtime.CompilerServices;
using Autodesk.AutoCAD.ApplicationServices;
using Autodesk.AutoCAD.DatabaseServices;

namespace HatchManager.Core;

// AutoCAD keeps a drawn copy of each block insert. An Undo of a hatch inside a block puts the
// hatch back, and leaves the old picture on the screen until a REGEN (seen in AutoCAD on
// December 23, 2026). This watches the hatches an Apply changed inside blocks, and asks for
// a redraw when an Undo or a Redo changed one. Runs on AutoCAD's thread only.
internal sealed class UndoRedraw(Action<Document> redraw)
{
    private static readonly HashSet<string> Commands =
        new(StringComparer.OrdinalIgnoreCase) { "U", "UNDO", "REDO", "MREDO" };

    private readonly ConditionalWeakTable<Document, Dictionary<ObjectId, string>> _watched = new();

    // Call after an Apply, with the changed hatches that are inside blocks. Never throws: the
    // Apply worked, and only a later redraw is at stake.
    public void Watch(Document document, IReadOnlyCollection<ObjectId> hatches)
    {
        try
        {
            if (hatches.Count == 0) return;
            if (!_watched.TryGetValue(document, out var known))
            {
                known = new Dictionary<ObjectId, string>();
                _watched.Add(document, known);
                document.CommandEnded += OnCommandEnded;
            }
            foreach (var id in hatches) known[id] = Look(document, id);
        }
        catch (System.Exception ex)
        {
            BridgeServer.Log($"Could not watch for an Undo: {ex.Message}");
        }
    }

    private void OnCommandEnded(object? sender, CommandEventArgs e)
    {
        // An exception here would reach AutoCAD.
        try
        {
            if (!Commands.Contains(e.GlobalCommandName)
                || sender is not Document document
                || !_watched.TryGetValue(document, out var known)) return;
            bool changed = false;
            foreach (var id in known.Keys.ToList())
            {
                var now = Look(document, id);
                changed |= now != known[id];
                known[id] = now;
            }
            if (changed) redraw(document);
        }
        catch (System.Exception ex)
        {
            BridgeServer.Log($"Could not look for a redraw after {e.GlobalCommandName}: {ex.Message}");
        }
    }

    // Enough of a hatch to tell one pattern from another.
    private static string Look(Document document, ObjectId id)
    {
        if (id.IsErased) return string.Empty;
        using var tr = document.Database.TransactionManager.StartOpenCloseTransaction();
        var hatch = (Hatch)tr.GetObject(id, OpenMode.ForRead);
        var look = string.Join(";", HatchReader.ReadLines(hatch).Select(l =>
            $"{l.AngleDeg:R},{l.BaseX:R},{l.BaseY:R},{l.OffsetX:R},{l.OffsetY:R},{string.Join(",", l.Dashes)}"));
        tr.Commit();
        return look;
    }
}
