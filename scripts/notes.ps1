# Writes out what CHANGELOG.md says about a version, for its release page. Fails if the tag, the
# version in Cargo.toml and the changelog don't agree.
param([Parameter(Mandatory)][string]$Tag)
Set-Location (Split-Path $PSScriptRoot)
$version = $Tag -replace '^v'
$cargo = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if ($cargo -ne $version) { Write-Host "FAILED: the tag says $version, Cargo.toml says $cargo"; exit 1 }
$all = Get-Content CHANGELOG.md -Raw
$found = [regex]::Match($all, "(?ms)^## $([regex]::Escape($version))\r?\n(.+?)(?=^## |\z)")
if (-not $found.Success) { Write-Host "FAILED: CHANGELOG.md has nothing about $version"; exit 1 }
$found.Groups[1].Value.Trim()
@'

**Install:** download `FlintScreen-Setup.exe` below and run it. It installs for your account only, without an administrator, and updates an older version. The file is not signed, so Windows may warn that it doesn't know the publisher; choose "More info", then "Run anyway".

GitHub built this file from the public code. To check that: `gh attestation verify FlintScreen-Setup.exe -R PeterSinelnikov/flint-screen`
'@
exit 0
