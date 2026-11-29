# Recon map: Hey Dani — Remote Desktop & Extended Display slice (Windows Desktop Host + Android Client + Commercial Web Portal)

Scope: Slice B — Low-latency hardware-accelerated Remote Desktop & Virtual Extended Display (H.264/HEVC video, low-latency PC audio, touch/trackpad/pinned keyboard/stylus input, privacy screen blanking, multi-monitor & virtual display, multi-PC KVM mouse/keyboard/clipboard sharing) plus the commercial SaaS layer (Account, E2EE 4G/5G Cloud Relay, Free/Pro/Premium/Ultra tiers, Device Lock, Billing, Brand, Landing Page & Store Listing).
For: Commercial multi-tier SaaS product rebuilt clean-room from public specifications across all 11 Replica stages.
Date: 2026-11-29

> Clean-room & Terms boundary: All observations below come strictly from public `heydani.me` pages (marketing overview, pricing tiers, public setup/pairing guides, terms of service, privacy policy, and public account portal documentation). Zero source code, zero binary internals, zero private endpoints, and zero copyrighted assets or copy are carried over.

## Sources

| # | source | URL | notes |
| --- | --- | --- | --- |
| 1 | Marketing site & features overview | https://heydani.me/ | Core positioning, local-first privacy, Remote Desktop, Extended Display, KVM overview |
| 2 | Pricing & tier matrix | https://heydani.me/ (Pricing section) | Free ($0), Pro ($4.99/mo), Premium ($9.99/mo), Ultra ($19.90/mo) caps & feature gates |
| 3 | Setup, pairing & remote control docs | https://heydani.me/ (Docs / Guide section) | QR pairing, Windows/Android setup, 320ms hold-drag, pinned keyboard, trackpad/touch, privacy blanking |
| 4 | Terms of Service | https://heydani.me/ (Terms section) | Subscription rules, E2EE relay scope, Device Lock & revocation terms, user responsibilities |
| 5 | Privacy Policy | https://heydani.me/ (Privacy section) | Local-only media/screen processing, transient in-memory clipboard, zero plaintext cloud retention, deletion rights |
| 6 | Account & Billing Portal docs | https://heydani.me/ (Account / Checkout section) | Email & Google sign-in, linked PCs list, App Store/Google Play/Web billing, permanent account deletion |
| 7 | Android distribution channel | https://heydani.me/ (Google Play Closed Beta / APK reference) | Android Remote Desktop & Extended Display capabilities, mobile permissions |

## Core loop

Pair a Windows host PC with an Android device (via LAN QR scan or signed-in cloud account) and stream a low-latency hardware-accelerated desktop or virtual extended display with PC audio, touch/trackpad/stylus input, and host privacy blanking over local LAN or an end-to-end encrypted 4G/5G cloud relay.

## Screens

