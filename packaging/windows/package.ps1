param(
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $Root

cargo build --release --locked -p launcher-ui

$OutDir = Join-Path $Root "dist"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$Output = Join-Path $OutDir "kova-launcher-$Version-windows-x64.exe"
Copy-Item (Join-Path $Root "target\release\launcher-ui.exe") $Output -Force
Write-Host "Created $Output"
