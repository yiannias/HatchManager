using System.IO;
using System.Text;
#if !TEST_PACK
using Autodesk.AutoCAD.ApplicationServices;
#endif

namespace HatchManager.Core;

// The folder of .pat files HatchManager writes, and its place on AutoCAD's support path.
// The file-system helpers are pure (no AutoCAD types) so the tests can run them on a temp
// folder. Only EnsureOnSupportPath touches AutoCAD, and it never throws.
public static class PatternLibrary
{
    // %APPDATA%\HatchManager\patterns, created by EnsureOnSupportPath at load. A test build has
    // its own folder, and has no folder at all until UseTestFolder names it.
    public static string Folder => _folder
        ?? throw new InvalidOperationException("This test build has no pattern folder.");

    private static string? _folder = TestPlace.IsTestBuild ? null : Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "HatchManager", "patterns");

    // For a test build only. The support path is left alone.
    public static void UseTestFolder(TestPlace place)
    {
        Directory.CreateDirectory(place.Patterns);
        _folder = place.Patterns;
    }

#if !TEST_PACK
    // Runs at Initialize. Creates the folder, then appends it to the profile's support path.
    // A failure is logged and never stops the plug-in from loading.
    public static void EnsureOnSupportPath()
    {
        try
        {
            Directory.CreateDirectory(Folder);
            dynamic prefs = Application.Preferences;
            string current = prefs.Files.SupportPath;
            string merged = MergeSupportPath(current ?? string.Empty, Folder);
            if (merged != current) prefs.Files.SupportPath = merged;
        }
        catch (System.Exception ex)
        {
            BridgeServer.Log($"PatternLibrary: could not add {Folder} to the support path: {ex.Message}");
        }
    }
