# Run the whole check locally: format, clippy, tests for every crate.
#   .\scripts\check.ps1
# Stops at the first failure — PowerShell does not do that on a native
# command's exit code by itself, so every cargo call is checked here.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

function Invoke-CrateCheck {
    param([string]$Name, [string]$Dir)
    Write-Host "== ${Name}: fmt, clippy, tests"
    Push-Location (Join-Path $root $Dir)
    cargo fmt --all -- --check
    $code = $LASTEXITCODE
    if ($code -eq 0) { cargo clippy --all-targets -- -D warnings; $code = $LASTEXITCODE }
    if ($code -eq 0) { cargo test; $code = $LASTEXITCODE }
    Pop-Location
    if ($code -ne 0) {
        Write-Host "FAILED: $Name (cargo exited $code) - see the output above"
        exit 1
    }
}

Invoke-CrateCheck "root crate" "."
Invoke-CrateCheck "bilva-glass (needs a GPU)" "bilva-glass"
Invoke-CrateCheck "bilva-shell (Windows)" "bilva-shell"
Invoke-CrateCheck "bilva-wallpaper (needs a GPU)" "bilva-wallpaper"

Write-Host "all green"
