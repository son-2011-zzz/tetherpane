#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Opt-in installer for the StageDesk Windows UAC & Lock-Screen System Service.
.DESCRIPTION
    Registers stagedesk-host.exe as a LocalSystem Windows service so remote control
    can continue cleanly across UAC Secure Desktop prompts and Windows lock screens.
    Never executed automatically — run explicitly from an elevated PowerShell prompt.
#>
param(
    [string]$BinaryPath = "$PSScriptRoot\..\target\release\stagedesk-host.exe",
    [string]$ServiceName = "StageDeskHostService",
    [string]$BindAddress = "0.0.0.0:19420"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $BinaryPath)) {
    throw "StageDesk host binary not found at: $BinaryPath. Build first with 'cargo build --release -p stagedesk-host'."
}

$ResolvedBin = (Resolve-Path $BinaryPath).Path
$BinCmd = "`"$ResolvedBin`" --lan"

Write-Host "Installing opt-in Windows Service '$ServiceName'..."
sc.exe create $ServiceName binPath= $BinCmd start= auto obj= LocalSystem DisplayName= "StageDesk Remote Desktop Host Service" | Out-Null
sc.exe description $ServiceName "Opt-in LocalSystem service for StageDesk UAC Secure Desktop and lock-screen continuity." | Out-Null
sc.exe failure $ServiceName reset= 86400 actions= restart/3000/restart/5000/restart/10000 | Out-Null

Write-Host "Service '$ServiceName' installed. Start with: Start-Service -Name $ServiceName"