| ID | screen | route / how to reach | purpose | key components | states seen |
| --- | --- | --- | --- | --- | --- |
| S01 | Host Onboarding & Permissions | Windows App first launch | Accept terms, select initial mode (LAN-only free vs Cloud Account), check GPU encoder & virtual display readiness | Stepper, capability badge list, terms checkbox, primary CTA | empty, loading, filled, error, permission_denied |
| S02 | Host Dashboard & Connection Status | Windows App `/` (home) | Show host online state, current transport (LAN / Relay), active viewer count, quick toggles | Status card, live bandwidth/FPS pill, privacy curtain toggle, active session banner, disconnect button | empty, loading, filled, offline, error |
| S03 | QR Pairing & Paired Devices | Windows App `/pairing` | Generate rotating LAN QR code + pairing code; list paired Android devices with lock/revoke controls | QR canvas, copyable peer code, device list table, revoke/lock action buttons | empty, loading, filled, error, plan_gated |
| S04 | Monitors & Virtual Extended Display | Windows App `/displays` | Enumerate physical monitors, enable/disable HiDPI Virtual Extended Display, set resolution/Hz & mixed-DPI layout | Monitor layout canvas, VDD install/enable card, resolution & DPI dropdowns | empty, loading, filled, permission_denied, error, plan_gated |
| S05 | Multi-PC KVM Edge Layout | Windows App `/kvm` | Configure 2-way mouse, keyboard, and transient clipboard sharing across linked Windows PCs and screen edges | Drag-and-drop 4-edge monitor arrange grid, peer invite modal, clipboard sync toggle | empty, filled, offline, error, plan_gated |
| S06 | Host Security & Preferences | Windows App `/settings` | Configure auto-start, optional UAC/lock-screen system service, default privacy blanking, Device Lock, account link | Toggle switches, UAC elevation prompt trigger, tier status card, sign-in/out button | filled, loading, permission_denied, error, plan_gated |
| S07 | Android Welcome & Permissions | Android first launch | Explain local-first privacy and request Camera (QR), Local Network, and optional Microphone/Audio permissions | Onboarding pager, permission cards, skip/grant actions | empty, filled, permission_denied |
| S08 | Android Host Discovery & QR Scanner | Android `/hosts` | Discover LAN hosts automatically, scan host QR code, or pick cloud-linked PCs for 4G/5G relay | Host status cards (LAN/Relay badge), CameraX QR viewfinder, manual IP/code sheet | empty, loading, filled, offline, error, permission_denied |
| S09 | Live Remote Stream & Floating Bar | Android `/stream/{hostId}` | Full-screen hardware-decoded desktop/extended view with movable floating shortcut bar | Video surface, floating pill bar, pinned Show/Hide Keyboard toggle, quick privacy/audio/monitor buttons | loading, filled, offline/reconnecting, error |
| S10 | Input Mode & Stream Quality Drawer | Android overlay from S09 | Switch Touch vs Trackpad vs Stylus, adjust resolution/FPS/codec (1080p30 to 4K120 4:4:4), hotkey bar | Segmented input mode selector, bitrate/FPS/chroma sliders, tier lock badges | filled, error, plan_gated |
| S11 | Android Monitor Switcher & Virtual Display | Android overlay from S09 | Switch active physical monitor or request virtual extended display spin-up from mobile | Monitor thumbnail/pill list, virtual display toggle, extend vs mirror selector | loading, filled, error, plan_gated |
| S12 | Android Settings & Plan Upgrade | Android `/settings` | View paired devices, manage account sync, purchase Pro/Premium via Google Play or open web upgrade | Profile summary, subscription tier card, Google Play purchase sheet, logout | empty, loading, filled, error, plan_gated |
| S13 | Marketing Landing Page & Pricing | Web `/` & `/pricing` | Present value proposition, E2EE security summary, download links (Win/Android), and 4-tier pricing comparison | Hero CTA, feature grid, interactive 4-tier pricing table, FAQ, legal links | filled, loading, error |
| S14 | Web Auth (Sign Up / Sign In) | Web `/login` & `/signup` | Authenticate users via email/password or Google OAuth and issue account tokens | Email/password form, Google OAuth button, password reset link, validation errors | empty, loading, filled, error |
| S15 | Web Account Dashboard | Web `/dashboard` | Manage linked PCs (1/2/5/10 cap), paired client devices, Device Lock keys, and immediate revocation | Host PC table, Device Lock toggle, revoke modal, relay status summary | empty, loading, filled, error, plan_gated |
| S16 | Web Checkout, Billing & Account Deletion | Web `/billing` & `/account` | Subscribe/upgrade/downgrade (Pro/Premium/Ultra), view invoices, edit profile, permanently delete account | Plan switcher, Stripe Checkout redirect, invoice list, danger-zone delete confirmation | empty, loading, filled, error |

## Flows

