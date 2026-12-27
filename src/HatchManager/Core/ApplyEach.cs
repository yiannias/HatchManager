namespace HatchManager.Core;

// How many items a change worked on, how many it could not, and why: each different reason
// once, with its count when there is more than one. Null when nothing failed.
public sealed record ApplyEachResult(int Applied, int Failed, string? Reasons);

// Applies a change to every item on its own, so one bad hatch does not stop the rest.
// Pure on purpose: the caller's `change` must undo its own half-done work when it throws.
public static class ApplyEach
{
    public static ApplyEachResult Run<T>(IEnumerable<T> items, Action<T> change)
    {
        int applied = 0, failed = 0;
        var reasons = new List<(string Text, int Count)>();
        foreach (var item in items)
        {
            try
            {
                change(item);
                applied++;
            }
            catch (Exception ex)
            {
                failed++;
                int seen = reasons.FindIndex(r => r.Text == ex.Message);
                if (seen < 0) reasons.Add((ex.Message, 1));
                else reasons[seen] = (ex.Message, reasons[seen].Count + 1);
            }
        }
        string? why = reasons.Count switch
        {
            0 => null,
            1 => reasons[0].Text,
            _ => string.Join("; ", reasons.Select(r => $"{r.Text} ({r.Count})")),
        };
        // Nothing worked, so this was no Apply at all. The caller then puts everything back.
        if (applied == 0 && failed > 0)
            throw new InvalidOperationException(
                $"No hatch could be changed, so nothing was changed. The reason: {why}.");
        return new ApplyEachResult(applied, failed, why);
    }
}
