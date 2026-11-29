. (Join-Path $PSScriptRoot "common.ps1")

Write-Step "06" "Verifying the index answers correctly"

Invoke-Onubik @("doctor")

$probes = @(
    @{ q = "ঢাকা";        why = "plain Bangla" },
    @{ q = "padma setu";  why = "Banglish transliteration" },
    @{ q = "ঢকা";         why = "Bangla spelling correction" },
    @{ q = "qwertyasdf";  why = "nonsense returns nothing" }
)

foreach ($probe in $probes) {
    Write-Host ""
    Write-Host "  $($probe.why): $($probe.q)" -ForegroundColor Cyan
    Invoke-Onubik @("search", $probe.q, "--limit", "2")
}

Write-Host ""
Write-Ok "done - next: 07-serve.ps1"
