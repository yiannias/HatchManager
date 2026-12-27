#nullable enable
using HatchManager.Core;
using Xunit;

namespace HatchManager.Tests;

// A test build writes in one folder only, and does not start without it.
public class TestPlaceTests
{
    private static void InFolder(Action<string, string> test)
    {
        var root = Path.Combine(Path.GetTempPath(), "hm-place-" + Guid.NewGuid().ToString("N"));
        var plugin = Path.Combine(root, "plugin");
        Directory.CreateDirectory(plugin);
        try { test(root, plugin); }
        finally { Directory.Delete(root, recursive: true); }
    }

    private static void Set(string plugin, string text) => File.WriteAllText(Path.Combine(plugin, TestPlace.SettingFile), text);

    private static string Refusal(string plugin) =>
        Assert.Throws<InvalidOperationException>(() => TestPlace.Read(plugin)).Message;

    [Fact]
    public void Everything_is_inside_the_named_folder() => InFolder((root, plugin) =>
    {
        Set(plugin, root + "\\\r\n");
        var place = TestPlace.Read(plugin);
        Assert.Equal(root, place.Root);
        Assert.All(new[] { place.Patterns, place.Window, place.LoadedMark }, path => Assert.StartsWith(root + "\\", path));
    });

    [Fact]
    public void Without_a_usable_folder_it_refuses() => InFolder((root, plugin) =>
    {
        Assert.Contains("is missing", Refusal(plugin));
        foreach (var bad in new[] { "", "hatch", "..\\hatch", @"\\server\share\hatch", "D:hatch", "%APPDATA%" })
        {
            Set(plugin, bad);
            Assert.Contains("must hold one folder", Refusal(plugin));
        }
        Set(plugin, root + "-gone");
        Assert.Contains("does not exist", Refusal(plugin));
        var other = Path.Combine(root, "other");
        Directory.CreateDirectory(other);
        Set(plugin, other);
        Assert.Contains("is not inside", Refusal(plugin));
    });

    [Fact]
    public void The_real_build_is_not_a_test_build() => Assert.False(TestPlace.IsTestBuild);
}
