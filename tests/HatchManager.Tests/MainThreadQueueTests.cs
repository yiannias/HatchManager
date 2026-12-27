#nullable enable

using System.Collections.Concurrent;
using AcadBridge;
using HatchManager.Core;
using Xunit;

namespace HatchManager.Tests;

// The queue that hands the pipe's requests to AutoCAD's thread, run with a stand-in thread.
public class MainThreadQueueTests
{
    private static readonly TimeSpan Long = TimeSpan.FromSeconds(20);
    private static readonly TimeSpan Short = TimeSpan.FromMilliseconds(150);

    // One thread that runs what is posted to it, in order.
    private sealed class HostThread : IDisposable
    {
        private readonly BlockingCollection<Action> _posted = new();
        private readonly Thread _thread;
        public int Id => _thread.ManagedThreadId;

        public HostThread()
        {
            _thread = new Thread(() =>
            {
                foreach (var action in _posted.GetConsumingEnumerable()) action();
            }) { IsBackground = true };
            _thread.Start();
        }

        public void Post(Action action) => _posted.Add(action);
        public void Dispose() => _posted.CompleteAdding();
    }

    private static MainThreadQueue Queue(Action<Action> post, Func<bool>? isQuiet = null) =>
        new(post, isQuiet ?? (() => true), TimeSpan.FromMilliseconds(5));

    // The window asks for the drawing and then its patterns, one right after the other. The
    // second one went missing in AutoCAD on December 23, 2026.
    [Fact]
    public async Task Requests_sent_back_to_back_are_all_answered_on_the_host_thread()
    {
        using var host = new HostThread();
        var queue = Queue(host.Post);
        for (int i = 0; i < 200; i++)
        {
            Assert.Equal(host.Id, await queue.RunAsync(() => Environment.CurrentManagedThreadId, Long));
            Assert.Equal(i, await queue.RunAsync(() => i, Long));
        }
    }

    [Fact]
    public async Task Work_waits_until_the_host_is_quiet_and_then_runs_once()
    {
        using var host = new HostThread();
        int looks = 0, runs = 0;
        var queue = Queue(host.Post, () => ++looks > 3);
        Assert.Equal(1, await queue.RunAsync(() => ++runs, Long));
        Assert.Equal(4, looks);
        Assert.Equal(1, runs);
    }

    [Fact]
    public async Task A_busy_host_is_reported_and_the_work_never_runs()
    {
        using var host = new HostThread();
        bool quiet = false, ran = false;
        var queue = Queue(host.Post, () => quiet);
        var error = await Assert.ThrowsAsync<TimeoutException>(() => queue.RunAsync(() => ran = true, Short));
        Assert.Equal(WorkTicket.BusyMessage, error.Message);

        quiet = true;
        Assert.Equal(1, await queue.RunAsync(() => 1, Long)); // the next request still works
        Assert.False(ran);
    }

    // The host holds what was posted, as it does while a dialog blocks its thread.
    [Fact]
    public async Task Work_given_up_before_its_turn_does_not_run_late()
    {
        var held = new ConcurrentQueue<Action>();
        bool ran = false;
        var queue = Queue(held.Enqueue);
        var error = await Assert.ThrowsAsync<TimeoutException>(() => queue.RunAsync(() => ran = true, Short));
        Assert.Equal(WorkTicket.BusyMessage, error.Message);
        while (held.TryDequeue(out var action)) action();
        Assert.False(ran);
    }

    [Fact]
    public async Task Slow_work_is_called_unfinished_and_the_next_waits_for_it()
    {
        using var finish = new ManualResetEventSlim();
        // Each piece gets its own thread. AutoCAD's thread can also take a second piece in the
        // middle of the first, so only the queue may keep them apart.
        var queue = Queue(action => new Thread(() => action()) { IsBackground = true }.Start());
        var slow = queue.RunAsync(() => { finish.Wait(); return 1; }, TimeSpan.FromSeconds(1));
        Assert.Equal(WorkTicket.StillWorkingMessage, (await Assert.ThrowsAsync<TimeoutException>(() => slow)).Message);

        Assert.Equal(WorkTicket.BusyMessage,
            (await Assert.ThrowsAsync<TimeoutException>(() => queue.RunAsync(() => 2, Short))).Message);

        finish.Set();
        Assert.Equal(3, await queue.RunAsync(() => 3, Long));
    }

    [Fact]
    public async Task Only_one_piece_of_work_runs_at_a_time()
    {
        int now = 0, most = 0;
        // Each piece gets its own thread, so only the queue keeps them apart.
        var queue = Queue(action => new Thread(() => action()) { IsBackground = true }.Start());
        await Task.WhenAll(Enumerable.Range(0, 20).Select(_ => queue.RunAsync(() =>
        {
            most = Math.Max(most, Interlocked.Increment(ref now));
            Thread.Sleep(5);
            return Interlocked.Decrement(ref now);
        }, Long)));
        Assert.Equal(1, most);
    }

