# TetherPane

TetherPane connects Windows PCs and Android devices for remote display and input. On Windows, use **`dist\TetherPane-Setup.exe`** to install the desktop app with its remote control viewer, Android pairing, voice and chat, and automation tools.

| Component | Location |
| --- | --- |
| Windows installer (64-bit, recommended) | `dist\TetherPane-Setup.exe` |
| Windows portable app (64-bit) | `dist\TetherPane.exe` |
| Android debug app | `dist\TetherPane-android-debug.apk` |
| Headless Windows host | `dist\tetherpane-host.exe` |
| Cloud relay | `dist\tetherpane-relay.exe` |
| Web app and stream preview | [apps/web](apps/web) |

## Launch on Windows

1. Double-click `dist\TetherPane-Setup.exe`. Setup installs for the current user in `%LOCALAPPDATA%\Programs\TetherPane` by default and offers Desktop and Start Menu shortcuts. Use **Settings → Apps → Installed apps** to uninstall TetherPane. You can also run the portable `dist\TetherPane.exe` directly.
2. Open **Remote Control** to scan the LAN, connect with a pairing or relay ticket, or start an encrypted local preview. **This PC & Displays** controls sharing, Android pairing, and displays.
3. Close the window to keep TetherPane in the notification area. The tray can reopen the app, toggle sharing or the Privacy Curtain, or quit TetherPane.

The installer and desktop app use Microsoft Edge WebView2. The desktop UI is embedded in the executable and uses native IPC. Voice, chat, playbooks, workflows, and the 13-tool stdio MCP server (`TetherPane.exe --mcp`) run in Rust without Python. The offline voice engine uses deterministic PCM detection and tone synthesis. Use `--synthetic` for simulated capture, audio, and input.

To build both executables on 64-bit Windows, run these commands from the repository root in PowerShell.

```powershell
cargo build --release -p tetherpane-desktop -j 2
$env:TETHERPANE_APP_EXE = 'target\release\TetherPane.exe'
cargo build --release -p tetherpane-installer -j 2
```

The executables are written to `target\release`. The Windows build workflow publishes `TetherPane-Setup-win64.exe` and `TetherPane-win64.exe`.

## Pair Android over LAN

1. Transfer `dist\TetherPane-android-debug.apk` to your phone, open it, and allow the installer to install it when prompted.
2. Connect Android and Windows to the same LAN. Allow TetherPane on your private network when Windows Firewall prompts.
3. Open **This PC & Displays**, turn on **Share This PC**, and select **Generate pairing QR**. Select **Scan QR** in TetherPane on Android and scan the code.
4. The Android Hosts screen discovers PCs on the LAN over UDP port `38444` and DNS-SD. After pairing, select the discovered Host to connect. You can also enter the Windows LAN IP and TCP port `19420` manually with a peer ticket.

## Cloud deployment

See the [production deployment guide](replica/deploy.md) for Supabase, Vercel, Fly.io, Stripe, and Google Play Console setup.
