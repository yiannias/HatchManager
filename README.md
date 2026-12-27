# HatchManager

AutoCAD plug-in for hatch patterns. Type `HATCHMANAGER` (or use the ribbon button or menu item) to open a window that lists the hatch patterns in the active drawing with their counts. Edit a custom pattern in the shared hatch editor and Apply it to every hatch that uses it. The window also shows the hatch library that ships with it, 272 patterns in folders. Save a copy of one to change it.

Status: version 0.5.5 was checked in AutoCAD 2027.

## Supported AutoCAD versions

| AutoCAD release | DLL folder |
|---|---|
| 2021–2024 | `net48` |
| 2025–2026 | `net8.0-windows` |
| 2027 | `net10.0-windows` |

## How it fits together

- `rust/crates/hatch_manager_protocol`: the pipe messages shared by both sides.
- `rust/crates/hatch_manager_ui`: the window (egui), built on `SpatialHatchKit`'s `ui` feature.
- `src/HatchManager`: the AutoCAD plug-in (C#), built on `AcadBridgeKit`.

The window is owned by AutoCAD's main window and talks to the plug-in over a named pipe (`HatchManager_IPC`).

## Build

Needs Rust (stable), the .NET 8 and .NET 10 SDKs, and git access: cargo fetches the Rust kits, and `scripts\fetch-acadbridgekit.ps1` clones AcadBridgeKit (or uses a sibling checkout `..\AcadBridgeKit`).

```powershell
./build.ps1
```

`build.ps1` builds the Rust window, builds the plug-in for all three targets, and copies `hatch_manager_ui.exe` beside each DLL in `src\HatchManager\bin\Release\<target>\`. AutoCAD's `UiLauncher` looks there first. It prints the three DLL paths at the end.

Tests (run `./build.ps1` once first, or `scripts\fetch-acadbridgekit.ps1`): `cd rust; cargo test` and `dotnet test tests\HatchManager.Tests`.

## Try It in AutoCAD

`NETLOAD` a DLL that `build.ps1` printed, on a throwaway drawing.

## License

MIT. See [LICENSE](LICENSE).
