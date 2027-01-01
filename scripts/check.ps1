# Run the whole check locally: format, clippy, tests for every crate.
#   .\scripts\check.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

Write-Host "== root crate: fmt, clippy, tests"
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --lib --test spec --test geometry_wgsl

Write-Host "== bilva-glass: fmt, clippy, tests (needs a GPU)"
Push-Location bilva-glass; cargo fmt --all -- --check; cargo clippy --all-targets -- -D warnings; cargo test; Pop-Location

Write-Host "== bilva-shell: fmt, clippy, tests (Windows)"
Push-Location bilva-shell; cargo fmt --all -- --check; cargo clippy --all-targets -- -D warnings; cargo test; Pop-Location

Write-Host "== bilva-wallpaper: fmt, clippy, tests (needs a GPU)"
Push-Location bilva-wallpaper; cargo fmt --all -- --check; cargo clippy --all-targets -- -D warnings; cargo test; Pop-Location

Write-Host "all green"
