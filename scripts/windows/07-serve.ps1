param([string]$Bind = $null)
. (Join-Path $PSScriptRoot "common.ps1")

if ($Bind) { $OnubikBind = $Bind }

Write-Step "07" "Serving the web UI"

Write-Host "  open  http://$OnubikBind"
Write-Host "  stop  Ctrl-C"
Write-Host ""

Invoke-Onubik @("serve", "--bind", $OnubikBind)
