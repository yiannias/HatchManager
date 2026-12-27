<#
.SYNOPSIS
  Makes HatchManager's installer from a finished bundle. It installs nothing.
.EXAMPLE
  ./scripts/make-installer.ps1 -Bundle D:\build\HatchManager.bundle -Version 0.2.0 -Out D:\build
#>
param([Parameter(Mandatory)][string]$Bundle, [Parameter(Mandatory)][string]$Version, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$packageFile = Join-Path $Bundle 'PackageContents.xml'
if (-not (Test-Path -LiteralPath $packageFile -PathType Leaf)) { throw "missing PackageContents.xml in $Bundle" }
try {
    [xml]$package = Get-Content -LiteralPath $packageFile -Raw
    $bundleVersion = $package.DocumentElement.GetAttribute('AppVersion')
} catch {
    throw "could not read AppVersion from $packageFile"
}
if ([string]::IsNullOrWhiteSpace($bundleVersion)) { throw "PackageContents.xml has no AppVersion: $packageFile" }
if ($Version -cne $bundleVersion) { throw "-Version $Version does not match PackageContents.xml AppVersion $bundleVersion" }
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is not installed.' }
foreach ($era in 'R24', 'R25', 'R26') {
    foreach ($file in 'HatchManager.dll', 'hatch_manager_ui.exe') {
        if (-not (Test-Path (Join-Path $Bundle "Contents\$era\$file"))) { throw "missing Contents\$era\$file in $Bundle" }
    }
}
if (-not (Test-Path (Join-Path $Bundle 'Contents\Library\*.pat'))) { throw "missing the hatch library in $Bundle" }
$env:HM_BUNDLE = (Resolve-Path $Bundle).Path
$env:HM_VERSION = $Version
$env:HM_OUT = (New-Item -ItemType Directory -Force $Out).FullName
& $iscc /Qp (Join-Path $PSScriptRoot '..\installer\HatchManager.iss')
if ($LASTEXITCODE) { throw "Inno Setup stopped with $LASTEXITCODE" }
Get-ChildItem $env:HM_OUT -Filter "HatchManager_$($Version.Replace('/', '-')).exe" | ForEach-Object FullName
