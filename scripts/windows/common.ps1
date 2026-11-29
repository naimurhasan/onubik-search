. (Join-Path $PSScriptRoot "config.ps1")

$ErrorActionPreference = "Stop"

function Write-Step($number, $text) {
    Write-Host ""
    Write-Host "  [$number] $text" -ForegroundColor Cyan
    Write-Host ""
}

function Write-Ok($text)   { Write-Host "  ok    $text" -ForegroundColor Green }
function Write-Warn($text) { Write-Host "  warn  $text" -ForegroundColor Yellow }
function Write-Bad($text)  { Write-Host "  FAIL  $text" -ForegroundColor Red }

function Test-Elevated {
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    (New-Object Security.Principal.WindowsPrincipal $identity).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Find-Command($name) {
    $found = Get-Command $name -ErrorAction SilentlyContinue
    if ($found) { $found.Source } else { $null }
}

function Get-OnubikExe {
    $exe = Join-Path $OnubikRepo "target\release\onubik.exe"
    if (-not (Test-Path $exe)) {
        throw "onubik.exe not found. Run 02-build.ps1 first."
    }
    $exe
}

function Invoke-Onubik {
    param([string[]]$Arguments)
    $exe = Get-OnubikExe
    & $exe --data $OnubikData @Arguments
    if ($LASTEXITCODE -ne 0) { throw "onubik $($Arguments -join ' ') exited $LASTEXITCODE" }
}

function Get-DumpUrl($corpus) {
    switch ($corpus) {
        "bn" { "https://dumps.wikimedia.org/bnwiki/latest/bnwiki-latest-pages-articles.xml.bz2" }
        "en" { "https://dumps.wikimedia.org/enwiki/latest/enwiki-latest-pages-articles.xml.bz2" }
        default { throw "unknown corpus '$corpus' (expected bn or en)" }
    }
}

function Get-DumpPath($corpus) {
    Join-Path $OnubikDownloads (Split-Path -Leaf (Get-DumpUrl $corpus))
}

function Format-Gb($bytes) { "{0:N1} GB" -f ($bytes / 1GB) }

function Get-FreeSpaceBytes($path) {
    $root = [System.IO.Path]::GetPathRoot((Resolve-Path -LiteralPath $path -ErrorAction SilentlyContinue))
    if (-not $root) { $root = [System.IO.Path]::GetPathRoot($path) }
    (Get-PSDrive -Name $root.TrimEnd(":\") -ErrorAction SilentlyContinue).Free
}

function New-DirectoryIfMissing($path) {
    if (-not (Test-Path $path)) { New-Item -ItemType Directory -Path $path -Force | Out-Null }
}
