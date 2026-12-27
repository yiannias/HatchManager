namespace HatchManager.Core;

// The pattern names AutoCAD already has. A library file must never take one of them, even
// when this drawing does not use it. Pure: the caller finds and reads the files.
public static class BuiltInPatterns
{
    // AutoCAD's own pattern files, for imperial and metric drawings.
    public static readonly string[] FileNames = { "acad.pat", "acadiso.pat" };

    // The names in the files that `readFile` can read, plus SOLID. `readFile` returns null for
    // a file that is missing or cannot be read. Null when neither file could be read: the
    // names are then unknown, and the caller must not treat any name as free.
    public static HashSet<string>? Load(Func<string, string?> readFile)
    {
        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase) { "SOLID" };
        bool readAny = false;
        foreach (var file in FileNames)
        {
            if (readFile(file) is not { } text) continue;
            readAny = true;
            names.UnionWith(NamesIn(text));
        }
        return readAny ? names : null;
    }

    // The name on every "*NAME, description" line. Everything after ';' is a comment.
    public static IEnumerable<string> NamesIn(string patText)
    {
        foreach (var raw in patText.Split('\n'))
        {
            var line = raw.Split(';')[0].Trim();
            if (line.Length < 2 || line[0] != '*') continue;
            var name = line.Substring(1).Split(',')[0].Trim();
            if (name.Length > 0) yield return name;
        }
    }
}
