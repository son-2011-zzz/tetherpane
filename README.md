# TetherPane

TetherPane connects an Android device to a Windows PC for remote display, audio, and input. Double-click **`dist\TetherPane.exe`** on Windows to open the host dashboard, Android pairing, and the AI Bridge in a single desktop window.

| Component | Location |
| --- | --- |
| Windows desktop (64-bit) | `dist\TetherPane.exe` |
| Android debug app | `dist\TetherPane-android-debug.apk` |
| Headless Windows host | `dist\tetherpane-host.exe` |
| Cloud relay | `dist\tetherpane-relay.exe` |
| Voice/MCP Bridge source | [apps/voice-agent-bridge](apps/voice-agent-bridge) |
| Web app and stream preview | [apps/web](apps/web) |

## Launch on Windows

1. Double-click `dist\TetherPane.exe`. You can copy the executable to another folder. The Windows build workflow also publishes it as `TetherPane-win64.exe`.
2. Open **AI Bridge** in the sidebar for Voice & Cloning, Chat & Media, MCP & Playbooks, or Workflows & IDEs. These panels use Python 3.12 or later. The dashboard and Android pairing are available independently.
3. Close the window to keep the host in the notification area. From the tray menu, reopen TetherPane, open it in your browser, toggle the Privacy Curtain, or choose **Quit TetherPane** to stop the host and bridge.

The window uses the Microsoft Edge WebView2 Runtime. To build from source on 64-bit Windows, run `cargo build --release -p tetherpane-desktop`. The executable is written to `target\release\TetherPane.exe`. Use `--synthetic` to run with simulated capture, audio, and input.

## Pair Android over LAN

1. Transfer `dist\TetherPane-android-debug.apk` to your phone, open it, and allow the installer to install it when prompted.
2. Connect Android and Windows to the same LAN. Allow the Windows Host on your private network when Windows Firewall prompts.
3. In the Host dashboard, open **QR Pairing & Devices** and select **Rotate QR Invite**. Select **Scan QR** in TetherPane on Android and scan the code to pair.
4. The Android Hosts screen discovers PCs on the LAN over UDP port `38444` and DNS-SD. After pairing, select the discovered Host to connect. You can also enter the Windows LAN IP and TCP port `19420` manually with a peer ticket.

## Cloud deployment

See the [production deployment guide](replica/deploy.md) for Supabase, Vercel, Fly.io, Stripe, and Google Play Console setup.
