# Checks everything, then makes "Flint Setup.exe", which installs or updates Flint.
Set-Location (Split-Path $PSScriptRoot)
& "$PSScriptRoot/check.ps1"
if ($LASTEXITCODE) { exit 1 }
cargo build --release
if ($LASTEXITCODE) { 'FAILED: build'; exit 1 }
Copy-Item target/release/flint.exe 'target/release/Flint Setup.exe'
'Made target/release/Flint Setup.exe'
