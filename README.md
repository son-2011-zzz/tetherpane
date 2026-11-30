# TetherPane

TetherPane is a Windows desktop companion for remote desktop and KVM, Android pairing, voice, and IDE automation. Its five-tab interface uses an obsidian and warm amber palette, supports seven languages, and includes a full-screen **Command Center (ACP)** for viewing and managing workflows as a node graph. The Windows app uses WinRT for speech and OCR and detects MCP integration for ten IDEs.

Install the Windows companion with **`dist\TetherPane-Setup.exe`** and pair it with **`dist\TetherPane-android-debug.apk`** on Android.

| Component | Location |
| --- | --- |
| Windows installer (64-bit, recommended) | `dist\TetherPane-Setup.exe` |
| Windows portable app (64-bit) | `dist\TetherPane.exe` |
| Android debug app | `dist\TetherPane-android-debug.apk` |
| Headless Windows host | `dist\tetherpane-host.exe` |
| Cloud relay | `dist\tetherpane-relay.exe` |
| Web app and stream preview | [apps/web](apps/web) |

## Launch on Windows

1. Double-click `dist\TetherPane-Setup.exe`. Setup installs for the current user in `%LOCALAPPDATA%\Programs\TetherPane` by default. Choose a custom folder or toggle the Desktop and Start Menu shortcuts before installing. The installer verifies the payload’s SHA-256 checksum before placing the executable and lets you switch between light and dark themes or Vietnamese and English at any step.
2. Open **Remote Control** to scan the LAN, connect with a pairing or relay ticket, or start an encrypted local preview. **This PC & Displays** controls sharing, Android pairing, and displays.
3. Close the window to keep TetherPane in the notification area. The tray can reopen the app, toggle sharing or the Privacy Curtain, or quit TetherPane.

Uninstall through **Settings → Apps → Installed apps**. You can also run the portable `dist\TetherPane.exe` directly.

## Architecture and Windows builds

- [Windows desktop companion](apps/desktop-windows) embeds its WebView2 interface in the Rust executable and uses native IPC. It hosts voice, chat, playbooks, ACP workflows, and the stdio MCP server (`TetherPane.exe --mcp`). Use `--synthetic` for simulated capture, audio, and input.
- [Windows installer](apps/installer-windows) is a separate Rust executable with its own WebView2 interface and a bundled desktop payload. The same executable handles setup and uninstall, including `--silent` and `--uninstall`.
- [Headless Windows host](apps/host-windows), [Android client](apps/android), [web client](apps/web), and [cloud relay](apps/relay) are separate components for sharing, viewing, and relaying remote sessions. The Rust components share [protocol code](crates/protocol).

Build the desktop executable first so setup can bundle it. Run these commands from the repository root in PowerShell on 64-bit Windows.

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
