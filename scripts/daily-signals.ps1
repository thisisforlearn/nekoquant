# Daily NekoQuant signal generator.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\daily-signals.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$bin = Join-Path $root "target\release\nekoquant.exe"
if (-not (Test-Path $bin)) {
    Write-Host "Building release binary..."
    Push-Location $root
    cargo build --release
    Pop-Location
}
$archive = if ($env:NEKOQUANT_ARCHIVE) { $env:NEKOQUANT_ARCHIVE } else { Join-Path $root "data" }
& $bin signals --data $archive --out (Join-Path $root "reports")
