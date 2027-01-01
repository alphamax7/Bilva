# Build the Bilva release binaries and pack them into a zip with a SHA-256.
# Run from the repository root in PowerShell:
#   .\scripts\release.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

Write-Host "building bilva-wallpaper (release)..."
Push-Location bilva-wallpaper
cargo build --release --bin bilva-wallpaper
Pop-Location

Write-Host "building bilva-shell (release)..."
Push-Location bilva-shell
cargo build --release
Pop-Location

$dist = Join-Path $root "dist"
if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory -Path $dist | Out-Null

Copy-Item "bilva-wallpaper\target\release\bilva-wallpaper.exe" $dist
Copy-Item "bilva-shell\target\release\bilva-shell.exe" $dist
Copy-Item "README.md" $dist
Copy-Item "LICENSE" $dist
Copy-Item "NOTICE" $dist
Copy-Item "bilva.toml.example" $dist
Copy-Item "scripts\run.ps1" $dist
Copy-Item "BUILD" $dist

$zip = Join-Path $root "bilva-release.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path "$dist\*" -DestinationPath $zip

$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
Write-Host ""
Write-Host "built $zip"
Write-Host "SHA-256 $hash"
Write-Host "publish that hash next to the zip on the release page (DISTRIBUTION.md)"
