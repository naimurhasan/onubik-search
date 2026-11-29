. (Join-Path $PSScriptRoot "common.ps1")

Write-Step "00" "Checking prerequisites (changes nothing)"

$problems = 0

foreach ($tool in @("rustc", "cargo")) {
    $path = Find-Command $tool
    if ($path) { Write-Ok "$tool  $(& $tool --version)" }
    else { Write-Bad "$tool not found - install rustup from https://rustup.rs"; $problems++ }
}

$linker = Find-Command "link.exe"
if ($linker) { Write-Ok "MSVC linker  $linker" }
else { Write-Warn "link.exe not on PATH - run this from 'x64 Native Tools Command Prompt', or install VS Build Tools with the Desktop C++ workload" }

$target = (& rustc -vV | Select-String "^host:").ToString().Split(" ")[1]
if ($target -eq "x86_64-pc-windows-msvc") { Write-Ok "toolchain  $target" }
else { Write-Warn "toolchain is $target - the plan targets x86_64-pc-windows-msvc" }

foreach ($optional in @("python3", "aria2c", "curl")) {
    $path = Find-Command $optional
    if ($path) { Write-Ok "$optional  $path" } else { Write-Warn "$optional not found (optional)" }
}

$ram = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
Write-Host ""
Write-Host "  RAM            $(Format-Gb $ram)"
if ($ram -lt 7GB) { Write-Warn "under 8 GB - indexing heap in 05 will need lowering" }

foreach ($pair in @(@{n="data"; p=$OnubikData}, @{n="downloads"; p=$OnubikDownloads})) {
    $free = Get-FreeSpaceBytes $pair.p
    if ($free) { Write-Host "  free ($($pair.n))  $(Format-Gb $free)   $($pair.p)" }
    else { Write-Bad "cannot read free space for $($pair.p) - edit config.ps1"; $problems++ }
}

$longPaths = (Get-ItemProperty "HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem" -Name LongPathsEnabled -ErrorAction SilentlyContinue).LongPathsEnabled
if ($longPaths -eq 1) { Write-Ok "long paths enabled" } else { Write-Warn "long paths disabled - run 01-setup-windows.ps1 as Administrator" }

Write-Host ""
if ($problems -gt 0) { Write-Bad "$problems blocking problem(s)"; exit 1 }
Write-Ok "ready - next: 01-setup-windows.ps1 (as Administrator)"
