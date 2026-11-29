#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Removes the opt-in StageDesk Windows UAC & Lock-Screen System Service.
#>
param(
    [string]$ServiceName = "StageDeskHostService"
)

$ErrorActionPreference = "Stop"

if (Get-Service -Name $ServiceName -ErrorAction SilentlyContinue) {
    Stop-Service -Name $ServiceName -Force -ErrorAction SilentlyContinue
    sc.exe delete $ServiceName | Out-Null
    Write-Host "Removed service '$ServiceName'."
} else {
    Write-Host "Service '$ServiceName' is not installed."
}
