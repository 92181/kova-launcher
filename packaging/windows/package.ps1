param(
    [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $Root

cargo build --release --locked -p launcher-ui

$DistDir = Join-Path $Root "dist\windows"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

Copy-Item (Join-Path $Root "target\release\launcher-ui.exe") (Join-Path $DistDir "kova-launcher.exe") -Force
Copy-Item (Join-Path $Root "packaging\kova-launcher.ico") (Join-Path $DistDir "kova-launcher.ico") -Force

$ZipPath = Join-Path $Root "dist\kova-launcher-$Version-windows-x64.zip"
Compress-Archive -Path (Join-Path $DistDir "*") -DestinationPath $ZipPath -Force
Write-Host "Created $ZipPath"
