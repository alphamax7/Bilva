# Start Bilva: the wallpaper host behind the desktop icons and the glass shell
# over the windows. Ctrl+C stops both. Run from the repository root:
#   .\scripts\run.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$wallpaper = Join-Path $root "bilva-wallpaper\target\release\bilva-wallpaper.exe"
$shell = Join-Path $root "bilva-shell\target\release\bilva-shell.exe"

if (-not (Test-Path $wallpaper)) {
    Write-Host "building bilva-wallpaper (release)..."
    Push-Location (Join-Path $root "bilva-wallpaper"); cargo build --release --bin bilva-wallpaper; Pop-Location
}
if (-not (Test-Path $shell)) {
    Write-Host "building bilva-shell (release)..."
    Push-Location (Join-Path $root "bilva-shell"); cargo build --release; Pop-Location
}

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
