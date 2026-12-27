<#
.SYNOPSIS
  Puts a finished build into HatchManager.bundle, the folder AutoCAD loads by itself.
  It installs nothing: it only writes to -Out.
.EXAMPLE
  ./scripts/make-bundle.ps1 -Build D:\build\plugin -Out D:\build
#>
param([Parameter(Mandatory)][string]$Build, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$installer = Join-Path $PSScriptRoot '..\installer'
$bundle = Join-Path $Out 'HatchManager.bundle'
if (Test-Path $bundle) { throw "$bundle is already there" }
foreach ($era in @{ 'net48' = 'R24'; 'net8.0-windows' = 'R25'; 'net10.0-windows' = 'R26' }.GetEnumerator()) {
    $from = Join-Path $Build $era.Key
    foreach ($file in 'HatchManager.dll', 'hatch_manager_ui.exe') {
        if (-not (Test-Path (Join-Path $from $file))) { throw "missing $file in $from" }
    }
    $to = New-Item -ItemType Directory -Force (Join-Path $bundle "Contents\$($era.Value)")
    Copy-Item (Join-Path $from '*') $to -Recurse
}
# The hatch library: its patterns and its notes, in one folder that AutoCAD searches.
$library = Join-Path $PSScriptRoot '..\library'
$to = New-Item -ItemType Directory -Force (Join-Path $bundle 'Contents\Library')
Copy-Item (Join-Path $library 'patterns\*.pat'), (Join-Path $library 'Hatch Library Notes.txt'), (Join-Path $library 'index.json') $to
Copy-Item (Join-Path $installer 'PackageContents.xml'), (Join-Path $installer 'RemoveHatchManager.lsp') $bundle
[xml]$package = Get-Content (Join-Path $bundle 'PackageContents.xml')
foreach ($entry in $package.ApplicationPackage.Components.ComponentEntry) {
    if (-not (Test-Path (Join-Path $bundle $entry.ModuleName))) { throw "missing $($entry.ModuleName)" }
}
"Made $bundle"
