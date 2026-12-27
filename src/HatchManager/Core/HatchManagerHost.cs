using System.IO;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Threading.Tasks;
using System.Windows.Input;
using System.Windows.Threading;
using Autodesk.AutoCAD.ApplicationServices;
using Autodesk.AutoCAD.DatabaseServices;

namespace HatchManager.Core;

// Connects HatchManager to the shared AcadBridgeKit: the pipe's handlers, the
// active-drawing tracker, and the ribbon and menu entries. The kit owns the
// plumbing; this file holds only what HatchManager adds.
internal static class HatchManagerHost
{
    // A test build's own folder, and why it did not start. Both are null in the real build.
    public static TestPlace? Place { get; set; }
    public static string? Refusal { get; set; }

    // Layer Herder, Hatch Manager, and Stair Planner share one menu and one Add-ins panel.
    // All of them must use these names, and an order of their own.
    private const string Toolkit = "Toolkit";
    // Used only when some other program already has a menu called Toolkit.
    private const string ToolkitFallback = "Toolkit Plug-ins";
    private const int ToolkitOrder = 200;
    private const string Command = "HATCHMANAGER";

    // Our item in the shared menu. It takes off the menu of our own that 0.4.0 and older had.
    public static bool SetupMenu() =>
        SharedMenu.Setup(new SharedMenuOptions
        {
            MenuTitle = Toolkit,
            FallbackMenuTitle = ToolkitFallback,
            LegacyMenuTitles = new[] { "HatchManager" },
            ItemLabel = "Hatch Manager...",
            CommandName = Command,
            Order = ToolkitOrder,
        }, install: true);

    // Our button in the shared Add-ins panel. False until AutoCAD's ribbon is ready.
    public static bool SetupRibbon() =>
        SharedPanel.Setup(new SharedPanelOptions
        {
            PanelTitle = Toolkit,
            Order = ToolkitOrder,
            ButtonName = Command,
            ButtonText = "Hatch\nManager",
            ToolTip = "Open Hatch Manager",
            CommandHandler = new OpenHatchManagerRibbonCommand(),
            ResourcePrefix = "HatchManager.Resources.",
            LargeIconFile = "ribbon32.png",
            SmallIconFile = "ribbon16.png",
        });

    // Registers the pipe's handlers, then starts the pipe and the tracker. Kit starts
    // ignore a second call, so the command may call this again before it launches
    // the window, in case Initialize ran before AutoCAD was ready.
    // Must run on AutoCAD's thread, which it keeps for the pipe's requests.
    public static void Start()
    {
        _autoCad ??= OnThisThread(Dispatcher.CurrentDispatcher);
        BridgeServer.Register("Ping", _ => Protocol.Pong());
        BridgeServer.Register("GetActiveDrawing", _ => Protocol.ActiveDrawingFrom(ActiveDrawingRegistry.Current));
        BridgeServer.RegisterAsync("ListDrawingPatterns", root => ListDrawingPatternsAsync(root));
        BridgeServer.RegisterAsync("GetPatternDefinitions", root => GetPatternDefinitionsAsync(root));
        BridgeServer.RegisterAsync("ApplyPattern", root => ApplyPatternAsync(root));
        // Reads files only, so it needs no turn on AutoCAD's thread.
        BridgeServer.Register("ListLibrary", _ => Protocol.Library(PatternLibrary.ReadAll(PatternLibrary.Folder)));
        BridgeServer.RegisterAsync("ImportPatterns", root => ImportPatternsAsync(root));
        BridgeServer.RegisterAsync("DeletePattern", root => DeletePatternAsync(root));
        BridgeServer.RegisterAsync("RenamePattern", root => RenamePatternAsync(root));
        BridgeServer.RegisterAsync("GetCopied", _ => GetCopiedAsync());
        // The window polls about once a second; those polls are answered, not logged.
        BridgeServer.QuietRequestTypes.Add("PollEvents");
        BridgeServer.Register("PollEvents", PollEventsResponse);
        // The tracker first: it publishes the drawing that the first request asks about.
        ActiveDrawingTracker.Fingerprint = UnitsOf;
        ActiveDrawingTracker.Start();
        PublishActive(Application.DocumentManager.MdiActiveDocument);
        BridgeServer.Start();
    }

