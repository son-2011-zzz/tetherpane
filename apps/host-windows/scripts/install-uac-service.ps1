#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Opt-in installer for the TetherPane Windows UAC & Lock-Screen System Service.
.DESCRIPTION
    Registers tetherpane-host.exe as a LocalSystem Windows service so remote control
    can continue cleanly across UAC Secure Desktop prompts and Windows lock screens.
    Never executed automatically — run explicitly from an elevated PowerShell prompt.
#>
param(
    [string]$BinaryPath = "$PSScriptRoot\..\..\..\target\release\tetherpane-host.exe",
    [string]$ServiceName = "TetherPaneHostService",
    [string]$BindAddress = "0.0.0.0:19420"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $BinaryPath)) {
    throw "TetherPane host binary not found at: $BinaryPath. Build first with 'cargo build --release -p tetherpane-host'."
}

$ResolvedBin = (Resolve-Path $BinaryPath).Path
$BinCmd = "`"$ResolvedBin`" --lan"

Write-Host "Installing opt-in Windows Service '$ServiceName'..."
sc.exe create $ServiceName binPath= $BinCmd start= auto obj= LocalSystem DisplayName= "TetherPane Remote Desktop Host Service" | Out-Null
sc.exe description $ServiceName "Opt-in LocalSystem service for TetherPane UAC Secure Desktop and lock-screen continuity." | Out-Null
sc.exe failure $ServiceName reset= 86400 actions= restart/3000/restart/5000/restart/10000 | Out-Null

Write-Host "Service '$ServiceName' installed. Start with: Start-Service -Name $ServiceName"
