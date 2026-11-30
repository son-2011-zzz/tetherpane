# TetherPane

TetherPane connects Windows PCs and Android devices for remote display and input. Double-click **`dist\TetherPane.exe`** on Windows to open the remote control viewer, Android pairing, voice and chat, and automation tools in a single desktop window.

| Component | Location |
| --- | --- |
| Windows desktop (64-bit) | `dist\TetherPane.exe` |
| Android debug app | `dist\TetherPane-android-debug.apk` |
| Headless Windows host | `dist\tetherpane-host.exe` |
| Cloud relay | `dist\tetherpane-relay.exe` |
| Web app and stream preview | [apps/web](apps/web) |

## Launch on Windows

1. Double-click `dist\TetherPane.exe`. You can copy the executable to another folder. The Windows build workflow also publishes it as `TetherPane-win64.exe`.
2. Open **Remote Control** to scan the LAN, connect with a pairing or relay ticket, or start an encrypted local preview. **This PC & Displays** controls sharing, Android pairing, and displays.
3. Close the window to keep TetherPane in the notification area. The tray can reopen the app, toggle sharing or the Privacy Curtain, or quit TetherPane.

The desktop UI is embedded in the executable and uses Microsoft Edge WebView2 with native IPC. Voice, chat, playbooks, workflows, and the 13-tool stdio MCP server (`TetherPane.exe --mcp`) run in Rust without Python. The offline voice engine uses deterministic PCM detection and tone synthesis. To build from source on 64-bit Windows, run `cargo build --release -p tetherpane-desktop`. The executable is written to `target\release\TetherPane.exe`. Use `--synthetic` for simulated capture, audio, and input.

## Pair Android over LAN

1. Transfer `dist\TetherPane-android-debug.apk` to your phone, open it, and allow the installer to install it when prompted.
2. Connect Android and Windows to the same LAN. Allow TetherPane on your private network when Windows Firewall prompts.
3. Open **This PC & Displays**, turn on **Share This PC**, and select **Generate pairing QR**. Select **Scan QR** in TetherPane on Android and scan the code.
4. The Android Hosts screen discovers PCs on the LAN over UDP port `38444` and DNS-SD. After pairing, select the discovered Host to connect. You can also enter the Windows LAN IP and TCP port `19420` manually with a peer ticket.

## Cloud deployment

See the [production deployment guide](replica/deploy.md) for Supabase, Vercel, Fly.io, Stripe, and Google Play Console setup.
