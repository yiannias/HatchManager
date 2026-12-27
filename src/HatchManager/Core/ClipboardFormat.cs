using System.Text;

namespace HatchManager.Core;

// What AutoCAD's Copy puts on the clipboard: the path of a small temporary drawing with the
// copied objects, and the point they were picked up by. Pure on purpose: the tests need neither
// AutoCAD nor a clipboard.
//
// The layout is ClipboardInfo in ObjectARX's clipdata.h: UTF-16, 1,120 bytes on 64-bit Windows.
public sealed record CopiedFile(string Path, Spot? PickedUpAt)
{
    private const int PathBytes = 260 * 2;
    private const int PointAt = 1056;

    // The formats AutoCAD and AutoCAD LT use, newest first. The number is not the release:
    // 2021 to 2024 were all seen to write "AutoCAD.r22".
    public static IReadOnlyList<string> FormatsIn(IEnumerable<string> names) => names
        .Select(name => (Name: name, Number: NumberOf(name)))
        .Where(format => format.Number is not null)
        .OrderByDescending(format => format.Number)
        .Select(format => format.Name)
        .ToList();

    private static int? NumberOf(string name)
    {
        foreach (var start in new[] { "AutoCAD.r", "AutoCAD-LT" })
            if (name.StartsWith(start, StringComparison.OrdinalIgnoreCase)
                && int.TryParse(name.Substring(start.Length), System.Globalization.NumberStyles.None,
                    System.Globalization.CultureInfo.InvariantCulture, out int number))
                return number;
        return null;
    }

    // Null when the bytes are not that. Other programs use the same format names for other
    // things, so only a drawing on a drive of this computer counts.
    public static CopiedFile? Read(byte[] data)
    {
        var text = Encoding.Unicode.GetString(data, 0, Math.Min(data.Length, PathBytes) / 2 * 2);
        int end = text.IndexOf('\0');
        var path = end < 0 ? text : text.Substring(0, end);
        bool drawing = path.Length > 7 && path[1] == ':' && (path[2] is '\\' or '/')
            && path.EndsWith(".dwg", StringComparison.OrdinalIgnoreCase)
            && path.IndexOfAny(System.IO.Path.GetInvalidPathChars()) < 0;
        if (!drawing) return null;
        if (data.Length < PointAt + 16) return new CopiedFile(path, null);
        var point = new Spot(BitConverter.ToDouble(data, PointAt), BitConverter.ToDouble(data, PointAt + 8));
        return new CopiedFile(path, point.IsFinite ? point : null);
    }
}
