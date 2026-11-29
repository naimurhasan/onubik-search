. (Join-Path $PSScriptRoot "common.ps1")

Write-Step "08" "Running the 100-query benchmark against a running server"

$python = Find-Command "python3"
if (-not $python) { $python = Find-Command "python" }
if (-not $python) { Write-Bad "python not found - install it or skip this step"; exit 1 }

try {
    Invoke-WebRequest -Uri "http://$OnubikBind/healthz" -TimeoutSec 5 -UseBasicParsing | Out-Null
} catch {
    Write-Bad "no server at http://$OnubikBind - start 07-serve.ps1 in another window first"
    exit 1
}

$bench  = Join-Path $OnubikRepo "bench"
$report = Join-Path $bench "report.json"
$page   = Join-Path $bench "report.html"

$env:ONUBIK_BASE = "http://$OnubikBind"
& $python -I (Join-Path $bench "run.py") (Join-Path $bench "queries.json") $OnubikData $report
if ($LASTEXITCODE -ne 0) { throw "benchmark failed" }

& $python -I (Join-Path $bench "render.py") $report $page
if ($LASTEXITCODE -ne 0) { throw "render failed" }

Write-Ok "report  $page"
Start-Process $page
