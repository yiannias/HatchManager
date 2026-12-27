using System.IO;

namespace HatchManager.Core;

// Where a test build may write. A test build runs on somebody's own computer, so everything
// it writes stays in one folder, named in a file beside the plug-in. Without that file it
// refuses to work: it never falls back to the folders the real plug-in uses.
//
// The real build has none of this (see TEST_PACK in HatchManager.csproj).
public sealed record TestPlace(string Root)
{
    public const string SettingFile = "test-folder.txt";

#if TEST_PACK
    public const bool IsTestBuild = true;
#else
    public const bool IsTestBuild = false;
#endif

    // The folder of the test drawing. AutoCAD looks for pattern files beside the open drawing,
    // so its support path stays as it is.
    public string Patterns => Path.Combine(Root, "drawing");

    // The window's settings and its log.
    public string Window => Path.Combine(Root, "window");

    // Tells the test script that the plug-in started, and which build it is.
    public string LoadedMark => Path.Combine(Root, "results", "loaded.txt");

    // Reads the setting beside the plug-in. Throws, with the reason, when it cannot be used.
    public static TestPlace Read(string pluginFolder)
    {
        string setting = Path.Combine(pluginFolder, SettingFile);
        if (!File.Exists(setting)) throw Refused($"{setting} is missing");
        string root = File.ReadAllText(setting).Trim();
        bool isLocal = root.Length > 3 && char.IsLetter(root[0]) && root[1] == ':' && root[2] == '\\';
        if (!isLocal) throw Refused($"{setting} must hold one folder on this computer, like D:\\Tests\\hatch");
        root = Path.GetFullPath(root).TrimEnd('\\');
        if (new DriveInfo(root.Substring(0, 3)).DriveType == DriveType.Network) throw Refused($"{root} is on a network drive");
        if (!Directory.Exists(root)) throw Refused($"{root} does not exist");
        if (!(Path.GetFullPath(pluginFolder) + "\\").StartsWith(root + "\\", StringComparison.OrdinalIgnoreCase))
            throw Refused($"the plug-in is not inside {root}");
        return new TestPlace(root);
    }

    private static InvalidOperationException Refused(string why) =>
        new($"This is a test build of HatchManager, and it did not start: {why}. Nothing was changed.");
}
