@echo off
REM Opt-in launcher template for TetherPane Windows Host daemon (local loopback by default).
REM Pass --lan to listen on LAN interfaces for Android QR pairing.
setlocal
"%~dp0..\..\..\target\release\tetherpane-host.exe" %*
endlocal
