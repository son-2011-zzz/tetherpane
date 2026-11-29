# TetherPane

TetherPane connects an Android device to a Windows PC for remote display, audio, and input. The Windows Host serves the local dashboard and pairing controls. The relay carries encrypted remote sessions, and the local Voice/MCP Bridge provides voice, chat, and agent tools.

| Component | Location |
| --- | --- |
| Windows Host | `dist\tetherpane-host.exe` |
| Cloud relay | `dist\tetherpane-relay.exe` |
| Android debug app | `dist\TetherPane-android-debug.apk` |
| Voice/MCP Bridge source | [apps/voice-agent-bridge](apps/voice-agent-bridge) |
| Web app and stream preview | [apps/web](apps/web) |

## Launch on Windows

1. Install Python 3.12 or later and make sure `python` is on your PATH. Put the Host executable in `dist`, or install the Rust toolchain so the launcher can build it from source.
2. Double-click `scripts\start-tetherpane.bat`. It opens the [Host dashboard](http://127.0.0.1:19420/) and starts the local [Voice/MCP Bridge dashboard](http://127.0.0.1:18790/). The launcher prints the Host's LAN URLs.
3. Run `scripts\start-tetherpane.bat -Stop` to shut down both services. Use `-NoBrowser` to start them without opening a browser.

## Pair Android over LAN

1. Transfer `dist\TetherPane-android-debug.apk` to your phone, open it, and allow the installer to install it when prompted.
2. Connect Android and Windows to the same LAN. Allow the Windows Host on your private network when Windows Firewall prompts.
3. In the Host dashboard, open **QR Pairing & Devices** and select **Rotate QR Invite**. Select **Scan QR** in TetherPane on Android and scan the code to pair.
4. The Android Hosts screen discovers PCs on the LAN over UDP port `38444` and DNS-SD. After pairing, select the discovered Host to connect. You can also enter the Windows LAN IP and TCP port `19420` manually with a peer ticket.

## Cloud deployment

See the [production deployment guide](replica/deploy.md) for Supabase, Vercel, Fly.io, Stripe, and Google Play Console setup.
