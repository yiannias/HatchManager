using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;

namespace AcadBridge;

// Runs work on AutoCAD's own thread for a caller on another thread (the pipe), one piece
// at a time, and answers only when that piece has completely finished.
//
// It does not use ExecuteInCommandContextAsync. That call is for AutoCAD's own thread, and
// from the pipe thread a second call made just after the first could be lost: it never ran,
// and never failed. Here a piece of work waits until AutoCAD is quiet, asks again while it
// is not, and gives up after a set time.
//
// No AutoCAD types and no product wording, so tests can run it with stand-ins, and it can
// move to a shared kit as it is.
//   post:    queues an action on AutoCAD's thread, and returns at once.
//   isQuiet: whether AutoCAD can take work now. Called on AutoCAD's thread only.
public sealed class MainThreadQueue(Action<Action> post, Func<bool> isQuiet, TimeSpan retryEvery)
{
    private readonly SemaphoreSlim _oneAtATime = new(1, 1);

    // Runs the work and returns its result, or throws what it threw. Throws
    // TimeoutException when the time is up: with BusyMessage when the work never ran and
    // never will, and with StillWorkingMessage when it is running and may yet finish.
    public async Task<T> RunAsync<T>(Func<T> work, TimeSpan timeout)
    {
        var clock = Stopwatch.StartNew();
        TimeSpan Left() => clock.Elapsed < timeout ? timeout - clock.Elapsed : TimeSpan.Zero;

        if (!await _oneAtATime.WaitAsync(timeout).ConfigureAwait(false))
            throw new TimeoutException(WorkTicket.BusyMessage);

        Task? stillRunning = null;
        try
        {
            while (true)
            {
                var ticket = new WorkTicket();
                var attempt = new TaskCompletionSource<(bool Ran, T Result)>(
                    TaskCreationOptions.RunContinuationsAsynchronously);
                post(() =>
                {
                    try
                    {
                        // The quiet check comes first, so a turn that only looked is never
                        // reported as work that may still finish.
                        if (!isQuiet() || !ticket.TryStart()) attempt.TrySetResult((false, default!));
                        else attempt.TrySetResult((true, work()));
                    }
                    catch (Exception ex)
                    {
                        attempt.TrySetException(ex);
                    }
                });

                if (!await FinishedWithinAsync(attempt.Task, Left()).ConfigureAwait(false)
                    && !ticket.TryAbandon())
                {
                    // The next piece must wait for this one, however long it takes.
                    stillRunning = attempt.Task;
                    throw new TimeoutException(WorkTicket.StillWorkingMessage);
                }

                if (attempt.Task.IsCompleted)
                {
                    var (ran, result) = await attempt.Task.ConfigureAwait(false);
                    if (ran) return result;
                }
                if (Left() == TimeSpan.Zero) throw new TimeoutException(WorkTicket.BusyMessage);
                await Task.Delay(Left() < retryEvery ? Left() : retryEvery).ConfigureAwait(false);
            }
        }
        finally
        {
            if (stillRunning is null) _oneAtATime.Release();
            else
                _ = stillRunning.ContinueWith(done =>
                {
                    _ = done.Exception; // seen, so it is not raised later as unobserved
                    _oneAtATime.Release();
                }, TaskScheduler.Default);
        }
    }

    private static async Task<bool> FinishedWithinAsync(Task task, TimeSpan time)
    {
        using var stop = new CancellationTokenSource();
        var first = await Task.WhenAny(task, Task.Delay(time, stop.Token)).ConfigureAwait(false);
        stop.Cancel();
        return first == task;
    }
}
