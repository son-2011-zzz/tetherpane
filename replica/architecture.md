# Architecture: Remote Desktop & Extended Display SaaS (clean-room rebuild of Hey Dani Slice B)

## Stack

| layer | choice | why |
| --- | --- | --- |
| windows host core | Rust (`windows` crate: DXGI Desktop Duplication, Media Foundation H.264/HEVC, WASAPI loopback, Win32 `SendInput` & `SetWindowDisplayAffinity`, Virtual-Display-Driver hook) | Zero-GC sub-frame latency, native Win32/DXGI memory safety, and `rustc`/`cargo` is already installed locally |
| windows host UI | Tauri v2 (React + TypeScript + Tailwind CSS) | Lightweight native Windows tray/shell wrapping our Rust core while sharing UI design tokens with the web portal |
| android client | Kotlin + Jetpack Compose + Android `MediaCodec` (`SurfaceView`) + `AudioTrack` + CameraX (plus Next.js browser viewer for vertical-slice smoke testing) | Direct hardware H.264/HEVC decode on Android with native touch/320ms-drag/stylus gesture fidelity; requires JDK 17 + Android SDK (local or GitHub Actions CI) |
| web portal & landing | Next.js (App Router) + TypeScript + Tailwind CSS | SSR landing page, SEO pricing/store pages, and authenticated dashboard/billing in one codebase |
| database & ORM | PostgreSQL (Supabase or Neon) + Drizzle ORM | Single relational database for accounts, entitlements, device lock, relay sessions, and idempotent billing |
| auth | Supabase Auth (Email/Password + Google OAuth) | Managed JWT sessions, Google OAuth, and native integration with Postgres Row Level Security |
| payments | Stripe Checkout & Billing (web) + Google Play Billing (Android IAP, server-verified) | Industry-standard web subscriptions plus compliant Google Play IAP for mobile upgrades |
| cloud relay | Stateless Rust E2EE Relay nodes on Fly.io | Minimal-overhead WebSocket/UDP packet forwarding of AES-256-GCM frames near users across regions |
| email | Resend | Transactional verification, billing receipts, security revocation alerts, and GDPR deletion confirmations |
| background jobs | Vercel Cron / Trigger.dev | Scheduled cleanup for expired pairing invites, stale relay sessions, and subscription grace periods |
| hosting | Vercel (Next.js Web/API) + Fly.io (Rust Relay) | Simple managed deployments at zero baseline traffic with low-latency regional relay scaling |

## Schema

