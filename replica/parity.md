## Parity: 62.6 / 100

features 62.6  (44 counted, must-haves 5 of 23 done)

Not shippable yet: 18 must-have features are not done.

## By area, weakest first
- pairing                       50.0  (2 features)
- streaming                     50.0  (5 features)
- audio                         50.0  (1 features)
- input                         50.0  (4 features)
- display                       50.0  (3 features)
- relay                         50.0  (2 features)
- billing                       50.0  (2 features)
- chat                          50.0  (1 features)
- automation                    50.0  (1 features)
- host                          50.0  (1 features)
- commercial                    50.0  (2 features)
- voice                         65.0  (4 features)
- kvm                           70.0  (3 features)
- privacy                       75.0  (2 features)
- security                      75.0  (2 features)
- account                       81.2  (3 features)
- agent-bridge                  87.5  (4 features)
- media                        100.0  (1 features)
- playbooks                    100.0  (1 features)

## Missing, in build order
- [must] account: Sign up and sign in via email or Google OAuth on web portal, partial  (Email signup and sign-in passed; verified Google OAuth is pending.)
- [must] audio: Stream low-latency PC system audio to Android client, partial  (Synthetic and WASAPI paths exist, and WireProtocolTest passed in Android CI. Windows audio playback on a physical Android phone is pending.)
- [must] automation: Zero-Steal Ghost Pointer UIA/OCR desktop and browser tab automation preserving focus and cursor, partial  (Win32DesktopBackend().list_windows() preserved foreground HWND and cursor position on the live desktop. Interactive desktop and browser automation remain unverified.)
- [must] billing: Manage Free Pro Premium and Ultra subscription checkout via Stripe, partial  (Sandbox checkout and portal passed. PGlite verified persistent subscriptions, invoices and webhook deduplication. Live Stripe purchases and refunds are pending.)
- [must] chat: Multi-conversation chat sync (create rename pin star archive delete) between PC and mobile, partial  (Bridge conversation CRUD and history passed over HTTP, and all 11 VoiceChatClientTest cases passed in Android CI. Live PC-to-Android sync is pending.)
- [must] display: Spin up HiDPI virtual extended display on Windows host, partial  (Four preset profiles and topology rollback verified; virtual display driver/hardware pending.)
- [must] display: Switch between connected physical monitors on Windows host, partial  (The Windows release Host enumerated Display 1 (Primary) at 1366x768 and 60 Hz. Display selection and coordinate mapping tests passed. Switching between physical monitors is pending.)
- [must] input: Control remote cursor via direct touch and virtual trackpad mode, partial  (Host dry-run pointer decoding passed, and GestureControllerTest passed in Android CI. Touch and trackpad behavior on a physical phone is pending.)
- [must] input: Hold 320ms to drag windows or lift for right-click plus two-finger drag, partial  (Rust hold/lift and drag checks passed, and all six GestureControllerTest cases passed in Android CI. Gestures on a physical phone are pending.)
- [must] input: Toggle pinned on-screen keyboard shortcut bar without breaking viewport layout, partial  (GitHub Actions run 46261984545 passed all 34 Android JUnit tests and built the signed debug APK downloaded to dist/TetherPane-android-debug.apk. Viewport stability on a physical phone is pending.)
- [must] pairing: Discover and connect to Windows host over local LAN without account, partial  (The Windows release Host answered TETHERPANE_DISCOVER_V1 with valid _tetherpane._tcp.local JSON and replies_sent=1. Account-free pairing and streaming passed with a test client. Android supports UDP 38444 and DNS-SD, and UdpLanDiscoveryTest passed in CI. Discovery between a physical Android phone and Windows Host is pending.)
- [must] pairing: Pair Windows host with Android device via LAN QR code scan, partial  (The Windows release Host issued a live QR payload and 51,080-byte SVG. Earlier invite redemption and peer streaming passed with a test client. Phone installation and QR camera testing are pending.)
- [must] privacy: Blank host physical screen with privacy screen mode during remote control, partial  (Software curtain passed over HTTP; physical screen blanking unverified.)
- [must] relay: Connect Android client to host over E2EE 4G/5G cloud relay, partial  (The loopback client decrypted MJPEG and PCM through the Relay. Three smoke runs verified signed close delivery to both peers and topology rollback. E2eeCryptoTest and WireProtocolTest passed in Android CI. Deployed Relay and physical Android over 4G/5G are pending.)
- [must] streaming: Recover automatically from display mode changes or UAC desktop switches during streaming, partial  (Host has DXGI recovery and fallback; live UAC and display-mode transitions unverified.)
- [must] streaming: Stream Windows desktop screen with hardware-accelerated H.264/HEVC up to 1080p 30fps, partial  (Synthetic MJPEG/RD streaming verified; hardware H.264/HEVC encoding is unavailable.)
- [must] voice: Local Neural Text-to-Speech with 56 voices across 7 languages and credential redaction, partial  (56 catalog voices, PCM fallback and credential redaction verified; trained neural speech unverified.)
- [must] voice: Local Speech-to-Text (Whisper/ONNX) across 7 languages, partial  (Seven-language fixture/callback paths worked; real Whisper/ONNX model accuracy unverified.)
- [should] agent-bridge: Dual-Brain routing (Local AI Agent session vs BYOK Gemini/OpenAI/Anthropic API), partial  (Local and BYOK routing passed with fixtures; live agent and provider credentials unverified.)
- [should] billing: Subscribe to Pro and Premium tiers via Google Play in-app billing on Android, partial  (TierCapabilitiesTest passed in Android CI, and PGlite verified fixture webhook persistence and deduplication. A signed Play Store .aab and production receipt verification are pending.)
- [should] host: Pin and configure Windows Host auto-start and optional elevated UAC/lock-screen service mode, partial  (The one-click launcher started the release Host on 0.0.0.0:19420 with LAN discovery on UDP 38444 and the Bridge on 127.0.0.1:18790. Browser and stop options passed. Auto-start, lock screen and elevation are pending.)
- [should] kvm: Support 2-way mouse and keyboard sharing across 2 Windows PCs on same OS, partial  (KVM topology and edge checks passed locally; two live Windows peers unverified.)
- [should] relay: Prioritize cloud relay routing by subscription tier, partial  (PGlite verified persisted tier priorities and signed relay tickets carried priority on loopback. Throughput prioritization remains unverified.)
- [should] security: Enforce hardware-bound Device Lock with per-device keys and instant revocation, partial  (PGlite verified fingerprint enforcement and persisted revocation. Three post-merge smoke runs verified signed close delivery to both peers and HTTP 403 on reconnect. Physical hardware keys are pending.)
- [should] streaming: Stream Remote Desktop and Extended Display up to 2K 60fps, partial  (Pro resolution and FPS caps and 2K profile exercised; live 2K60 streaming unverified.)
- [should] streaming: Stream Remote Desktop and Extended Display up to 4K 60fps, partial  (Premium resolution and FPS caps and 4K profile exercised; live 4K60 streaming unverified.)
- [could] commercial: Track referral activations and payouts on web portal, no  (Referral activation and payouts are outside the implemented launch scope.)
- [could] display: Stitch mixed-DPI multi-monitor layouts without cursor gaps, partial  (Mixed-DPI coordinate tests passed; gap-free physical monitor layout unverified.)
- [could] input: Forward Wacom and stylus pen pressure and tilt input to host, partial  (Ultra stylus event fields and code path present; Wacom and Win32 pen injection unverified.)
- [could] kvm: Share mouse and keyboard across up to 10 PCs and all 4 screen edges, partial  (KVM multi-edge capability and bounds implemented; ten-host four-edge operation unverified.)
- [could] streaming: Stream Remote Desktop and Extended Display up to 4K 120fps with 4:4:4 chroma color, partial  (4K120 cap and 4:4:4 preview verified; sustained 4K120 and native chroma fidelity unverified.)
- [could] voice: Audio auto-ducking and passive hotword wake control, partial  (Audio ducking and hotword state tests passed; live audio policy and passive microphone wake unverified.)

## Left out on purpose (not scored)
- macOS and Linux desktop hosts: Out of scope: Initial release targets Windows Host + Android Client only
- iOS mobile client (.IPA / App Store): Out of scope: Initial release targets Android Client only
- Original brand identity assets playbooks and existing user network: Clean-room rule: brand name palette assets and user base cannot be copied

## Yours, not in the original (not scored)
- Text-sharp 4:4:4 preset and live latency/FPS HUD badge on mobile stream
- Safe display-topology rollback on host disconnect or driver error
- One-click virtual display resolution and DPI presets (1080p/2K/4K/tablet)
- Actionable text transcript card alongside every voice TTS response
- One-click subscription cancel and self-serve GDPR data wipe
- UTF-8 IME-safe text input fallback across mixed OS keyboard locales
