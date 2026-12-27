# Plays steps in the window's picture test, and puts the pictures on one sheet. See README.md.
param(
    [Parameter(Mandatory = $true)][string]$Out,
    [int]$Columns = 5,
    [Parameter(Mandatory = $true)][string[]]$Steps,
    [string]$Target
)

$ErrorActionPreference = 'Stop'
$Root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
if ($Columns -lt 1) { throw '-Columns must be at least 1.' }
$OutputPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
$TargetPath = if ($Target) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Target) } else { Join-Path $Root 'rust/target' }
$WorkPath = Join-Path $TargetPath 'look-pictures'
New-Item -ItemType Directory -Force -Path $WorkPath, $TargetPath | Out-Null
Remove-Item -LiteralPath $WorkPath -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $WorkPath | Out-Null

$Cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $Cargo) { throw 'Cargo was not found on PATH.' }
$Python = Get-Command python -ErrorAction SilentlyContinue
if (-not $Python) { throw 'Python was not found on PATH.' }

$Pictures = [System.Collections.Generic.List[object]]::new()
$Index = 0
foreach ($LookSteps in $Steps) {
    $Index++
    $RunPath = Join-Path $WorkPath "run-$Index"
    New-Item -ItemType Directory -Force -Path $RunPath | Out-Null
    $env:LOOK = $LookSteps
    $env:LOOK_OUT = $RunPath
    if (-not $env:LOOK_SIZE) { $env:LOOK_SIZE = '1280,760' }
    $env:CARGO_TARGET_DIR = $TargetPath
    Push-Location $Root
    try {
        & $Cargo.Source test --manifest-path rust/Cargo.toml --offline -j 2 -p hatch_manager_ui look::pictures
        if ($LASTEXITCODE -ne 0) { throw "Picture test failed for Steps entry $Index (exit $LASTEXITCODE)." }
    } finally {
        Pop-Location
    }
    $BinaryFiles = @(Get-ChildItem -LiteralPath $RunPath -Filter '*.bin' -File)
    if ($BinaryFiles.Count -eq 0) { throw "Picture test produced no picture for Steps entry $Index." }
    foreach ($Binary in $BinaryFiles) {
        $Png = [System.IO.Path]::ChangeExtension($Binary.FullName, '.png')
        & $Python.Source (Join-Path $PSScriptRoot 'raster.py') $Binary.FullName --out $Png
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $Png)) {
            throw "Could not rasterize picture '$($Binary.Name)'."
        }
        $Pictures.Add([pscustomobject]@{ Name = $Binary.BaseName; Path = $Png })
    }
}

$SheetScript = Join-Path $WorkPath 'sheet.py'
@'
from pathlib import Path
import sys
from PIL import Image, ImageDraw, ImageFont

output = Path(sys.argv[1])
columns = int(sys.argv[2])
items = [Path(value) for value in sys.argv[3:]]
cell_width, cell_height, label_height = 500, 510, 30
rows = (len(items) + columns - 1) // columns
sheet = Image.new("RGB", (columns * cell_width, rows * cell_height), "#202830")
draw = ImageDraw.Draw(sheet)
try:
    font = ImageFont.truetype("segoeui.ttf", 18)
except OSError:
    font = ImageFont.load_default()
for index, path in enumerate(items):
    x, y = (index % columns) * cell_width, (index // columns) * cell_height
    image = Image.open(path).convert("RGB")
    image.thumbnail((cell_width - 8, cell_height - label_height - 8))
    sheet.paste(image, (x + (cell_width - image.width) // 2, y + label_height))
    draw.text((x + 8, y + 6), path.stem, font=font, fill="white")
sheet.save(output)
'@ | Set-Content -LiteralPath $SheetScript -Encoding utf8

$Arguments = @($OutputPath, $Columns) + @($Pictures | ForEach-Object { $_.Path })
& $Python.Source $SheetScript @Arguments
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $OutputPath)) {
    throw "Could not create picture sheet '$OutputPath'."
}
Write-Output "Created $OutputPath with $($Pictures.Count) pictures."
