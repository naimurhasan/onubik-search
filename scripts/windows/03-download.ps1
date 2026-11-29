param([string]$Corpus = $null)
. (Join-Path $PSScriptRoot "common.ps1")

if ($Corpus) { $OnubikCorpus = $Corpus }

Write-Step "03" "Downloading the $OnubikCorpus Wikipedia dump (resumable)"

New-DirectoryIfMissing $OnubikDownloads
$url  = Get-DumpUrl $OnubikCorpus
$dest = Get-DumpPath $OnubikCorpus

Write-Host "  from  $url"
Write-Host "  to    $dest"
Write-Host ""

if ($OnubikCorpus -eq "en") {
    Write-Warn "English is ~24 GB compressed and ~10 hours to ingest in step 04"
    Write-Warn "ingest also tags every document as source 'wikipedia-bn' - see README.md in this folder"
}

$free = Get-FreeSpaceBytes $OnubikDownloads
$needed = if ($OnubikCorpus -eq "en") { 30GB } else { 2GB }
if ($free -and $free -lt $needed) {
    Write-Bad "only $(Format-Gb $free) free at $OnubikDownloads, need about $(Format-Gb $needed)"
    exit 1
}

if (Find-Command "aria2c") {
    aria2c -c -x 4 -s 4 --dir=$OnubikDownloads --out=(Split-Path -Leaf $dest) $url
} else {
    curl.exe -L -C - -o $dest $url
}
if ($LASTEXITCODE -ne 0) { Write-Bad "download failed - re-run this script, it resumes"; exit 1 }

$size = (Get-Item $dest).Length
Write-Ok "downloaded  $(Format-Gb $size)"

Write-Host ""
Write-Ok "done - next: 04-ingest.ps1"
