# Runs the installer's own rules without installing anything, and without a window.
param([string]$Out = "$env:TEMP\hatchmanager-installer-tests")
$ErrorActionPreference = 'Stop'
$iscc = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" | Where-Object { Test-Path $_ } | Select-Object -First 1
$env:HM_OUT = (New-Item -ItemType Directory -Force $Out).FullName
& $iscc /Qp "$PSScriptRoot\InstallerTests.iss"
if ($LASTEXITCODE) { throw "Inno Setup stopped with $LASTEXITCODE" }
$result = Join-Path $env:HM_OUT 'result.txt'
Remove-Item $result -ErrorAction SilentlyContinue
$run = Start-Process "$env:HM_OUT\installer-tests.exe" -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', "/RESULT=`"$result`"" -PassThru -WindowStyle Hidden
if (-not $run.WaitForExit(30000)) { $run.Kill(); throw 'the tests did not end' }
if (-not (Test-Path $result)) { throw 'no result' }
$lines = Get-Content $result
$lines
if ($lines -match '^FAIL') { exit 1 }