    public static void Stop()
    {
        ActiveDrawingTracker.Stop();
        BridgeServer.Stop();
    }

    // The drawing's units, kept with its name and id, so the pipe can answer which drawing
    // is active without a turn on AutoCAD's thread.
    private static string UnitsOf(Database database) =>
        DrawingUnits.WithLook(
            DrawingUnits.ToText(DrawingUnits.From((int)database.Insunits, (int)database.Measurement)),
            ModelBackground.Current());

    // Refreshes what the pipe answers with. The tracker does this after each command; units
    // can also change without one (a program sets INSUNITS), so each request does it too.
    private static void PublishActive(Document? document)
    {
        if (document is null) return;
        ActiveDrawingRegistry.Publish(
            ActiveDrawingTracker.GetDrawingId(document),
            Path.GetFileName(document.Name),
            UnitsOf(document.Database));
    }

    // The change feed: every event after the window's last seq. A null or missing
    // since asks for a fresh head, which the window treats as a resync. Read is locked
    // inside EventFeed, so this needs no AutoCAD thread.
    private static string PollEventsResponse(JsonElement root)
    {
        long? since = null;
        if (root.TryGetProperty("payload", out var pollPayload)
            && pollPayload.ValueKind == JsonValueKind.Object
            && pollPayload.TryGetProperty("since", out var sinceElement)
            && sinceElement.ValueKind == JsonValueKind.Number)
            since = sinceElement.GetInt64();
        return Protocol.Events(EventFeed.Shared.Read(since));
    }

    // Names and counts for the whole drawing. The pipe answers with Error when the
    // request names a drawing other than AutoCAD's active one.
    private static Task<string> ListDrawingPatternsAsync(JsonElement root)
    {
        var drawingId = DrawingIdOf(root);
        return OnAutoCadAsync(() =>
        {
            var document = RequireTargetDrawing(drawingId, out var error);
            if (document is null) return error!;
            return Protocol.DrawingPatterns(drawingId, PatternGrouping.Group(HatchReader.List(document)));
        });
    }

    // Pattern lines for the requested names only, one per distinct (scale, angle).
    private static Task<string> GetPatternDefinitionsAsync(JsonElement root)
    {
        var drawingId = DrawingIdOf(root);
        var names = NamesOf(root);
        return OnAutoCadAsync(() =>
        {
            var document = RequireTargetDrawing(drawingId, out var error);
            if (document is null) return error!;
            return Protocol.Definitions(HatchReader.Definitions(document, names));
        });
    }

    // Saves patterns in the library. The steps are in ImportJob. AutoCAD is asked only where it
    // finds pattern files, and the drawing is not changed.
    private static Task<string> ImportPatternsAsync(JsonElement root)
    {
        var drawingId = PayloadString(root, "drawing_id");
        var items = Protocol.ImportItems(root.GetProperty("payload"));
        return OnAutoCadAsync(() =>
        {
            var document = RequireTargetDrawing(drawingId, out var error);
            return document is null
                ? error!
                : Protocol.Imported(ImportJob.Run(new AcadHatchDrawing(document), PatternLibrary.Folder, items, DateTime.Now));
        });
    }

    // Removes a saved pattern. The steps are in DeleteJob. AutoCAD is asked only which patterns
    // the drawing uses, and the drawing is not changed.
    private static Task<string> DeletePatternAsync(JsonElement root)
    {
        var drawingId = PayloadString(root, "drawing_id");
        var name = PayloadString(root, "name");
        var expected = PayloadString(root, "expected_library_text");
        return OnAutoCadAsync(() =>
        {
            var document = RequireTargetDrawing(drawingId, out var error);
            return document is null
                ? error!
                : DeleteJob.Run(new AcadHatchDrawing(document), PatternLibrary.Folder, name, expected, DateTime.Now);
        });
    }

