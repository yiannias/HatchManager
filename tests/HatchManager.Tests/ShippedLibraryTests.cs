using System.Text;
using HatchManager.Core;
using Xunit;

namespace HatchManager.Tests;

// The library in the repository's own folder, as the bundle ships it.
public class ShippedLibraryTests
{
    private static readonly string Root = FindRoot();
    private static readonly string[] Files = Directory.GetFiles(Path.Combine(Root, "patterns"), "*.pat");

    private static string FindRoot()
    {
        for (var at = new DirectoryInfo(AppContext.BaseDirectory); at is not null; at = at.Parent)
            if (File.Exists(Path.Combine(at.FullName, "library", "library.json"))) return Path.Combine(at.FullName, "library");
        // Builds with --artifacts-path run outside the repository.
        for (var at = new DirectoryInfo(Directory.GetCurrentDirectory()); at is not null; at = at.Parent)
            if (File.Exists(Path.Combine(at.FullName, "library", "library.json"))) return Path.Combine(at.FullName, "library");
        return Path.Combine(Path.GetDirectoryName(SourceFile())!, "..", "..", "library");
    }

    private static string SourceFile([System.Runtime.CompilerServices.CallerFilePath] string path = "") => path;

    [Fact]
    public void EveryFileIsOnePatternThatAutoCadCanRead()
    {
        Assert.NotEmpty(Files);
        foreach (var file in Files)
        {
            var name = Path.GetFileNameWithoutExtension(file);
            PatternLibrary.ValidateName(name);
            var text = File.ReadAllText(file, Encoding.ASCII);
            Assert.Equal(name, Assert.Single(BuiltInPatterns.NamesIn(text)));
            // Throws on long lines, too many dashes, and characters outside ASCII.
            PatternLibrary.ToPatText(text);
            Assert.EndsWith("\r\n\r\n", text);
            Assert.Equal(text.Count(c => c == '\n'), text.Split(new[] { "\r\n" }, StringSplitOptions.None).Length - 1);
        }
    }

    [Fact]
    public void TheNotesNameEveryPattern()
    {
        var lines = File.ReadAllLines(Path.Combine(Root, ShippedLibrary.NotesFile));
        foreach (var file in Files) Assert.Contains(Path.GetFileNameWithoutExtension(file), lines);
    }

    [Fact]
    public void NotesAreFoundBesideTheEraFolderOrNotAtAll()
    {
        var bundle = Path.Combine(Path.GetTempPath(), Path.GetRandomFileName());
        var era = Directory.CreateDirectory(Path.Combine(bundle, "R26")).FullName;
        try
        {
            Assert.Null(ShippedLibrary.NotesPath(era));
            Directory.CreateDirectory(Path.Combine(bundle, "Library"));
            var notes = Path.Combine(bundle, "Library", ShippedLibrary.NotesFile);
            File.WriteAllText(notes, "x");
            Assert.Equal(notes, ShippedLibrary.NotesPath(era));
        }
        finally
        {
            Directory.Delete(bundle, true);
        }
    }
}
