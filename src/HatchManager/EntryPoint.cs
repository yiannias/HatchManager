using System.Diagnostics;
using System.Windows.Threading;
using Autodesk.AutoCAD.Runtime;
using HatchManager.Core;

[assembly: ExtensionApplication(typeof(HatchManager.EntryPoint))]

namespace HatchManager;

public class EntryPoint : IExtensionApplication
{
    // Puts our item in the menu and our button in the ribbon. Both are done again a little after
    // the start, for a plug-in that loads later, and after a change of workspace, which builds
    // the ribbon anew.
    private DispatcherTimer? _toolkitTimer;
    private int _turn;
    private int _ribbonTurns;
    private bool _menuSettled;
    private const int SettleTurn = 5;
    // Some workspaces have no Add-ins tab. It may still come later, so after five minutes the
    // ribbon is looked for less often.
    private const int PatientTurns = 300;
    private static readonly TimeSpan Often = TimeSpan.FromSeconds(1);
    private static readonly TimeSpan Seldom = TimeSpan.FromSeconds(30);

    public void Initialize()
    {
#if TEST_PACK
        InitializeTestBuild();
    }

    // No support path, menu, or ribbon: a test build changes nothing that lasts. The HATCHMANAGER
    // command starts the rest, and refuses when there is no test folder.
    private static void InitializeTestBuild()
    {
        try
        {
            var assembly = typeof(EntryPoint).Assembly;
            HatchManagerHost.Place = TestPlace.Read(System.IO.Path.GetDirectoryName(assembly.Location)!);
            SetUpKit();
            PatternLibrary.UseTestFolder(HatchManagerHost.Place);
            HatchManagerHost.Start();
            System.IO.Directory.CreateDirectory(HatchManagerHost.Place.Window);
            System.IO.Directory.CreateDirectory(System.IO.Path.GetDirectoryName(HatchManagerHost.Place.LoadedMark)!);
            System.IO.File.WriteAllText(HatchManagerHost.Place.LoadedMark,
                System.Diagnostics.FileVersionInfo.GetVersionInfo(assembly.Location).ProductVersion + "\r\n");
        }
        catch (System.Exception ex)
        {
            HatchManagerHost.Refusal = ex.Message;
            Autodesk.AutoCAD.ApplicationServices.Application.DocumentManager.MdiActiveDocument?.Editor.WriteMessage($"\n{ex.Message}\n");
        }
    }
#else
        SetUpKit();

        // Never throws; a failure is logged and loading continues.
        PatternLibrary.EnsureOnSupportPath();

        HatchManagerHost.SetupMenu();
        _toolkitTimer = new DispatcherTimer { Interval = Often };
        _toolkitTimer.Tick += OnToolkitTimer;
        _toolkitTimer.Start();
        Autodesk.AutoCAD.ApplicationServices.Application.SystemVariableChanged += OnVariableChanged;

        try
        {
            HatchManagerHost.Start();
        }
        catch (System.Exception ex)
        {
            Debug.WriteLine($"Failed to start the HatchManager pipe: {ex.Message}");
        }

        Debug.WriteLine("HatchManager loaded.");
    }
#endif

    private static void SetUpKit()
    {
        AcadBridge.BridgeServer.PipeName = Protocol.PipeName;
        AcadBridge.BridgeServer.ProductName = "HatchManager";
        AcadBridge.BridgeServer.Logger = message => Debug.WriteLine($"HatchManager: {message}");
        AcadBridge.UiLauncher.ExecutableName = "hatch_manager_ui.exe";
    }

    // Neither call throws. The menu does not wait for the ribbon: people without a ribbon need it
    // most. It is not set up again once it has settled, so that someone may take it off.
    private void OnToolkitTimer(object? sender, EventArgs e)
    {
        _turn++;
        if (_turn == 1) HatchManagerHost.SetupMenu();
        if (_turn >= SettleTurn && !_menuSettled) _menuSettled = HatchManagerHost.SetupMenu();
        if (_ribbonTurns < SettleTurn && HatchManagerHost.SetupRibbon()) _ribbonTurns++;
        if (_toolkitTimer is null) return;
        if (_menuSettled && _ribbonTurns >= SettleTurn) _toolkitTimer.Stop();
        else if (_turn == PatientTurns) _toolkitTimer.Interval = Seldom;
    }

    private void OnVariableChanged(object sender, Autodesk.AutoCAD.ApplicationServices.SystemVariableChangedEventArgs e)
    {
        if (!string.Equals(e.Name, "WSCURRENT", StringComparison.OrdinalIgnoreCase)) return;
        _turn = 0;
        _ribbonTurns = 0;
        _menuSettled = false;
        if (_toolkitTimer is null) return;
        _toolkitTimer.Interval = Often;
        _toolkitTimer.Start();
    }

    public void Terminate()
    {
        try
        {
            HatchManagerHost.Stop();
            Autodesk.AutoCAD.ApplicationServices.Application.SystemVariableChanged -= OnVariableChanged;
        }
        catch { }

        _toolkitTimer?.Stop();
        _toolkitTimer = null;
    }
}
