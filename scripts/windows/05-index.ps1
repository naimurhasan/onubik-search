. (Join-Path $PSScriptRoot "common.ps1")

Write-Step "05" "Building the search index and the dictionaries"

Write-Host "  This writes a new generation, then swaps CURRENT to it atomically."
Write-Host "  The spelling, phonetic and autocomplete FSTs are built here from term frequencies."
Write-Host ""

$started = Get-Date
Invoke-OnubikLogged -Arguments @("build") -Tag "build"
Write-Ok "index built in $([int]((Get-Date) - $started).TotalMinutes) min"

Write-Host ""
Write-Ok "done - next: 06-verify.ps1"