```
F01 Pair Android device to Windows host over LAN QR
    S03 (display QR) -> S07 (grant camera/LAN) -> S08 (scan QR) -> S09 (connected stream)
    happy path clicks: 4
    edge: expired QR token, LAN firewall blocks port, device on cellular instead of Wi-Fi, camera permission denied

F02 Remote desktop interaction (touch, 320ms hold-drag, trackpad, pinned keyboard, stylus)
    S09 (live stream) -> S10 (select input mode / toggle pinned keyboard) -> S09 (interact without viewport jump)
    happy path clicks: 2
    edge: UAC secure desktop appears on host, two-finger drag interrupted by OS gesture, stylus pressure requested on Free/Pro/Premium tier

F03 Spin up & use Virtual Extended Display
    S04 (enable Virtual Display Driver) -> S08 (connect) -> S11 (select virtual monitor) -> S09 (render extended desktop)
    happy path clicks: 4
    edge: virtual display driver not installed yet, host lacks admin permission for driver install, resolution/Hz exceeds tier cap

F04 Privacy screen blanking & low-latency PC audio toggle
    S09 (tap privacy / audio toggle in floating bar) -> S02 (host screen blanked / audio streamed)
    happy path clicks: 2
    edge: host Windows version/display rejects blanking curtain, host audio muted or virtual audio sink missing

F05 Account signup & tier upgrade (Web or Android)
    S13 (pick tier) -> S14 (sign up / Google OAuth) -> S16 (Stripe Checkout) or S12 (Google Play Billing) -> S15 (updated tier active)
    happy path clicks: 5
    edge: webhook delayed after payment success, user already owns active mobile subscription, PC count exceeds downgraded tier limit

F06 Connect over 4G/5G E2EE Cloud Relay
    S06 (link PC to account) -> S08 (select host off-LAN) -> S15/cloud relay session -> S09 (E2EE stream via relay)
    happy path clicks: 3
    edge: Free tier attempts 4G/5G relay (plan_gated), relay session drops when switching Wi-Fi to 5G (auto-reconnect), offline host PC

F07 Device Lock & instant device revocation
    S15 or S03 (enable Device Lock / click Revoke on lost phone) -> revoked device gets HTTP 403 -> S09 (active session terminated)
    happy path clicks: 3
    edge: revoking while stream is mid-flight, re-pairing a previously revoked device requires fresh QR scan

F08 Multi-PC KVM mouse, keyboard & transient clipboard sharing
    S05 (invite peer PC & assign screen edge) -> move cursor across edge -> peer PC receives mouse/keys & clipboard
    happy path clicks: 4
    edge: cross-OS or >2 PC layout gated by tier, clipboard payload exceeds transient buffer limit, peer temporarily unreachable

F09 Permanent GDPR account & device data deletion
    S16 (Account Settings -> Delete Account) -> confirm email/re-auth -> all account rows, PCs & billing links wiped
    happy path clicks: 4
    edge: active Stripe subscription needs immediate cancellation before purge, active relay tokens must be invalidated at once
```

## Components

| component | variants | states | used on |
| --- | --- | --- | --- |
| Button | primary, secondary, ghost, danger | default, hover, focus-visible, disabled, loading | S01-S16 |
| StatusBadge | online-lan, online-relay, offline, plan-locked, error | default | S02, S03, S08, S09, S15 |
| TierGateBanner | pro, premium, ultra | visible, dismissed | S04, S05, S06, S10, S11, S12, S15 |
| QrCard | standard, expired-refresh | loading, ready, expired, error | S03 |
| DeviceRow | mobile-client, host-pc, locked-device, revoked | default, selected, loading, error | S03, S15 |
| MonitorLayoutGrid | physical-only, with-virtual, kvm-4-edge | default, dragging, active, error | S04, S05, S11 |
| FloatingControlBar | collapsed-pill, expanded-bar | default, dragging, pinned-kb-open | S09 |
| QualitySliderGroup | resolution-fps, bitrate, chroma-444 | default, disabled, plan-gated | S10 |
| AuthForm | email-signin, email-signup, oauth | empty, valid, submitting, error | S14 |
| PricingTierCard | free, pro, premium, ultra | default, current-plan, highlighted, loading | S12, S13, S16 |
| ConfirmModal | revoke-device, delete-account, uac-install | closed, open, confirming, error | S03, S04, S15, S16 |
| Toast | info, success, warning, error | entering, visible, dismissing | S01-S16 |

## Inferred data model

