param([string]$Corpus = $null, [int]$Limit = -1)
. (Join-Path $PSScriptRoot "common.ps1")

if ($Corpus) { $OnubikCorpus = $Corpus }
if ($Limit -ge 0) { $OnubikLimit = $Limit }

Write-Step "04" "Ingesting the dump into packfiles and the catalog"

$dump = Get-DumpPath $OnubikCorpus
if (-not (Test-Path $dump)) { Write-Bad "dump not found at $dump - run 03-download.ps1"; exit 1 }

New-DirectoryIfMissing $OnubikData

$arguments = @("ingest", "--dump", $dump)
if ($OnubikLimit -gt 0) {
    $arguments += @("--limit", "$OnubikLimit")
    Write-Host "  limit  $OnubikLimit documents (smoke test)"
} else {
    Write-Host "  limit  none (full corpus)"
}
Write-Host "  dump   $dump"
Write-Host "  data   $OnubikData"
Write-Host ""
Write-Warn "Bangla takes about 35 minutes; English takes hours. Safe to Ctrl-C and re-run - it checkpoints."
Write-Host ""

$started = Get-Date
Invoke-OnubikLogged -Arguments $arguments -Tag "ingest"
Write-Ok "ingest finished in $([int]((Get-Date) - $started).TotalMinutes) min"

Write-Host ""
Write-Ok "done - next: 05-index.ps1"