#endif

    // <folder>\<NAME>.pat. The name must already be valid.
    public static string PathFor(string folder, string name) => Path.Combine(folder, name + ".pat");

    // The library file's text, or null when there is no file under this name.
    public static string? ReadExisting(string folder, string name)
    {
        ValidateName(name);
        string path = PathFor(folder, name);
        return File.Exists(path) ? File.ReadAllText(path, Encoding.ASCII) : null;
    }

    // Every pattern in the library: its name, and the text of its file. A file whose name is no
    // pattern name, or that cannot be read, is left out.
    public static IReadOnlyList<(string Name, string PatText)> ReadAll(string folder)
    {
        var all = new List<(string Name, string PatText)>();
        if (!Directory.Exists(folder)) return all;
        foreach (var path in Directory.GetFiles(folder, "*.pat").OrderBy(p => p, StringComparer.OrdinalIgnoreCase))
        {
            try
            {
                var name = Path.GetFileNameWithoutExtension(path);
                ValidateName(name);
                if (new FileInfo(path).Length > MaxFileLength) continue;
                all.Add((name, File.ReadAllText(path, Encoding.ASCII)));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or ArgumentException)
            {
            }
        }
        return all;
    }

    // Far above any pattern this window can draw.
    private const long MaxFileLength = 1024 * 1024;

    // True when writing `newText` would replace a different pattern that the caller was not
    // told about. `expected` is the exact text the caller agreed to replace, or null.
    // Every drawing shares the library, so the file may belong to another one.
    public static bool IsClash(string? existing, string newText, string? expected) =>
        existing is not null
        && !string.Equals(existing, expected, StringComparison.Ordinal)
        && !MeaningfulLines(existing).SequenceEqual(MeaningfulLines(newText), StringComparer.Ordinal);

    private static IEnumerable<string> MeaningfulLines(string patText) =>
        patText.Split('\n').Select(line => line.Trim()).Where(line => line.Length > 0 && !IsTileLine(line));

    // The window keeps what was drawn as comments at the end of the file (tile_text.rs, which
    // has the same words). They say nothing about the hatch.
    private static readonly string[] TileWords = { "TILE", "LINE", "ARC", "SPLINE", "SKETCH", "POINT", "END", "+" };

    private static bool IsTileLine(string line) =>
        line.StartsWith(";%", StringComparison.Ordinal)
        && TileWords.Contains(line.Substring(2).Split(' ')[0], StringComparer.Ordinal);

    // Where Save keeps the version it replaces. AutoCAD does not search this folder.
    public static string BackupFolder(string folder) => Path.Combine(folder, "backups");

    // Writes <folder>\<NAME>.pat, and first keeps the old version as a dated backup. Backups
    // are never overwritten or removed. Returns what it takes to put the old file back.
    public static SavedPattern Save(string folder, string name, string patText, DateTime now)
    {
        ValidateName(name);
        string text = ToPatText(patText);
        string path = PathFor(folder, name);
        byte[]? previous = File.Exists(path) ? File.ReadAllBytes(path) : null;
        string? backup = previous is null ? null : BackUp(folder, name, previous, now);
        WriteBytes(path, Encoding.ASCII.GetBytes(text));
        return new SavedPattern(path, previous, backup);
    }

    // Removes <folder>\<NAME>.pat, and returns where its backup is. The backup is written and
    // read back first, so a failure leaves the file where it was.
    public static string Delete(string folder, string name, DateTime now)
    {
        ValidateName(name);
        string path = PathFor(folder, name);
        byte[] bytes = File.ReadAllBytes(path);
        string backup = BackUp(folder, name, bytes, now);
        if (!File.ReadAllBytes(backup).SequenceEqual(bytes))
            throw new IOException($"The backup {backup} could not be checked, so {name} was not deleted.");
        File.Delete(path);
        return backup;
    }

    // Moves <folder>\<NAME>.pat to its new name, and returns its new text and where the old
    // file's backup is. The new name must be free, or differ in capitals only. A failure leaves
    // the pattern under its old name. Only the name changes: letters that are not ASCII, as in a
    // comment somebody typed, keep their bytes.
    public static (string Text, string Backup) Rename(string folder, string name, string newName, DateTime now)
    {
        ValidateName(name);
        ValidateName(newName);
        string from = PathFor(folder, name);
        string to = PathFor(folder, newName);
        byte[] old = File.ReadAllBytes(from);
        // Notepad may put a mark before the first line, and AutoCAD's name line can be that one.
        int start = old.Take(3).SequenceEqual(Utf8Mark) ? 3 : 0;
        // Two bytes for each letter: such a file is written again as plain text.
        bool wide = old.Length > 1 && (old[0], old[1]) is (0xFF, 0xFE) or (0xFE, 0xFF);
        byte[] bytes = wide
            ? Encoding.ASCII.GetBytes(WithName(File.ReadAllText(from, Encoding.ASCII), name, newName))
            : EveryByte.GetBytes(WithName(EveryByte.GetString(old, start, old.Length - start), name, newName));
        var answer = (Text: Encoding.ASCII.GetString(bytes), Backup: BackUp(folder, name, old, now));
        if (!File.ReadAllBytes(answer.Backup).SequenceEqual(old))
            throw new IOException($"The backup {answer.Backup} could not be checked, so {name} was not renamed.");

        if (string.Equals(name, newName, StringComparison.OrdinalIgnoreCase))
        {
            // One file to Windows, so it is written first and then takes its new capitals.
            WriteBytes(from, bytes);
            try
            {
                File.Move(from, to);
            }
            catch
            {
                WriteBytes(from, old);
                throw;
            }
            return answer;
        }
        if (File.Exists(to)) throw new IOException($"You already have a pattern called {newName}.");
        WriteBytes(to, bytes);
        try
        {
            File.Delete(from);
        }
        catch
        {
            File.Delete(to);
            throw;
        }
        return answer;
    }

    // Latin-1 has one letter for each byte, so a text read and written with it keeps them all.
    private static readonly Encoding EveryByte = Encoding.GetEncoding(28591);
    private static readonly byte[] Utf8Mark = { 0xEF, 0xBB, 0xBF };

    // True when a backup shows that this very pattern had this name before: the same file, but
    // for the name's own line.
    public static bool WasCalled(string folder, string name, string patText)
    {
        string backups = BackupFolder(folder);
        if (!Directory.Exists(backups)) return false;
        var lines = WithoutHeader(patText);
        return Directory.GetFiles(backups, name + BackupStamp)
            .Any(kept => ReadOrEmpty(kept) is { Length: > 0 } text
                && WithoutHeader(text).SequenceEqual(lines, StringComparer.Ordinal));
    }

    // A backup that cannot be read says nothing about a name.
    private static string ReadOrEmpty(string path)
    {
        try
        {
            return File.ReadAllText(path, Encoding.ASCII);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            return "";
        }
    }

    private const string BackupStamp = "_????-??-??_??????*.pat";

    private static List<string> WithoutHeader(string patText)
    {
        var lines = MeaningfulLines(patText).ToList();
        int header = lines.FindIndex(line => HeaderName(line) is not null);
        if (header >= 0) lines.RemoveAt(header);
        return lines;
    }

    // The same file with the pattern under another name. AutoCAD finds a pattern only when the
    // name in the file is the file's own. A description that no longer fits on the line is cut.
    public static string WithName(string text, string name, string newName)
    {
        var lines = text.Split('\n');
        int header = Array.FindIndex(lines, line => string.Equals(HeaderName(line), name, StringComparison.OrdinalIgnoreCase));
        if (header < 0) header = Array.FindIndex(lines, line => HeaderName(line) is not null);
        if (header < 0) throw new ArgumentException($"The file of {name} has no pattern in it, so it cannot be renamed.");
        if (lines.Where((_, i) => i != header).Any(other => string.Equals(HeaderName(other), newName, StringComparison.OrdinalIgnoreCase)))
            throw new ArgumentException($"The file of {name} has another pattern in it called {newName}. Pick another name.");
        string line = lines[header].TrimEnd('\r');
        string end = lines[header].Substring(line.Length);
        int comma = line.IndexOf(',');
        line = "*" + newName + (comma < 0 ? "" : line.Substring(comma));
        if (line.Length > MaxLineLength) line = line.Substring(0, MaxLineLength).TrimEnd();
        lines[header] = line + end;
        return string.Join("\n", lines);
    }

    // The name on a pattern's first line, "*NAME, description", or null for any other line.
    private static string? HeaderName(string line)
    {
        line = line.Trim();
        return line.Length > 0 && line[0] == '*' ? line.Substring(1).Split(',')[0].Trim() : null;
    }

    // Keeps `bytes` as backups\<NAME>_<date>_<time>.pat, and returns the path. A version that
    // is already kept is not kept twice.
    private static string BackUp(string folder, string name, byte[] bytes, DateTime now)
    {
        string backups = BackupFolder(folder);
        Directory.CreateDirectory(backups);
        foreach (var kept in Directory.GetFiles(backups, name + BackupStamp))
            if (File.ReadAllBytes(kept).SequenceEqual(bytes)) return kept;

        string stamp = now.ToString("yyyy-MM-dd_HHmmss", System.Globalization.CultureInfo.InvariantCulture);
        for (int copy = 1; ; copy++)
        {
            string path = Path.Combine(backups, copy == 1 ? $"{name}_{stamp}.pat" : $"{name}_{stamp}-{copy}.pat");
            if (File.Exists(path)) continue;
            WriteBytes(path, bytes);
            return path;
        }
    }

    // Writes beside the file, then swaps, so a failed write leaves the old file in place.
    internal static void WriteBytes(string path, byte[] bytes)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        string temp = path + ".tmp";
        try
        {
            File.WriteAllBytes(temp, bytes);
            if (File.Exists(path)) File.Replace(temp, path, null);
            else File.Move(temp, path);
        }
        catch
        {
            if (File.Exists(temp)) File.Delete(temp);
            throw;
        }
    }

    // The bytes AutoCAD reads: plain ASCII, CRLF line endings, and a blank last line, which
    // AutoCAD needs to see the last pattern. Text AutoCAD would misread is refused, not
    // converted: non-ASCII characters, long lines, and too many dashes.
    public static string ToPatText(string patText)
    {
        foreach (char c in patText)
        {
            if (c > 127)
                throw new ArgumentException(
                    "The pattern text has a character outside plain ASCII. AutoCAD reads .pat files as ASCII. Remove the character and apply again.");
        }
        var lines = patText.Replace("\r\n", "\n").TrimEnd('\n').Split('\n');
        foreach (var line in lines)
        {
            if (line.Length > MaxLineLength)
                throw new ArgumentException(
                    $"The pattern has a line over {MaxLineLength} characters, which AutoCAD cannot read. Try a smaller tile.");
            bool isPatternLine = line.Length > 0 && line[0] != '*' && line[0] != ';';
            if (isPatternLine && line.Split(',').Length > 5 + MaxDashes)
                throw new ArgumentException(
                    $"The pattern has a line with more than {MaxDashes} dashes, which AutoCAD cannot read.");
        }
        return string.Join("\r\n", lines) + "\r\n\r\n";
    }

    // AutoCAD's limits for one line of a .pat file.
    private const int MaxLineLength = 80;
    private const int MaxDashes = 6;

    // Accepts 1 to 31 letters, digits, '_', '-' and '$', starting with a letter or a digit,
    // which is AutoCAD's rule. Anything else, including a path
    // separator, is refused, so the name is always a safe file name and a legal AutoCAD name.
    public static void ValidateName(string name)
    {
        if (name is null || name.Length < 1 || name.Length > 31 || !IsLetterOrDigit(name[0]) || !name.All(IsNameChar))
            throw new ArgumentException(NameRule);
    }

    // The message the pipe returns for a bad name.
    public const string NameRule =
        "Pattern names for AutoCAD start with a letter or a digit, and can use letters, digits, -, _ and $ (up to 31 characters).";

    private static bool IsNameChar(char c) => IsLetterOrDigit(c) || c == '_' || c == '-' || c == '$';

    // Plain ASCII only: char.IsLetterOrDigit would let accented letters through.
    private static bool IsLetterOrDigit(char c) =>
        (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9');

    // Returns `current` unchanged when `folder` is already listed (any case, trailing
    // backslashes ignored). Otherwise appends it with ';'. Entries are never removed or moved.
    public static string MergeSupportPath(string current, string folder)
    {
        string wanted = NormalizePath(folder);
        foreach (var part in current.Split(';'))
        {
            string entry = NormalizePath(part);
            if (entry.Length > 0 && string.Equals(entry, wanted, StringComparison.OrdinalIgnoreCase))
                return current;
        }
        if (current.Trim().Length == 0) return folder;
        return current.EndsWith(";", StringComparison.Ordinal) ? current + folder : current + ";" + folder;
    }

    // The other file AutoCAD would read for this name instead of the library's, or null.
    // `found` is where AutoCAD finds <NAME>.pat now, or null when it finds none.
    public static string? OtherFile(string folder, string name, string? found) =>
        found is null || string.Equals(
            Path.GetFullPath(found), Path.GetFullPath(PathFor(folder, name)), StringComparison.OrdinalIgnoreCase)
            ? null
            : found;

    private static string NormalizePath(string path) => path.Trim().TrimEnd('\\');
}

// A library file that was just written, the bytes it replaced (null when it is new), and
// where those are kept.
public sealed class SavedPattern(string path, byte[]? previous, string? backupPath)
{
    public string FilePath { get; } = path;

    public string? BackupPath { get; } = backupPath;

    // Puts the library back as it was before the write. The backups are left alone.
    public void Restore()
    {
        if (previous is null) File.Delete(FilePath);
        else PatternLibrary.WriteBytes(FilePath, previous);
    }

    // What to tell the user when Restore fails.
    public string HowToRecover => BackupPath is null
        ? $"The new file is {FilePath}. Delete it."
        : $"Your earlier version is safe in {BackupPath}.";
}
