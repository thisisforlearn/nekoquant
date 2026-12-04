# Alpaca paper rebalance. Dry run by default; pass -Execute to send orders.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\paper-rebalance.ps1 [-Execute]
param([switch]$Execute)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$bin = Join-Path $root "target\release\nekoquant.exe"
if (-not (Test-Path $bin)) {
    Push-Location $root
    cargo build --release
    Pop-Location
}
$archive = if ($env:NEKOQUANT_ARCHIVE) { $env:NEKOQUANT_ARCHIVE } else { Join-Path $root "data" }
$args = @("paper", "rebalance", "--data", $archive)
if ($Execute) { $args += "--execute" }
& $bin @args
