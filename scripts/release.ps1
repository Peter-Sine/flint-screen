# Checks everything, then makes "FlintScreen Setup.exe", which installs or updates it.
Set-Location (Split-Path $PSScriptRoot)
& "$PSScriptRoot/check.ps1"
if ($LASTEXITCODE) { exit 1 }
cargo build --release
if ($LASTEXITCODE) { 'FAILED: build'; exit 1 }
Copy-Item target/release/FlintScreen.exe 'target/release/FlintScreen Setup.exe'
'Made target/release/FlintScreen Setup.exe'