Tables: 12 (see [schema.sql](file:///C:/Users/saoma/Desktop/dani-clone/replica/schema.sql)).
Access rules: PostgreSQL Row Level Security (`RLS`) enabled on every table (`auth.uid() = user_id` for user-owned rows; service-role-only access for `billing_webhook_events` and server-side webhook processing).
Hard DB constraints:
- Tier-bounded linked PC caps (`free=1`, `pro=2`, `premium=5`, `ultra=10`) enforced inside a serializable/locked transaction (`SELECT ... FOR UPDATE` on `profiles`/`subscriptions`) before inserting into `hosts`.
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
| `GET /api/v1/account/overview` | Fetch tier, linked PCs, paired devices, and active caps | Authenticated User | JWT | `{ profile, subscription, hosts[], devices[] }` | F05 / F07 |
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

### Webhooks & Background Jobs

- **Webhooks in:**
  - `POST /api/v1/webhooks/stripe` — verifies `Stripe-Signature`, records idempotency key in `billing_webhook_events`, updates `subscriptions`, revokes stale `entitlement_tickets` on downgrade/cancel.
  - `POST /api/v1/webhooks/google-play` — verifies Pub/Sub OIDC token for Google Play Real-Time Developer Notifications (RTDN), verifies purchase state with Google Play API, updates `subscriptions`.
- **Webhooks out / Push control:**
  - Control Plane -> Fly.io Relay internal revocation webhook (`POST /internal/v1/kill-session`, signed HMAC) to drop active tunnels within <1s when a user revokes a device or deletes their account.
- **Jobs:**
  - `cleanup-expired-invites` (every 15 min) — deletes expired unredeemed `pairing_invites`.
  - `expire-stale-relay-sessions` (every 5 min) — marks abandoned `relay_sessions` closed after missed heartbeats.
  - `reconcile-grace-subscriptions` (hourly) — downgrades `past_due`/`expired` subscriptions past grace window and rotates host entitlement caps.

## The parts that bite

- **Time zones:** All timestamps in Postgres and JWT/Ed25519 tickets are `timestamptz` UTC; billing renewal dates and trial expirations render in the user's local timezone only at the UI edge.
- **Idempotency:** Stripe and Google Play webhooks can arrive duplicated or out of order; `billing_webhook_events(provider, external_event_id)` rejects duplicates cleanly while comparing `provider_event_ts` before mutating subscription state.
- **Race conditions:** Two PCs registering concurrently on a 1-PC or 2-PC limit must acquire a row lock (`SELECT ... FOR UPDATE` on `profiles`) inside a transaction; similarly, mid-stream device revocation immediately broadcasts a kill signal to the Fly.io relay and returns HTTP `403` on the next ticket/heartbeat check.
- **DXGI `ACCESS_LOST` & UAC Secure Desktop:** Resolution changes, fullscreen apps, and UAC prompts invalidate `IDXGIOutputDuplication` and isolate the input desktop; the Rust host must catch `DXGI_ERROR_ACCESS_LOST`, re-acquire duplication with exponential backoff, and optionally run a Windows `LocalSystem` worker (`OpenInputDesktop`) when the user opts into UAC/lock-screen continuity.
- **LAN vs 4G/5G Relay failover & E2EE:** Every video/audio/input frame is encrypted end-to-end (X25519 key agreement + AES-256-GCM) between Host and Client before hitting WebSocket/UDP or the Fly.io relay, so relay servers never hold decryption keys or plaintext media. Adaptive bitrate + IDR keyframe requests smooth Wi-Fi-to-5G handoffs.
- **Offline-grace entitlements:** Hosts cache a short-lived (e.g., 24h) Ed25519-signed `EntitlementTicket` locally so brief internet drops do not lock out paid LAN streaming or virtual displays, while still enforcing hardware fingerprint binding.
- **Rate limits & upload/clipboard bounds:** QR pairing redemption and auth endpoints enforce per-IP and per-device backoff; transient KVM clipboard sync enforces a strict in-memory size cap (e.g., 2 MB) with zero disk or cloud persistence.
- **GDPR deletion:** `POST /api/v1/account/delete` synchronously cancels active Stripe subscriptions, notifies Fly.io relay nodes to drop active tunnels, deletes Supabase Auth user + cascades `profiles` and all child tables, and logs an anonymous deletion metric without PII.

## Build order

1. **Vertical slice (proves the core loop end-to-end):**
   - Screens: `S02` (minimal host toggle), `S09` (minimal remote canvas + pointer/keyboard).
   - Components/Code: Rust DXGI capture + MFPlat/OpenH264 H.264 encoder + LAN WebSocket streamer + Win32 `SendInput`, paired with a minimal Android/browser H.264 player sending mouse & keyboard events.
2. **Must-haves (by area):**
   - **Pairing & LAN (`F01`):** `S01`, `S03`, `S07`, `S08`, X25519+AES-GCM QR handshake, `pairing_invites`, `client_devices`.
   - **Android Viewer & Input (`F02`, `F04`):** `S09`, `S10`, hardware `MediaCodec` + WASAPI `AudioTrack`, 320ms hold-drag + 2-finger drag + Trackpad + pinned keyboard + Privacy Curtain (`SetWindowDisplayAffinity`).
   - **Displays (`F03`):** `S04`, `S11`, physical monitor switching + Virtual Extended Display driver orchestration.
   - **Commercial SaaS, Relay & Billing (`F05`, `F06`, `F09`):** `S13`, `S14`, `S15`, `S16`, Supabase Auth, Drizzle schema + RLS, Stripe Checkout + webhook, Ed25519 entitlement tickets, Fly.io E2EE Relay (`relay_sessions`), GDPR account deletion.
3. **Should-haves & Could-haves:**
   - **Tier Performance & Device Lock (`F07`):** `S06`, `S12`, 2K60 / 4K60 / 4K120 4:4:4 profiles, Device Lock hardware-fp enforcement + HTTP 403 instant revocation, Google Play Billing + RTDN, Windows optional UAC service mode.
   - **Stylus & Multi-PC KVM (`F08`):** `S05`, Wacom/stylus pressure+tilt forwarding, 2-PC same-OS & up-to-10-PC 4-edge KVM mesh (`kvm_meshes`, `kvm_peer_links`), mixed-DPI stitching, transient clipboard sync.
4. **Fixes, Rebrand, Launch & Deploy:**
   - `/replica-entrepreneur` market & review gap fixes, `/replica-brand` naming/palette/sweep (`sweep.py`), `/replica-launch` landing page + Play Store listing (`listing.py`), `/replica-deploy` preflight & production rollout.
