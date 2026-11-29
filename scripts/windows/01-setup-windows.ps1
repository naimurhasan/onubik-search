. (Join-Path $PSScriptRoot "common.ps1")

Write-Step "01" "Configuring Windows for indexing throughput"

if (-not (Test-Elevated)) {
    Write-Bad "run this in an Administrator PowerShell"
    exit 1
}

New-DirectoryIfMissing $OnubikData
New-DirectoryIfMissing $OnubikDownloads

foreach ($path in @($OnubikData, $OnubikDownloads, (Join-Path $OnubikRepo "target"))) {
    Add-MpPreference -ExclusionPath $path
    Write-Ok "Defender exclusion  $path"
}
Add-MpPreference -ExclusionProcess "onubik.exe"
Write-Ok "Defender exclusion  onubik.exe"

New-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem" `
    -Name LongPathsEnabled -Value 1 -PropertyType DWORD -Force | Out-Null
Write-Ok "long paths enabled"

if (Find-Command "git") {
    git config --global core.longpaths true
    Write-Ok "git core.longpaths true"
}

powercfg /change disk-timeout-ac 0 | Out-Null
Write-Ok "disks never spin down"

fsutil behavior set disable8dot3 1 | Out-Null
fsutil behavior set disablelastaccess 1 | Out-Null
Write-Ok "NTFS 8.3 names and last-access updates off"

Write-Host ""
Write-Warn "not automated: Control Panel -> Indexing Options -> Modify -> untick $OnubikData"
Write-Warn "not automated: open port 8080 only if you want LAN access (see wiki/13)"
Write-Host ""
Write-Ok "done - next: 02-build.ps1"
