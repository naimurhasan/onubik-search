. (Join-Path $PSScriptRoot "common.ps1")

Write-Step "02" "Building the release binary and running the test suite"

Push-Location $OnubikRepo
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    Write-Ok "built  target\release\onubik.exe"

    cargo test --release
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }
    Write-Ok "tests pass"
} finally {
    Pop-Location
}

Write-Host ""
Write-Ok "done - next: 03-download.ps1"
