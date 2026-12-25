# Checks everything, then makes "FlintScreen Setup.exe", which installs or updates it.
Set-Location (Split-Path $PSScriptRoot)
& "$PSScriptRoot/check.ps1"
if ($LASTEXITCODE) { exit 1 }
# The C++ runtime goes in, as not every PC has it. The compiler would also write the folders of
# this PC into the program, user name included.
$flags = '-Ctarget-feature=+crt-static', "--remap-path-prefix=$HOME=home", "--remap-path-prefix=$PWD=flint-screen"
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
cargo build --release
$built = $LASTEXITCODE -eq 0
Remove-Item Env:CARGO_ENCODED_RUSTFLAGS
if (-not $built) { 'FAILED: build'; exit 1 }
$text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes("$PWD/target/release/FlintScreen.exe"))
if ($text -match [regex]::Escape($env:USERNAME)) { 'FAILED: the program contains your user name'; exit 1 }
if ($text -match '(?i)vcruntime\d+\.dll') { 'FAILED: the program needs the C++ runtime'; exit 1 }
Copy-Item target/release/FlintScreen.exe 'target/release/FlintScreen Setup.exe'
'Made target/release/FlintScreen Setup.exe'
