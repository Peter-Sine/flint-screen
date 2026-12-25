# The gate: formatting, lints and all tests. Lints and tests run side by side,
# with their own build folders so they don't wait for each other.
Set-Location (Split-Path $PSScriptRoot)
cargo fmt --check
if ($LASTEXITCODE) { 'FAILED: formatting (run cargo fmt)'; exit 1 }
$lint = Start-ThreadJob {
    $out = cargo clippy --all-targets --target-dir target/lint -- -D warnings 2>&1
    @{ ok = $LASTEXITCODE -eq 0; out = $out }
}
$out = cargo test 2>&1
$tests = $LASTEXITCODE -eq 0
$out | Select-String 'test result|FAILED|panicked|^error'
$r = $lint | Receive-Job -Wait -AutoRemoveJob
if (-not $r.ok) { $r.out }
if ($tests -and $r.ok) { 'PASSED'; exit 0 }
'FAILED'; exit 1
