<#
.SYNOPSIS
  Builds HatchManager end to end: AcadBridgeKit source, the Rust window, and the AutoCAD plug-in for each era.

.DESCRIPTION
  AcadBridgeKit's UiLauncher looks for hatch_manager_ui.exe first in the plug-in DLL's own
  folder (csharp/AcadBridge/UiLauncher.cs, FindUiExecutable), then in the folders above it.
  So the exe is copied beside each target's DLL in src\HatchManager\bin\Release\<tfm>\.

.EXAMPLE
  ./build.ps1
#>
$ErrorActionPreference = 'Stop'
$Root = $PSScriptRoot
$Tfms = @('net48', 'net8.0-windows', 'net10.0-windows')

& (Join-Path $Root 'scripts\fetch-acadbridgekit.ps1')
if ($LASTEXITCODE -ne 0) { throw 'fetch-acadbridgekit.ps1 failed' }

Push-Location (Join-Path $Root 'rust')
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed' }
} finally {
    Pop-Location
}
$Exe = Join-Path $Root 'rust\target\release\hatch_manager_ui.exe'
if (-not (Test-Path $Exe)) { throw "missing $Exe after cargo build" }

dotnet build (Join-Path $Root 'src\HatchManager\HatchManager.csproj') -c Release
if ($LASTEXITCODE -ne 0) { throw 'dotnet build failed' }

$Dlls = foreach ($Tfm in $Tfms) {
    $OutDir = Join-Path $Root "src\HatchManager\bin\Release\$Tfm"
    Copy-Item $Exe $OutDir -Force
    $Dll = Join-Path $OutDir 'HatchManager.dll'
    if (-not (Test-Path $Dll)) { throw "missing $Dll" }
    [pscustomobject]@{ Target = $Tfm; Folder = $OutDir; Dll = $Dll; Exe = (Join-Path $OutDir 'hatch_manager_ui.exe') }
}

Write-Host ''
Write-Host 'Build complete. NETLOAD one of these DLLs:'
foreach ($Item in $Dlls) {
    Write-Host ("  {0,-16} {1}" -f $Item.Target, $Item.Dll)
}
