using System.Threading;

namespace AcadBridge;

// Settles, once, whether queued work runs or is given up. The pipe gives up after a wait,
// and AutoCAD may start the work at the same moment, so only one of the two can win.
public sealed class WorkTicket
{
    private const int Waiting = 0, Started = 1, Abandoned = 2;
    private int _state = Waiting;

    // AutoCAD is about to run the work. False when the pipe already gave up.
    public bool TryStart() => Interlocked.CompareExchange(ref _state, Started, Waiting) == Waiting;

    // The pipe stops waiting. False when the work has started, so it may still finish.
    public bool TryAbandon() => Interlocked.CompareExchange(ref _state, Abandoned, Waiting) == Waiting;

    // The work never ran, and never will.
    public const string BusyMessage =
        "AutoCAD is busy (a command or dialog is open). Finish it and try again.";

    // The work is running. It must not be called a failure, because it may yet succeed.
    public const string StillWorkingMessage =
        "AutoCAD is still working on this, and may still finish. Look at the drawing before you try again.";
}