```
User  id, email, display_name, auth_provider (email | google), created_at, deleted_at
      evidence: S14 signup/login, S16 profile & account deletion, Account Portal public docs
      confidence: high

Subscription  id, user_id, tier (free | pro | premium | ultra), provider (stripe | google_play | none),
              provider_customer_id, provider_sub_id, status (active | past_due | canceled | expired),
              price_cents, currency, current_period_end, created_at
              evidence: S13 pricing table ($0, $4.99, $9.99, $19.90), S16 billing docs
              confidence: high

EntitlementTicket  id, user_id, host_id, tier, max_pcs, max_res_w, max_res_h, max_fps,
                   allow_relay, allow_444_stylus, allow_device_lock, kvm_mode (none | same_os_2 | cross_os_2 | multi_4edge),
                   issued_at, expires_at, signature_ed25519
                   evidence: Public E2EE & Security docs mentioning short-lived Ed25519-signed tickets
                   confidence: medium

HostMachine  id, user_id, name, hardware_fp_hash, os_platform (windows), app_version,
             monitors_count, vdd_installed, uac_service_enabled, relay_online, last_seen_at
             evidence: S02, S04, S06, S15 linked PCs cap (1/2/5/10 PCs)
             confidence: high

ClientDevice  id, user_id, host_id (nullable for account-wide), device_name, platform (android),
              public_key_fp, device_lock_enforced, status (active | revoked), last_seen_at
              evidence: S03 paired devices, S15 Device Lock & immediate HTTP 403 revocation
              confidence: high

PairingInvite  id, host_id, nonce, lan_addrs_json, host_public_key, expires_at, consumed_at
               evidence: S03 QR pairing flow, docs QR scan
               confidence: medium

RelaySession  id, user_id, host_id, client_device_id, region, transport (ws | udp),
              status (pending | active | closed), started_at, ended_at
              evidence: S08/S09 cloud relay 4G/5G flow, Privacy Policy E2EE relay notes
              confidence: medium

VirtualDisplayProfile  id, host_id, label, width, height, refresh_hz, dpi_scale, active
                       evidence: S04, S11 virtual extended display configuration
                       confidence: medium

KvmMeshConfig  id, user_id, enabled, clipboard_sync_enabled, edge_map_json, updated_at
               evidence: S05 multi-PC 4-edge KVM & transient clipboard docs
               confidence: medium

KvmPeerLink  id, mesh_id, source_host_id, target_host_id, edge (top | right | bottom | left), status (pending | active | revoked)
             evidence: S05 peer invite & edge assignment
             confidence: guess

AuditEvent  id, user_id, host_id, client_device_id, event_type, metadata_json, created_at
            evidence: S15 revocation, billing & security audit trail
            confidence: medium
```

Relationships: `User 1-1 Subscription`, `User 1-n HostMachine`, `User 1-n ClientDevice`, `HostMachine 1-n PairingInvite`, `HostMachine 1-n VirtualDisplayProfile`, `HostMachine 1-n RelaySession`, `ClientDevice 1-n RelaySession`, `User 1-1 KvmMeshConfig`, `KvmMeshConfig 1-n KvmPeerLink`, `User 1-n EntitlementTicket`.

## Feature matrix

See `features.csv`. Must: 16, should: 10, could: 6, skip: 6 (32 scored features, 6 explicit out-of-scope skips).

## Out of scope (cannot or should not be cloned)

- Voice STT (Whisper), neural TTS (56 voices), and Personal Voice Cloning (excluded: outside Slice B Remote Desktop & Extended Display scope).
- AI Agent MCP Server & IDE/CLI Hook Bridge (excluded: outside Slice B scope).
- macOS/Linux desktop hosts and iOS client (excluded from initial Windows Host + Android Client commercial release).
- Original brand assets, name, color trade dress, copy, curated playbooks, and existing user/affiliate network (clean-room rebuild writes everything original).

## Size

Screens 16, flows 9, entities 11. Hard parts: (1) sub-50ms hardware screen capture, H.264/HEVC encoding/decoding, and adaptive jitter recovery on Windows + Android; (2) Windows Virtual Extended Display driver integration, mixed-DPI stitching, and UAC Secure Desktop / lock-screen input continuity; (3) zero-knowledge E2EE 4G/5G cloud relay with seamless LAN-to-Relay failover, Ed25519 offline-grace entitlements, and instant Device Lock revocation. Size: L (build thin LAN vertical slice first, then tier/relay/commercial layers).
