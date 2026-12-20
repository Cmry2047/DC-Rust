$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path

Write-Host "[1/3] Building dc-rust.exe (release, LTO + opt-level=z)..." -ForegroundColor Cyan
Push-Location $root
cargo build --release
if ($LASTEXITCODE -ne 0) { Pop-Location; exit $LASTEXITCODE }
Pop-Location

Write-Host "[2/3] Building DCRustSetup.exe (embedding compressed dc-rust.exe)..." -ForegroundColor Cyan
Push-Location (Join-Path $root "setup")
cargo build --release
if ($LASTEXITCODE -ne 0) { Pop-Location; exit $LASTEXITCODE }
Pop-Location

Write-Host "[3/3] Packaging outputs into dist\..." -ForegroundColor Cyan
$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Force -Path $dist | Out-Null
Copy-Item (Join-Path $root "target\release\dc-rust.exe") (Join-Path $dist "dc-rust.exe") -Force
Copy-Item (Join-Path $root "assets\WebView2Loader.dll") (Join-Path $dist "WebView2Loader.dll") -Force
Copy-Item (Join-Path $root "setup\target\release\DCRustSetup.exe") (Join-Path $dist "DCRustSetup.exe") -Force

Get-ChildItem $dist | Select-Object Name, @{Name="SizeMB";Expression={[Math]::Round($_.Length / 1MB, 2)}} | Format-Table -AutoSize
Write-Host "Done! Ready at $dist" -ForegroundColor Green