    // Renames a saved pattern. The steps are in RenameJob. The window waits for this answer, so
    // a busy AutoCAD soon says no, and then nothing is renamed later either.
    private static Task<string> RenamePatternAsync(JsonElement root)
    {
        var drawingId = PayloadString(root, "drawing_id");
        var name = PayloadString(root, "name");
        var waited = System.Diagnostics.Stopwatch.StartNew();
        var newName = PayloadString(root, "new_name");
        var expected = PayloadString(root, "expected_library_text");
        return OnAutoCadAsync(() =>
        {
            var document = RequireTargetDrawing(drawingId, out var error);
            return document is null
                ? error!
                : RenameJob.Run(new AcadHatchDrawing(document), PatternLibrary.Folder, name, newName, expected, DateTime.Now,
                    () => waited.Elapsed < RenameStartsWithin);
        }, RenameTimeout);
    }

    // The shapes that were copied in AutoCAD, in this drawing or another one. Nothing changes.
    private static Task<string> GetCopiedAsync() => OnAutoCadAsync(() =>
        ClipboardReader.Find() is { } copied
            ? Protocol.Copied(CopiedReader.Read(copied))
            : BridgeServer.Error("Nothing from AutoCAD is on the clipboard. Copy some shapes in a drawing first."));

    // The steps are in ApplyJob. Any failure becomes an Error response.
    private static async Task<string> ApplyPatternAsync(JsonElement root)
    {
        var drawingId = PayloadString(root, "drawing_id");
        var request = new ApplyRequest(
            PayloadString(root, "name"),
            PayloadString(root, "pat_text"),
            PayloadOptionalString(root, "expected_library_text"),
            PayloadNumber(root, "mm_per_unit"),
            Protocol.ReadFrom(root.GetProperty("payload")));
        Document? changed = null;
        var reply = await OnAutoCadAsync(() =>
        {
            var document = RequireTargetDrawing(drawingId, out var error);
            if (document is null) return error!;
            // Outside a command, a change needs the drawing's lock. The named write lock is
            // also what makes the whole Apply one step for UNDO.
            using var writeLock = document.LockDocument(
                DocumentLockMode.Write, "HATCHMANAGERAPPLY", "Hatch Manager Apply", false);
            var drawing = new AcadHatchDrawing(document);
            var answer = ApplyJob.Run(drawing, PatternLibrary.Folder, request, DateTime.Now);
            if (drawing.Changed)
            {
                changed = document;
                _undoRedraw.Watch(document, drawing.ChangedInBlocks);
            }
            return answer;
        }).ConfigureAwait(false);
        if (changed is not null) await RedrawAsync(changed).ConfigureAwait(false);
        return reply;
    }

    // Outside a command, AutoCAD does not redraw on its own. The hatches are already changed,
    // so a redraw that fails must not make the Apply look failed.
    //
    // Two redraws, each in a turn of its own, after the lock is gone. In AutoCAD, on
    // December 23, 2026, one alone sometimes drew a circle's many short pieces as noise. An
    // ActiveX Regen also cleared that, but it adds steps of its own to the Undo list, so one
    // UNDO no longer reversed an Apply. Editor.Regen adds none.
    private static async Task RedrawAsync(Document document)
    {
        try
        {
            for (int turn = 0; turn < 2; turn++)
                await _autoCad!.RunAsync(() =>
                {
                    if (document == Application.DocumentManager.MdiActiveDocument) document.Editor.Regen();
                    return true;
                }, RedrawTimeout).ConfigureAwait(false);
        }
        catch (System.Exception ex)
        {
            BridgeServer.Log($"Could not redraw the drawing: {ex.Message}");
        }
    }

    // The active drawing, or null with the whole answer to send in `error` when the request names
    // another drawing. Runs on AutoCAD's thread.
    private static Document? RequireTargetDrawing(string drawingId, out string? error)
    {
        var active = Application.DocumentManager.MdiActiveDocument;
        PublishActive(active);
        var requested = ActiveDrawingTracker.TryFindDocument(drawingId);
        var requestedName = requested is null ? null : Path.GetFileName(requested.Name);
        var activeId = active is null ? null : ActiveDrawingTracker.GetDrawingId(active);
        error = Protocol.RefuseDrawing(activeId, drawingId, requestedName);
        if (error is not null) return null;
        // Protocol.RefuseDrawing returns null only when the ids match, so there is an active drawing.
        return active;
    }