    [Fact]
    public async Task What_the_work_throws_reaches_the_caller_and_the_queue_goes_on()
    {
        using var host = new HostThread();
        var queue = Queue(host.Post);
        var error = await Assert.ThrowsAsync<InvalidOperationException>(
            () => queue.RunAsync<int>(() => throw new InvalidOperationException("eLockViolation"), Long));
        Assert.Equal("eLockViolation", error.Message);
        Assert.Equal(1, await queue.RunAsync(() => 1, Long));
    }

    // A WPF dispatcher on its own thread, as the plug-in uses AutoCAD's.
    [Fact]
    public async Task It_works_with_a_real_dispatcher()
    {
        System.Windows.Threading.Dispatcher? dispatcher = null;
        using var ready = new ManualResetEventSlim();
        var thread = new Thread(() =>
        {
            dispatcher = System.Windows.Threading.Dispatcher.CurrentDispatcher;
            ready.Set();
            System.Windows.Threading.Dispatcher.Run();
        }) { IsBackground = true };
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        ready.Wait();
        var queue = Queue(action =>
            dispatcher!.BeginInvoke(System.Windows.Threading.DispatcherPriority.Normal, action));
        for (int i = 0; i < 100; i++)
            Assert.Equal(thread.ManagedThreadId, await queue.RunAsync(() => Environment.CurrentManagedThreadId, Long));
        dispatcher!.InvokeShutdown();
    }

    [Theory]
    [InlineData(1, 25.4)]
    [InlineData(21, 1200000.0 / 3937.0)]
    [InlineData(9, 0.0254)]
    [InlineData(6, 1000.0)]
    public void The_active_drawing_is_answered_from_what_was_published(int insunits, double mm)
    {
        var units = DrawingUnits.From(insunits, 0);
        Assert.Equal(units, DrawingUnits.FromText(DrawingUnits.ToText(units)));
        Assert.Equal(mm, units.MmPerUnit);
        Assert.Equal(
            Protocol.ActiveDrawing(new DrawingInfo("doc-1", "A.dwg", units.DisplayUnit, units.MmPerUnit)),
            Protocol.ActiveDrawingFrom(new ActiveDrawingState("doc-1", "A.dwg", DrawingUnits.ToText(units), 7)));
    }

    // AutoCAD's own number for a color has blue first.
    [Theory]
    [InlineData(0x302821u, "#212830")]
    [InlineData(0u, "#000000")]
    [InlineData(0xFFFFFFu, "#FFFFFF")]
    [InlineData(0x80000005u, null)]
    public void The_model_background_goes_along_with_the_units(uint ole, string? color)
    {
        Assert.Equal(color, ModelBackground.FromOleColor(ole));
        var units = DrawingUnits.From(1, 0);
        foreach (var cursor in new[] { null, new CursorLook(24, 5, color, true), new CursorLook(100, 0, null) })
        {
            foreach (var selection in new SelectionLook?[]
                     {
                         null,
                         new SelectionLook("#112233", "#445566", 25),
                         new SelectionLook(null, "#445566", 0),
                         new SelectionLook("#112233", "#445566", 200),
                     })
            {
                var look = new ModelLook(color, cursor, selection,
                    selection is null ? null : new TitleLook("#222933", "#454F61"));
                var text = DrawingUnits.WithLook(DrawingUnits.ToText(units), look);
                Assert.Equal(units, DrawingUnits.FromText(text));
                Assert.Equal(look, DrawingUnits.LookOf(text));
                Assert.Equal(
                    Protocol.ActiveDrawing(new DrawingInfo("doc-1", "A.dwg", units.DisplayUnit, units.MmPerUnit, look)),
                    Protocol.ActiveDrawingFrom(new ActiveDrawingState("doc-1", "A.dwg", text, 7)));
            }
        }
        var oldText = $"{DrawingUnits.ToText(units)}|{color}|24|5|#7FFFBF";
        Assert.Equal(units, DrawingUnits.FromText(oldText));
        Assert.Equal(new ModelLook(color, new CursorLook(24, 5, "#7FFFBF"), null), DrawingUnits.LookOf(oldText));
    }

    [Fact]
    public void No_drawing_and_unknown_units_are_told_apart()
    {
        Assert.Equal(Protocol.ActiveDrawing(null), Protocol.ActiveDrawingFrom(null));
        Assert.Contains("\"Error\"", Protocol.ActiveDrawingFrom(new ActiveDrawingState("doc-1", "A.dwg", "", 7)));
    }
}
