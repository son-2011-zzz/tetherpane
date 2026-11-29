@echo off
REM Opt-in launcher template for StageDesk Windows Host daemon (local loopback by default).
REM Pass --lan to listen on LAN interfaces for Android QR pairing.
setlocal
set STAGEDESK_BIND=127.0.0.1:19420
"%~dp0..\target\release\stagedesk-host.exe" %*
endlocal
