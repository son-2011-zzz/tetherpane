# Architecture: Full Suite SaaS (clean-room rebuild of Hey Dani for Windows + Android + Web)

## Stack

| layer | choice | why |
| --- | --- | --- |
| windows host core | Rust (`windows` crate: DXGI Desktop Duplication, Media Foundation H.264/HEVC, WASAPI loopback, Win32 `SendInput` & `SetWindowDisplayAffinity`, Virtual-Display-Driver hook) | Zero-GC sub-frame latency, native Win32/DXGI memory safety, and `rustc`/`cargo` is already installed locally |
| windows host UI | Tauri v2 / Local Clean-Room Web UI (React + TypeScript + Tailwind CSS) | Lightweight native Windows tray/shell wrapping our Rust core while sharing UI design tokens with the web portal |
| voice, chat & mcp bridge | Python 3.12 (`apps/voice-agent-bridge`: local HTTP/MCP stdio bridge, Whisper/ONNX STT, 56-voice neural TTS + credential redaction, local voice cloning, Zero-Steal UIA/CDP, Ed25519 Playbooks, Multi-IDE Auto-Linker, Dual-Brain & DAG workflow graph) | Native ecosystem for local Whisper/ONNX speech models, Windows UIA/CDP automation, and zero-dependency stdlib fallback |
| android client | Kotlin + Jetpack Compose + Android `MediaCodec` (`SurfaceView`) + `AudioTrack` + CameraX (plus Next.js browser viewer for vertical-slice smoke testing) | Direct hardware H.264/HEVC decode on Android with native touch/320ms-drag/stylus gesture fidelity + voice/chat screens; requires JDK 17 + Android SDK (local or GitHub Actions CI) |
| web portal & landing | Next.js (App Router) + TypeScript + Tailwind CSS | SSR landing page, SEO pricing/store pages, and authenticated dashboard/billing in one codebase |
| database & ORM | PostgreSQL (Supabase or Neon) + Drizzle ORM | Single relational database for accounts, entitlements, device lock, relay sessions, conversations, voice slots, and idempotent billing |
| auth | Supabase Auth (Email/Password + Google OAuth) | Managed JWT sessions, Google OAuth, and native integration with Postgres Row Level Security |
| payments | Stripe Checkout & Billing (web) + Google Play Billing (Android IAP, server-verified) | Industry-standard web subscriptions plus compliant Google Play IAP for mobile upgrades |
| cloud relay | Stateless Rust E2EE Relay nodes on Fly.io | Minimal-overhead WebSocket/UDP packet forwarding of AES-256-GCM frames near users across regions |
| email | Resend | Transactional verification, billing receipts, security revocation alerts, and GDPR deletion confirmations |
| background jobs | Vercel Cron / Trigger.dev | Scheduled cleanup for expired pairing invites, stale relay/upload sessions, and subscription grace periods |
| hosting | Vercel (Next.js Web/API) + Fly.io (Rust Relay) | Simple managed deployments at zero baseline traffic with low-latency regional relay scaling |

## Schema