    private static string DrawingIdOf(JsonElement root) => PayloadString(root, "drawing_id");

    // A string field of the request's payload, or empty when it is missing.
    private static string PayloadString(JsonElement root, string field) =>
        PayloadOptionalString(root, field) ?? string.Empty;

    // The same, or null when the field is missing or null.
    private static string? PayloadOptionalString(JsonElement root, string field) =>
        root.TryGetProperty("payload", out var payload)
            && payload.TryGetProperty(field, out var value)
            && value.ValueKind == JsonValueKind.String
            ? value.GetString()
            : null;

    // A number field of the request's payload, or null when it is missing.
    private static double? PayloadNumber(JsonElement root, string field) =>
        root.TryGetProperty("payload", out var payload)
            && payload.TryGetProperty(field, out var value)
            && value.ValueKind == JsonValueKind.Number
            ? value.GetDouble()
            : null;

    private static IReadOnlyList<string> NamesOf(JsonElement root)
    {
        var names = new List<string>();
        if (root.TryGetProperty("payload", out var payload)
            && payload.TryGetProperty("names", out var list)
            && list.ValueKind == JsonValueKind.Array)
        {
            foreach (var item in list.EnumerateArray())
                if (item.ValueKind == JsonValueKind.String && item.GetString() is { Length: > 0 } name)
                    names.Add(name);
        }
        return names;
    }

    // Runs `work` on AutoCAD's thread, and waits for its response. The pipe worker must not
    // touch AutoCAD objects. Any failure becomes an Error response.
    private static async Task<string> OnAutoCadAsync(Func<string> work, TimeSpan? timeout = null)
    {
        try
        {
            return await _autoCad!.RunAsync(work, timeout ?? BusyTimeout).ConfigureAwait(false);
        }
        catch (System.Exception ex)
        {
            return BridgeServer.Error(ex.Message);
        }
    }

    private static readonly UndoRedraw _undoRedraw = new(document => _ = RedrawAsync(document));

    private static MainThreadQueue OnThisThread(Dispatcher autoCadThread) => new(
        action => autoCadThread.BeginInvoke(DispatcherPriority.Normal, action),
        IsQuiet,
        TimeSpan.FromMilliseconds(100));

    // No command is running, and no dialog holds AutoCAD (a dialog turns off the main
    // window while it is open).
    private static bool IsQuiet() =>
        Application.IsQuiescent && IsWindowEnabled(Application.MainWindow.Handle);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool IsWindowEnabled(IntPtr window);

    private static MainThreadQueue? _autoCad;

    private static readonly TimeSpan BusyTimeout = TimeSpan.FromSeconds(30);

    // No file is touched after the first, so that the answer at the second is the whole truth. The
    // window waits longer than that and its own second to connect (RENAME_WAIT in main.rs).
    private static readonly TimeSpan RenameStartsWithin = TimeSpan.FromSeconds(1.5);
    private static readonly TimeSpan RenameTimeout = TimeSpan.FromSeconds(2.5);
    private static readonly TimeSpan RedrawTimeout = TimeSpan.FromSeconds(5);
}

// The ribbon button. It goes through AutoCAD's command engine (SendStringToExecute),
// the same as typing HATCHMANAGER: a [CommandMethod] that AutoCAD dispatches gets its
// document lock, while a direct call from the ribbon's click handler would run with
// no lock and fail on the first database transaction.
internal sealed class OpenHatchManagerRibbonCommand : ICommand
{
    // The button is always enabled, so the change event never fires. The no-op
    // accessors keep the compiler from warning that the event is unused.
    public event EventHandler? CanExecuteChanged { add { } remove { } }

    public bool CanExecute(object? parameter) => true;

    public void Execute(object? parameter)
    {
        var doc = Application.DocumentManager.MdiActiveDocument;
        doc?.SendStringToExecute("HATCHMANAGER ", true, false, false);
    }
}
