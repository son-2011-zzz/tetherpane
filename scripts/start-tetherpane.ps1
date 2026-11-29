<#
.SYNOPSIS
Starts the TetherPane Windows Host and Voice/MCP Bridge.
.PARAMETER NoBrowser
Starts the services without opening the Host UI.
.PARAMETER OpenBrowser
Opens the Host UI when ready. Accepts true or false and defaults to true.
.PARAMETER Stop
Stops the services started by this launcher.
#>
[CmdletBinding()]
param(
    [switch]$NoBrowser,
    [ValidateSet('true', 'false', '$true', '$false')]
    [string]$OpenBrowser = 'true',
    [switch]$Stop
)

$ErrorActionPreference = 'Stop'
$repoRoot = Split-Path -Parent $PSScriptRoot
$statePath = Join-Path $env:TEMP 'tetherpane-launcher.json'
$hostUrl = 'http://127.0.0.1:19420/'
$bridgeUrl = 'http://127.0.0.1:18790/'

function Get-TrackedProcess($record) {
    $process = Get-Process -Id $record.id -ErrorAction SilentlyContinue
    if ($process -and $process.StartTime.ToUniversalTime().Ticks -eq [long]$record.startedUtcTicks) {
        return $process
    }
}

function Stop-Services($records) {
    foreach ($record in $records) {
        $process = Get-TrackedProcess $record
        if (!$process) { continue }

        if ($record.name -eq 'Cargo Host') {
            # Cargo starts the Host as a child process.
            $output = & taskkill.exe /PID $process.Id /T /F
            if ($LASTEXITCODE -ne 0 -and (Get-TrackedProcess $record)) {
                throw "Could not stop the Host process tree. $output"
            }
        } else {
            Stop-Process -InputObject $process
            if (!$process.WaitForExit(5000)) {
                throw "Timed out stopping $($record.name)."
            }
        }
    }
    if (Test-Path -LiteralPath $statePath) {
        Remove-Item -LiteralPath $statePath
    }
}

function Start-ServiceProcess($name, $executable, $arguments, $logName) {
    $logBase = Join-Path $env:TEMP "tetherpane-$logName"
    $process = Start-Process -FilePath $executable -ArgumentList $arguments `
        -WorkingDirectory $repoRoot -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput "$logBase.log" -RedirectStandardError "$logBase.err.log"
    @{
        id = $process.Id
        name = $name
        startedUtcTicks = $process.StartTime.ToUniversalTime().Ticks.ToString()
        errorLog = "$logBase.err.log"
    }
}

function Test-ServiceReady($url) {
    try {
        $response = Invoke-WebRequest -Uri $url -UseBasicParsing -TimeoutSec 1
        return $response.StatusCode -eq 200
    } catch {
        return $false
    }
}

$mutex = New-Object System.Threading.Mutex($false, 'Local\TetherPaneLauncher')
$locked = $false
try {
    try {
        $locked = $mutex.WaitOne([TimeSpan]::FromSeconds(45))
    } catch [System.Threading.AbandonedMutexException] {
        $locked = $true
    }
    if (!$locked) { throw 'Another TetherPane launcher invocation is still running.' }

    $records = @()
    if (Test-Path -LiteralPath $statePath) {
        $records = @((Get-Content -LiteralPath $statePath -Raw | ConvertFrom-Json))
    }

    if ($Stop) {
        Stop-Services $records
        Write-Host 'TetherPane services stopped.'
        return
    }

    $running = @($records | Where-Object { Get-TrackedProcess $_ })
    if ($running.Count -ne 2) {
        Stop-Services $running
        $records = @()

        $hostProgram = Join-Path $repoRoot 'dist\tetherpane-host.exe'
        if (!(Test-Path -LiteralPath $hostProgram -PathType Leaf)) {
            $hostProgram = Join-Path $repoRoot 'target\release\tetherpane-host.exe'
        }
        $hostName = 'Windows Host'
        $hostArguments = '--lan'
        if (!(Test-Path -LiteralPath $hostProgram -PathType Leaf)) {
            $hostProgram = Get-Command cargo -CommandType Application | Select-Object -First 1 -ExpandProperty Source
            $hostName = 'Cargo Host'
            $hostArguments = 'run --release -p tetherpane-host -- --lan'
        }
        $pythonProgram = Get-Command python -CommandType Application | Select-Object -First 1 -ExpandProperty Source

        $originalBind = $env:TETHERPANE_BIND
        $originalDiscoveryAddr = $env:TETHERPANE_DISCOVERY_ADDR
        $originalPythonPath = $env:PYTHONPATH
        try {
            $env:TETHERPANE_BIND = '0.0.0.0:19420'
            $env:TETHERPANE_DISCOVERY_ADDR = '0.0.0.0:38444'
            $records += Start-ServiceProcess $hostName $hostProgram $hostArguments 'host'
            ConvertTo-Json -InputObject $records | Set-Content -LiteralPath $statePath -Encoding UTF8

            $env:PYTHONPATH = Join-Path $repoRoot 'apps\voice-agent-bridge'
            # The Bridge HTTP API only supports loopback binding.
            $bridgeArguments = '-m tetherpane_bridge --host 127.0.0.1 --port 18790'
            $records += Start-ServiceProcess 'Voice/MCP Bridge' $pythonProgram $bridgeArguments 'bridge'
            ConvertTo-Json -InputObject $records | Set-Content -LiteralPath $statePath -Encoding UTF8
        } catch {
            Stop-Services $records
            throw
        } finally {
            $env:TETHERPANE_BIND = $originalBind
            $env:TETHERPANE_DISCOVERY_ADDR = $originalDiscoveryAddr
            $env:PYTHONPATH = $originalPythonPath
        }
    }

    $deadline = [DateTime]::UtcNow.AddSeconds(25)
    $hostReady = $false
    $bridgeReady = $false
    do {
        foreach ($record in $records) {
            if (!(Get-TrackedProcess $record)) {
                Stop-Services $records
                throw "$($record.name) exited during startup. See $($record.errorLog)."
            }
        }
        if (!$hostReady) { $hostReady = Test-ServiceReady $hostUrl }
        if (!$bridgeReady) { $bridgeReady = Test-ServiceReady $bridgeUrl }
        if ($hostReady -and $bridgeReady) { break }
        Start-Sleep -Milliseconds 300
    } while ([DateTime]::UtcNow -lt $deadline)

    if (!$hostReady) {
        Write-Warning "The Host is still starting. See $env:TEMP\tetherpane-host.log and $env:TEMP\tetherpane-host.err.log."
    }
    if (!$bridgeReady) {
        Write-Warning "The Voice/MCP Bridge did not respond in time. See $env:TEMP\tetherpane-bridge.err.log."
    }

    Write-Host "Host UI: $hostUrl"
    foreach ($adapter in [System.Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces()) {
        if ($adapter.OperationalStatus -ne 'Up' -or $adapter.NetworkInterfaceType -eq 'Loopback') { continue }
        foreach ($unicast in $adapter.GetIPProperties().UnicastAddresses) {
            if ($unicast.Address.AddressFamily -eq 'InterNetwork') {
                Write-Host "Host LAN: http://$($unicast.Address):19420/"
            }
        }
    }
    Write-Host "Voice/MCP Bridge UI: $bridgeUrl"
    if ($hostReady -and ($OpenBrowser -in 'true', '$true') -and !$NoBrowser) {
        Start-Process $hostUrl
    }
} finally {
    if ($locked) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}