Tables: 17 (see [schema.sql](file:///C:/Users/saoma/Desktop/dani-clone/replica/schema.sql)).
Access rules: PostgreSQL Row Level Security (`RLS`) enabled on every table (`auth.uid() = user_id` for user-owned rows; service-role-only access for `billing_webhook_events` and server-side webhook processing).
Hard DB constraints:
- Tier-bounded linked PC caps (`free=1`, `pro=2`, `premium=5`, `ultra=10`) and Personal Voice slot caps (`free=1`, `pro=2`, `premium=5`, `ultra=unlimited`) enforced inside a locked transaction (`SELECT ... FOR UPDATE` on `profiles`/`subscriptions`).
- `personal_voice_slots` enforces `raw_audio_deleted = true` check constraint so raw reference clips are never persisted after vector extraction.
- `kvm_peer_links` enforces `source_host_id <> target_host_id` and `unique (source_host_id, edge)` so two peers cannot collide on the same screen edge.
- `billing_webhook_events` enforces `unique (provider, external_event_id)` for strict webhook idempotency.

## API

### F01 — Pair Android device to Windows host over LAN QR

| method path | does | who | input | output | flow |
| --- | --- | --- | --- | --- | --- |
| `POST /local/v1/pairing/invite` | Create short-lived rotating LAN QR invite & X25519 ephemeral key | Windows Host UI | `{ ttl_sec }` | `{ invite_id, qr_payload, expires_at }` | F01 |
| `POST /local/v1/pairing/redeem` | Exchange scanned QR nonce + Android device public key for local pairing credential | Android Client (LAN) | `{ invite_id, nonce, device_name, pubkey_ed25519 }` | `{ host_id, session_token, host_pubkey }` | F01 |
| `DELETE /local/v1/devices/{deviceId}` | Revoke a locally paired Android device immediately | Windows Host UI | `deviceId` | `{ revoked: true }` | F01 / F07 |

### F02, F03, F04 — Live stream, input, virtual extended display, privacy curtain & audio

| method path | does | who | input | output | flow |
| --- | --- | --- | --- | --- | --- |
| `GET /local/v1/displays` | List physical monitors + virtual extended display status | Authenticated Client | — | `{ displays[], vdd_ready, max_tier_caps }` | F03 |
| `POST /local/v1/displays/virtual` | Spin up or tear down a HiDPI Virtual Extended Display | Authenticated Client | `{ enabled, width, height, refresh_hz, dpi_scale }` | `{ display_id, active_bounds }` | F03 |
| `POST /local/v1/privacy-curtain` | Toggle physical screen blanking on host (`SetWindowDisplayAffinity` / blackout overlay) | Authenticated Client / Host UI | `{ enabled }` | `{ privacy_active }` | F04 |
| `WS /local/v1/stream` | Bidirectional LAN session: E2EE H.264/HEVC video + Opus/PCM audio down; mouse/320ms-drag/trackpad/keyboard/stylus up | Authenticated Client | Auth header `X-Peer-Ticket` + E2EE handshake | Binary encrypted media & input frames | F02 / F03 / F04 |

### F05 — Account signup, profile & billing

| method path | does | who | input | output | flow |
| --- | --- | --- | --- | --- | --- |
| `POST /api/v1/auth/session` | Bootstrap user profile row after Supabase Auth signup/login | Authenticated User | JWT | `{ user, subscription }` | F05 |
| `GET /api/v1/account/overview` | Fetch tier, linked PCs, paired devices, voice slots, and active caps | Authenticated User | JWT | `{ profile, subscription, hosts[], devices[], voice_slots[] }` | F05 / F07 |
| `POST /api/v1/billing/stripe/checkout` | Create Stripe Checkout Session for Pro ($4.99), Premium ($9.99), or Ultra ($19.90) | Authenticated User | `{ tier, interval }` | `{ checkout_url }` | F05 |
| `POST /api/v1/billing/stripe/portal` | Create Stripe Customer Portal link for plan changes/cancellation | Authenticated User | JWT | `{ portal_url }` | F05 |
| `POST /api/v1/billing/google-play/verify` | Verify Android Google Play purchase token via Play Developer API and sync tier | Authenticated Android User | `{ purchase_token, product_id }` | `{ subscription, entitlement_ticket }` | F05 |

### F06 & F07 — Cloud host linking, Ed25519 tickets, E2EE 4G/5G Relay & Device Lock

| method path | does | who | input | output | flow |
| --- | --- | --- | --- | --- | --- |
| `POST /api/v1/hosts/register` | Link a Windows PC to user account (checks tier PC cap 1/2/5/10) | Authenticated Host | `{ name, hardware_fp_hash, os_platform, app_version }` | `{ host, entitlement_ticket }` | F06 |
| `POST /api/v1/hosts/{hostId}/entitlement` | Refresh short-lived Ed25519-signed offline-grace entitlement ticket | Authenticated Host | `{ hardware_fp_hash }` | `{ entitlement_ticket }` | F06 |
| `POST /api/v1/devices/register` | Register Android client public key fingerprint & bind Device Lock status | Authenticated Client | `{ device_name, platform, public_key_fp }` | `{ device }` | F07 |
| `POST /api/v1/devices/{deviceId}/revoke` | Revoke device immediately (returns HTTP 403 on all future checks & terminates relay tunnel) | Authenticated User | `{ reason }` | `{ revoked: true, terminated_sessions }` | F07 |
| `PATCH /api/v1/devices/{deviceId}/lock` | Toggle hardware-fingerprint Device Lock (Premium/Ultra gate) | Authenticated User | `{ enabled }` | `{ device }` | F07 |
| `POST /api/v1/relay/sessions` | Allocate E2EE Cloud Relay ticket for a Pro/Premium/Ultra host-client pair | Authenticated Client | `{ host_id, client_device_id, preferred_region }` | `{ session_id, relay_ws_url, relay_ticket }` | F06 |
| `WS /relay/v1/tunnel` | Zero-knowledge E2EE byte tunnel bridging host and mobile over 4G/5G (Fly.io Rust relay) | Host & Client | `X-Relay-Ticket` (Ed25519-signed) | Opaque AES-256-GCM frames | F06 |

### F08 & F09 — Multi-PC KVM mesh & GDPR deletion

| method path | does | who | input | output | flow |
| --- | --- | --- | --- | --- | --- |
| `GET /api/v1/kvm/mesh` | Get user's KVM peer layout & clipboard toggle (gated by Pro/Premium/Ultra rules) | Authenticated Host | JWT | `{ mesh, peers[] }` | F08 |
| `PUT /api/v1/kvm/mesh` | Update KVM peer edges (`top`/`right`/`bottom`/`left`) and transient clipboard setting | Authenticated Host | `{ enabled, clipboard_sync_enabled, peers[] }` | `{ mesh, peers[] }` | F08 |
| `POST /api/v1/account/delete` | Cancel active Stripe sub immediately, invalidate all relay/device tokens, and wipe user data | Authenticated User | `{ confirm_email }` | `{ deleted: true }` | F09 |

### F10 & F11 — Offline STT/TTS, Credential Redaction & Personal Voice Cloning

| method path | does | who | input | output | flow |
| --- | --- | --- | --- | --- | --- |
| `POST /local/v1/voice/transcribe` | Run local Whisper/ONNX speech-to-text across 7 languages | Authenticated Client / Host | `{ audio_wav_b64, lang }` | `{ text, lang, duration_ms }` | F10 |
| `POST /local/v1/voice/speak` | Synthesize neural TTS across 56 voices (redacts passwords/keys/tokens before speaking) & duck system audio | Host / MCP | `{ text, lang, voice_id, voice_slot_id }` | `{ audio_wav_b64, redacted_text }` | F10 |
| `POST /local/v1/voice/stop` | Stop active TTS playback immediately and restore ducked audio | Host / MCP | — | `{ stopped: true }` | F10 |
| `POST /local/v1/voice/clone` | Extract non-reversible speaker vector locally, enforce slot cap (1/2/5/unlimited), delete raw WAV | Host / Client | `{ slot_name, lang, reference_wav_b64 }` | `{ slot_id, embedding_sha256, raw_audio_deleted: true }` | F11 |

### F12 — Multi-Conversation Chat Sync & Tiered Chunked Media/Video Uploads

| method path | does | who | input | output | flow |
| --- | --- | --- | --- | --- | --- |
| `GET /local/v1/conversations` | List synced conversations sorted by pinned/updated | Authenticated Client | — | `{ conversations[] }` | F12 |
| `POST /local/v1/conversations` | Create, rename, pin, star, archive, or delete conversation | Authenticated Client | `{ action, conversation_id, title }` | `{ conversation }` | F12 |
| `POST /local/v1/conversations/{cid}/messages` | Send chat/voice turn routed via Dual-Brain (Local Agent or BYOK LLM API) | Authenticated Client | `{ text, lang, brain_source }` | `{ user_msg, assistant_msg }` | F10 / F12 |
| `POST /local/v1/media/init` | Start file/video upload enforcing tier byte limit (5 MB Free / 20 MB Pro / unlimited chunked Premium+) | Authenticated Client | `{ file_name, mime_type, total_bytes, sha256_hex }` | `{ upload_id, chunk_size }` | F12 |
| `POST /local/v1/media/chunk` | Upload one chunk by index | Authenticated Client | `{ upload_id, index, chunk_b64 }` | `{ uploaded_chunks }` | F12 |
| `POST /local/v1/media/complete` | Verify assembled SHA-256 and attach media to conversation | Authenticated Client | `{ upload_id }` | `{ media_id, sha256_hex, size_bytes }` | F12 |

### F13 & F14 — 13-Tool MCP Server, Zero-Steal UIA/Browser, Ed25519 Playbooks, Multi-IDE Linker & Workflows

| method path | does | who | input | output | flow |
| --- | --- | --- | --- | --- | --- |
| `POST /local/v1/mcp` | JSON-RPC 2.0 MCP endpoint (plus stdio `--mcp`) exposing 13 `bridge_*` tools | Local AI Agents | JSON-RPC `tools/list`, `tools/call` | JSON-RPC tool response | F13 |
| `GET /local/v1/playbooks` | List or lookup Ed25519-verified Web/App Playbooks (fail-closed signature verification) | Agent / Host UI | `?kind=web\|app&target=...` | `{ verified: true, playbooks[] }` | F14 |
| `POST /local/v1/playbooks/contribute` | Scrub anchors via strict zero-PII filter and stage contribution locally | Agent / Host UI | `{ kind, target, anchors }` | `{ staged: true, scrubbed_fields }` | F14 |
| `POST /local/v1/ide/link` | Auto-detect and install MCP/rule configs for 7 AI IDEs/CLIs (supports dry-run & target root) | Host UI / MCP | `{ ide_ids[], target_root, dry_run }` | `{ linked[] }` | F13 |
| `POST /local/v1/workflows` | Create, run, gate, or roll back multi-node visual AI workflow DAG | Host UI / Client | `{ action, graph_id, nodes, edges }` | `{ graph, run_status }` | F13 |

### Webhooks & Background Jobs

- **Webhooks in:**
  - `POST /api/v1/webhooks/stripe` — verifies `Stripe-Signature`, records idempotency key in `billing_webhook_events`, updates `subscriptions`, revokes stale `entitlement_tickets` on downgrade/cancel.
  - `POST /api/v1/webhooks/google-play` — verifies Pub/Sub OIDC token for Google Play Real-Time Developer Notifications (RTDN), verifies purchase state with Google Play API, updates `subscriptions`.
- **Webhooks out / Push control:**
  - Control Plane -> Fly.io Relay internal revocation webhook (`POST /internal/v1/kill-session`, signed HMAC) to drop active tunnels within <1s when a user revokes a device or deletes their account.
- **Jobs:**
  - `cleanup-expired-invites` (every 15 min) — deletes expired unredeemed `pairing_invites` and stale `media_upload_sessions`.
  - `expire-stale-relay-sessions` (every 5 min) — marks abandoned `relay_sessions` closed after missed heartbeats.
  - `reconcile-grace-subscriptions` (hourly) — downgrades `past_due`/`expired` subscriptions past grace window and rotates host entitlement caps.

## The parts that bite

- **Time zones:** All timestamps in Postgres and JWT/Ed25519 tickets are `timestamptz` UTC; billing renewal dates and trial expirations render in the user's local timezone only at the UI edge.
- **Idempotency:** Stripe and Google Play webhooks can arrive duplicated or out of order; `billing_webhook_events(provider, external_event_id)` rejects duplicates cleanly while comparing `provider_event_ts` before mutating subscription state.
- **Race conditions:** Two PCs registering concurrently on a 1-PC or 2-PC limit (or concurrent Personal Voice slots on Free/Pro/Premium) must acquire a row lock (`SELECT ... FOR UPDATE` on `profiles`) inside a transaction; mid-stream device revocation broadcasts a kill signal to Fly.io relay and returns HTTP `403`.
- **DXGI `ACCESS_LOST` & UAC Secure Desktop:** Resolution changes, fullscreen apps, and UAC prompts invalidate `IDXGIOutputDuplication` and isolate the input desktop; the Rust host catches `DXGI_ERROR_ACCESS_LOST`, re-acquires duplication with backoff, and supports an opt-in Windows service worker when elevated by the user.
- **LAN vs 4G/5G Relay failover & E2EE:** Every video/audio/input frame is encrypted end-to-end (X25519 key agreement + AES-256-GCM) between Host and Client before hitting WebSocket/UDP or the Fly.io relay, so relay servers never hold decryption keys or plaintext media.
- **Raw voice audio deletion & TTS redaction:** Voice cloning must extract the non-reversible mathematical speaker embedding in memory/temp and unlink raw reference audio immediately, and TTS must strip passwords, Bearer/API tokens, and credentials before speaking.
- **Ed25519 fail-closed Playbooks & zero-PII scrubbing:** Unsigned or tampered playbook manifests must fail closed, and UI anchor capture must strip emails, UUIDs, long digit IDs, and dangerous URI/command patterns (`javascript:`, `powershell`, `cmd.exe`).
- **GDPR deletion:** `POST /api/v1/account/delete` synchronously cancels active Stripe subscriptions, notifies Fly.io relay nodes to drop active tunnels, deletes Supabase Auth user + cascades `profiles` and all child tables (conversations, messages, voice slots, upload metadata), and logs an anonymous deletion metric without PII.

## Build order

1. **Vertical slice (proves core loops end-to-end across all 4 parallel workers):**
   - `w1-design-web`: `/replica-design` tokens + primitives + Web Portal `S13`–`S16` + `/preview-stream` + `/api/v1/*` backend.
   - `w2-win-host-relay`: Rust `crates/protocol` + `apps/host-windows` (`S01`–`S06`, DXGI/SendInput/VDD/Privacy/Audio/KVM) + `apps/relay` E2EE tunnel.
   - `w3-android-client`: Kotlin/Compose Android Client (`S07`–`S12`, MediaCodec, AudioTrack, 320ms drag/stylus, QR, Billing) + GitHub Actions APK CI.
   - `w4-voice-agent-mcp`: Python Voice/STT/TTS/Cloning (`S17`) + Chat/Chunked Media (`S18`) + 13-Tool MCP/Zero-Steal UIA/Ed25519 Playbooks (`S19`) + Multi-IDE Linker/Dual-Brain/DAG (`S20`).
2. **Integration & Cross-Subsystem Must-Haves:**
   - Merge all 4 worktrees into `main`, wire Android `S17`/`S18` Voice & Chat views + Host bridge routes, verify cross-process browser/host/relay integration, and update `replica/features.csv`.
3. **QA, Parity, Market & Rebrand (`/replica-test` -> `/replica-diff` -> `/replica-entrepreneur` -> `/replica-brand`):**
   - Full Playwright E2E + Rust + Python + Android checks; parity report; real public review research + top market gap fixes; naming/palette/logo brief/voice guide + `sweep.py` clean gate.
4. **Launch & Deploy Preflight (`/replica-launch` -> `/replica-deploy`):**
   - Landing page copy in brand voice, pricing alignment, Google Play `listing.json` passing `listing.py`, production preflight checklist (`replica/deploy.md`).
