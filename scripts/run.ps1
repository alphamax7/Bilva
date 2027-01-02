# Start Bilva: the glass shell with the wallpaper behind the desktop icons.
# By default it is one process - the shell hosts the wallpaper on its own
# device (one event loop, one adapter). Run from the repository root:
#   .\scripts\run.ps1
#   .\scripts\run.ps1 -Separate   two processes: bilva-wallpaper and the shell
#   .\scripts\run.ps1 -Trace      milestone trace lines ([trace] ...) in the log
#   .\scripts\run.ps1 -Static     no wallpaper host at all: the shell over the
#                                  static desktop wallpaper (image.webp)
param([switch]$Separate, [switch]$Trace, [switch]$Static)
if ($Trace) {
    $env:BILVA_TRACE = "1"
} else {
    # an old BILVA_TRACE in this shell would flood the log with [trace] lines
    Remove-Item Env:BILVA_TRACE -ErrorAction SilentlyContinue
}
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

# the build stamp: bumped on every run, printed first by both processes
$buildFile = Join-Path $root "BUILD"
$build = 0
if (Test-Path $buildFile) {
    $raw = (Get-Content $buildFile -Raw).Trim()
    if ($raw -match '^\d+$') { $build = [int]$raw }
}
$build = $build + 1
Set-Content -Path $buildFile -Value $build -NoNewline
Write-Host "bilva build $build"
$env:BILVA_BUILD = "$build"

$wallpaper = Join-Path $root "bilva-wallpaper\target\release\bilva-wallpaper.exe"
$shell = Join-Path $root "bilva-shell\target\release\bilva-shell.exe"

# always build: cargo is incremental (seconds when nothing changed), and an
# existing exe from an older commit is a stale binary; that trap has bitten
Write-Host "building bilva-shell (release)..."
Push-Location (Join-Path $root "bilva-shell"); cargo build --release; $code = $LASTEXITCODE; Pop-Location
if ($code -ne 0) { Write-Host "bilva-shell build failed"; exit $code }
if ($Separate) {
    Write-Host "building bilva-wallpaper (release)..."
    Push-Location (Join-Path $root "bilva-wallpaper"); cargo build --release --bin bilva-wallpaper; $code = $LASTEXITCODE; Pop-Location
    if ($code -ne 0) { Write-Host "bilva-wallpaper build failed"; exit $code }
}

if ($Static) {
    # no wallpaper host: the shell draws over the desktop's own wallpaper
    $env:BILVA_WALLPAPER_IN_SHELL = "0"
    Write-Host "starting the glass shell over the static wallpaper (Ctrl+C to stop)..."
    & $shell
    exit $LASTEXITCODE
}

if (-not $Separate) {
    # the wallpaper renders inside the shell process, on the shell's device
    $env:BILVA_WALLPAPER_IN_SHELL = "1"
    Write-Host "starting the glass shell with the wallpaper in-process (Ctrl+C to stop)..."
    & $shell
    exit $LASTEXITCODE
}

$env:BILVA_WALLPAPER_IN_SHELL = "0"
Write-Host "starting the wallpaper host..."
$host_ = Start-Process -FilePath $wallpaper -WorkingDirectory (Split-Path $wallpaper) -PassThru
Start-Sleep -Milliseconds 800

Write-Host "starting the glass shell (Ctrl+C to stop both)..."
try {
    & $shell
} finally {
    if ($host_ -and -not $host_.HasExited) {
        Write-Host "stopping the wallpaper host..."
        Stop-Process -Id $host_.Id -Force
    }
}
