# Recon map: Hey Dani — Full Suite (Windows Desktop Host + Android Client + Commercial Web Portal)

Scope: Full public feature suite covering:
1. Low-latency hardware-accelerated Remote Desktop & Virtual Extended Display (H.264/HEVC video, low-latency PC audio, touch/trackpad/pinned keyboard/stylus input, privacy screen blanking, multi-monitor & virtual display, multi-PC KVM mouse/keyboard/transient clipboard sharing);
2. Local-first Multilingual Voice & Personal Voice Cloning (offline Whisper/ONNX STT & 56 neural TTS voices across 7 languages, credential redaction, non-reversible local speaker embeddings with immediate raw-audio purge, auto-ducking & passive wake control);
3. Synced Multi-Conversation Chat & Tiered Chunked Media/Video Uploads (5 MB Free / 20 MB Pro / unlimited chunked Premium+);
4. Local 13-Tool AI Agent Bridge (MCP server, Zero-Steal Ghost Pointer UIA/OCR & browser control, Ed25519-verified Web/App Playbooks with zero-PII drift scrubbing, 1-click Multi-IDE Auto-Linker, Dual-Brain Agent vs BYOK LLM routing, and multi-node workflow graph);
5. Commercial SaaS layer (Account, E2EE 4G/5G Cloud Relay, Free/Pro/Premium/Ultra tiers, Device Lock, Stripe & Google Play Billing, Brand, Landing Page & Store Listing across all 11 Replica steps).

For: Commercial multi-tier SaaS product rebuilt clean-room from public specifications across all 11 Replica stages.
Date: 2026-11-29

> Clean-room & Terms boundary: All observations below come strictly from public `heydani.me` pages (marketing overview, pricing tiers, public setup/pairing/MCP guides, terms of service, privacy policy, and public account portal documentation). Zero source code, zero binary internals, zero private endpoints, and zero copyrighted assets or copy are carried over.

## Sources

| # | source | URL | notes |
| --- | --- | --- | --- |
| 1 | Marketing site & full suite overview | https://heydani.me/ | Local-first voice, AI agent MCP bridge, Remote Desktop, Extended Display, KVM overview |
| 2 | Pricing & tier matrix | https://heydani.me/ (Pricing section) | Free ($0), Pro ($4.99/mo), Premium ($9.99/mo), Ultra ($19.90/mo) caps for PCs, media size, voice slots, stream FPS/res, KVM |
| 3 | Setup, pairing & remote control docs | https://heydani.me/ (Docs / Guide section) | QR pairing, Windows/Android setup, 320ms hold-drag, pinned keyboard, trackpad/touch, privacy blanking |
| 4 | Voice, MCP & Multi-IDE integration docs | https://heydani.me/ (Agent / MCP section) | 13-tool MCP bridge, Claude Code/Cursor/Windsurf/Codex/Antigravity/Gemini CLI/OpenCode setup, 56 voices, 7 languages |
| 5 | Terms of Service | https://heydani.me/ (Terms section) | Subscription rules, E2EE relay scope, Device Lock & revocation terms, user responsibilities |
| 6 | Privacy Policy | https://heydani.me/ (Privacy section) | Local-only STT/TTS, raw audio purge for voice cloning, transient in-memory clipboard, zero plaintext cloud retention, deletion rights |
| 7 | Account & Billing Portal docs | https://heydani.me/ (Account / Checkout section) | Email & Google sign-in, linked PCs list, App Store/Google Play/Web billing, permanent account deletion |
| 8 | Android distribution channel | https://heydani.me/ (Google Play Closed Beta / APK reference) | Android Remote Desktop, Voice, Chat & Extended Display capabilities, mobile permissions |

## Core loop

Pair a Windows host PC with an Android device (via LAN QR scan or signed-in cloud account) to talk or chat hands-free with your local AI agents using offline STT/TTS and personal voice cloning, run 13-tool Zero-Steal UIA/browser playbooks across connected IDEs, and stream a low-latency hardware-accelerated desktop or virtual extended display with PC audio and privacy blanking over LAN or E2EE 4G/5G cloud relay.

## Screens

| ID | screen | route / how to reach | purpose | key components | states seen |
| --- | --- | --- | --- | --- | --- |
| S01 | Host Onboarding & Permissions | Windows App first launch | Accept terms, select initial mode (LAN-only free vs Cloud Account), check GPU encoder, audio & virtual display readiness | Stepper, capability badge list, terms checkbox, primary CTA | empty, loading, filled, error, permission_denied |
| S02 | Host Dashboard & Connection Status | Windows App `/` (home) | Show host online state, current transport (LAN / Relay), active viewer count, voice/agent status, quick toggles | Status card, live bandwidth/FPS pill, privacy curtain toggle, active session banner, disconnect button | empty, loading, filled, offline, error |
| S03 | QR Pairing & Paired Devices | Windows App `/pairing` | Generate rotating LAN QR code + pairing code; list paired Android devices with lock/revoke controls | QR canvas, copyable peer code, device list table, revoke/lock action buttons | empty, loading, filled, error, plan_gated |
| S04 | Monitors & Virtual Extended Display | Windows App `/displays` | Enumerate physical monitors, enable/disable HiDPI Virtual Extended Display, set resolution/Hz & mixed-DPI layout | Monitor layout canvas, VDD install/enable card, resolution & DPI dropdowns | empty, loading, filled, permission_denied, error, plan_gated |
| S05 | Multi-PC KVM Edge Layout | Windows App `/kvm` | Configure 2-way mouse, keyboard, and transient clipboard sharing across linked Windows PCs and screen edges | Drag-and-drop 4-edge monitor arrange grid, peer invite modal, clipboard sync toggle | empty, filled, offline, error, plan_gated |
| S06 | Host Security & Preferences | Windows App `/settings` | Configure auto-start, optional UAC/lock-screen system service, default privacy blanking, Device Lock, audio auto-ducking & account link | Toggle switches, UAC elevation prompt trigger, tier status card, sign-in/out button | filled, loading, permission_denied, error, plan_gated |
| S07 | Android Welcome & Permissions | Android first launch | Explain local-first privacy and request Camera (QR), Local Network, and Microphone permissions | Onboarding pager, permission cards, skip/grant actions | empty, filled, permission_denied |
| S08 | Android Host Discovery & QR Scanner | Android `/hosts` | Discover LAN hosts automatically, scan host QR code, or pick cloud-linked PCs for 4G/5G relay | Host status cards (LAN/Relay badge), CameraX QR viewfinder, manual IP/code sheet | empty, loading, filled, offline, error, permission_denied |
| S09 | Live Remote Stream & Floating Bar | Android `/stream/{hostId}` | Full-screen hardware-decoded desktop/extended view with movable floating shortcut bar | Video surface, floating pill bar, pinned Show/Hide Keyboard toggle, quick privacy/audio/monitor/voice buttons | loading, filled, offline/reconnecting, error |
| S10 | Input Mode & Stream Quality Drawer | Android overlay from S09 | Switch Touch vs Trackpad vs Stylus, adjust resolution/FPS/codec (1080p30 to 4K120 4:4:4), hotkey bar | Segmented input mode selector, bitrate/FPS/chroma sliders, tier lock badges | filled, error, plan_gated |
| S11 | Android Monitor Switcher & Virtual Display | Android overlay from S09 | Switch active physical monitor or request virtual extended display spin-up from mobile | Monitor thumbnail/pill list, virtual display toggle, extend vs mirror selector | loading, filled, error, plan_gated |
| S12 | Android Settings & Plan Upgrade | Android `/settings` | View paired devices, manage account sync, purchase Pro/Premium via Google Play or open web upgrade | Profile summary, subscription tier card, Google Play purchase sheet, logout | empty, loading, filled, error, plan_gated |
| S13 | Marketing Landing Page & Pricing | Web `/` & `/pricing` | Present value proposition, full suite overview, E2EE security summary, downloads (Win/Android), and 4-tier pricing | Hero CTA, feature grid, interactive 4-tier pricing table, FAQ, legal links | filled, loading, error |
| S14 | Web Auth (Sign Up / Sign In) | Web `/login` & `/signup` | Authenticate users via email/password or Google OAuth and issue account tokens | Email/password form, Google OAuth button, password reset link, validation errors | empty, loading, filled, error |
| S15 | Web Account Dashboard | Web `/dashboard` | Manage linked PCs (1/2/5/10 cap), paired client devices, Device Lock keys, and immediate revocation | Host PC table, Device Lock toggle, revoke modal, relay status summary | empty, loading, filled, error, plan_gated |
| S16 | Web Checkout, Billing & Account Deletion | Web `/billing` & `/account` | Subscribe/upgrade/downgrade (Pro/Premium/Ultra), view invoices, edit profile, permanently delete account | Plan switcher, Stripe Checkout redirect, invoice list, danger-zone delete confirmation | empty, loading, filled, error |
| S17 | Voice & Personal Voice Cloning Studio | Host & Android `/voice` | Choose from 56 neural voices across 7 languages, configure offline STT & auto-ducking, clone Personal Voice (1/2/5/unlimited slots) with raw-audio purge | Language/voice picker, audio sample recorder/uploader, embedding status badge, slot cap indicator | empty, loading, filled, error, permission_denied, plan_gated |
| S18 | Multi-Conversation Chat & Chunked Media Hub | Host & Android `/chat` | Sync multi-conversation history (pin/star/archive/rename), send text/voice/photo/file/chunked video (5 MB / 20 MB / unlimited) | Conversation sidebar, message stream, voice push-to-talk & hotword bar, chunked upload progress bar | empty, loading, filled, offline, error, plan_gated |
| S19 | AI Agent MCP & Verified Playbooks Console | Host `/mcp` & `/playbooks` | Inspect 13-tool local MCP server status, browse Ed25519-verified Web/App Playbooks, review zero-PII anchor contributions & Zero-Steal UIA toggles | Tool inventory list, Playbook verification badge, PII scrubber preview, browser/UIA test panel | empty, loading, filled, error |
| S20 | Multi-IDE Auto-Linker & Workflow Graph | Host `/agents` & `/workflows` | Detect & 1-click link 7 AI IDEs/CLIs, switch Dual-Brain (Local Agent vs BYOK LLM API), and orchestrate multi-node agent DAGs | IDE detection cards, 1-click link CTA, Brain mode switch, interactive DAG node/edge canvas | empty, loading, filled, error |

## Flows

```
F01 Pair Android device to Windows host over LAN QR
    S03 (display QR) -> S07 (grant camera/LAN/mic) -> S08 (scan QR) -> S09 or S18 (connected)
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
    S06 (link PC to account) -> S08 (select host off-LAN) -> S15/cloud relay session -> S09/S18 (E2EE via relay)
    happy path clicks: 3
    edge: Free tier attempts 4G/5G relay (plan_gated), relay session drops when switching Wi-Fi to 5G (auto-reconnect), offline host PC

F07 Device Lock & instant device revocation
    S15 or S03 (enable Device Lock / click Revoke on lost phone) -> revoked device gets HTTP 403 -> S09/S18 (active session terminated)
    happy path clicks: 3
    edge: revoking while stream is mid-flight, re-pairing a previously revoked device requires fresh QR scan

F08 Multi-PC KVM mouse, keyboard & transient clipboard sharing
    S05 (invite peer PC & assign screen edge) -> move cursor across edge -> peer PC receives mouse/keys & clipboard
    happy path clicks: 4
    edge: cross-OS or >2 PC layout gated by tier, clipboard payload exceeds transient buffer limit, peer temporarily unreachable

F09 Permanent GDPR account & device data deletion
    S16 (Account Settings -> Delete Account) -> confirm email/re-auth -> all account rows, PCs, conversations & billing links wiped
    happy path clicks: 4
    edge: active Stripe subscription needs immediate cancellation before purge, active relay tokens must be invalidated at once

F10 Voice turn with offline STT, Dual-Brain routing & credential-redacted TTS
    S18 (hold mic or wake word) -> local Whisper/ONNX STT -> S20 (Local AI Agent or BYOK LLM) -> credential-redacted neural TTS + audio auto-ducking
    happy path clicks: 2
    edge: mic permission denied, BYOK API key missing/invalid, reply contains password/token (must redact before TTS playback)

F11 Local Personal Voice Cloning with raw-audio purge & slot cap
    S17 (record/upload reference clip) -> extract non-reversible local speaker vector -> delete raw WAV immediately -> select cloned voice
    happy path clicks: 3
    edge: sample too short/noisy, Free(1)/Pro(2)/Premium(5) slot limit reached (plan_gated), raw WAV deletion verified

F12 Multi-conversation chat sync & tiered chunked media/video upload
    S18 (select/create/pin conversation) -> attach file or video -> chunked SHA-256 upload -> synced on host & mobile
    happy path clicks: 3
    edge: file exceeds 5 MB Free or 20 MB Pro limit (plan_gated), chunk upload interrupted on mobile network switch (resume/abort)

F13 1-click Multi-IDE MCP link & 13-tool Zero-Steal UIA/Browser execution
    S20 (scan & 1-click link IDEs) -> agent invokes 13 MCP tools -> S19 (Zero-Steal UIA/CDP executes preserving focus & cursor)
    happy path clicks: 2
    edge: IDE not installed, browser debugging port unavailable, tool payload fails schema validation

F14 Ed25519-verified Playbook lookup & zero-PII anchor contribution
    S19 (lookup web/app playbook) -> fail-closed Ed25519 signature check -> execute or scrub anchors with PII filter -> stage contribution
    happy path clicks: 2
    edge: tampered signature rejected (fail-closed), anchor text contains email/UUID/token/script URI (scrubbed/rejected)
```

## Components

| component | variants | states | used on |
| --- | --- | --- | --- |
| Button | primary, secondary, ghost, danger | default, hover, focus-visible, disabled, loading | S01-S20 |
| StatusBadge | online-lan, online-relay, offline, plan-locked, error | default | S02, S03, S08, S09, S15, S17-S20 |
| TierGateBanner | pro, premium, ultra | visible, dismissed | S04-S06, S10-S12, S15, S17, S18 |
| QrCard | standard, expired-refresh | loading, ready, expired, error | S03 |
| DeviceRow | mobile-client, host-pc, locked-device, revoked | default, selected, loading, error | S03, S15 |
| MonitorLayoutGrid | physical-only, with-virtual, kvm-4-edge | default, dragging, active, error | S04, S05, S11 |
| FloatingControlBar | collapsed-pill, expanded-bar | default, dragging, pinned-kb-open | S09 |
| QualitySliderGroup | resolution-fps, bitrate, chroma-444 | default, disabled, plan-gated | S10 |
| AuthForm | email-signin, email-signup, oauth | empty, valid, submitting, error | S14 |
| PricingTierCard | free, pro, premium, ultra | default, current-plan, highlighted, loading | S12, S13, S16 |
| ConfirmModal | revoke-device, delete-account, uac-install | closed, open, confirming, error | S03, S04, S15-S18 |
| Toast | info, success, warning, error | entering, visible, dismissing | S01-S20 |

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

Conversation  id, user_id, host_id, title, is_pinned, is_starred, is_archived, brain_source (agent | api_byok), last_message_at
              evidence: S18 synced multi-conversation hub, pin/star/archive docs
              confidence: high

ConversationMessage  id, user_id, conversation_id, role (user | assistant | system | tool), content, lang, audio_duration_ms, created_at
                     evidence: S18, F10 voice/text turn history
                     confidence: high

PersonalVoiceProfile  id, user_id, host_id, slot_name, lang, embedding_sha256, raw_audio_deleted, is_active
                      evidence: S17, Privacy Policy speaker embeddings & raw audio purge, tier caps (1/2/5/unlimited)
                      confidence: high

MediaUploadSession  id, user_id, conversation_id, file_name, mime_type, total_bytes, chunk_count, uploaded_chunks, sha256_hex, status
                    evidence: S18, pricing limits (5 MB Free / 20 MB Pro / unlimited chunked Premium+)
                    confidence: high

VerifiedPlaybook  id, kind (web | app), target, signature_alg (ed25519), signature_b64, anchors_json, verified_at
                  evidence: S19 Ed25519-verified Playbooks & zero-PII anchor docs
                  confidence: high

WorkflowGraph  id, user_id, host_id, name, nodes_json, edges_json, status, last_run_at
               evidence: S20 multi-node workflow orchestration canvas
               confidence: medium
```

Relationships: `User 1-1 Subscription`, `User 1-n HostMachine`, `User 1-n ClientDevice`, `HostMachine 1-n PairingInvite`, `HostMachine 1-n VirtualDisplayProfile`, `HostMachine 1-n RelaySession`, `ClientDevice 1-n RelaySession`, `User 1-1 KvmMeshConfig`, `KvmMeshConfig 1-n KvmPeerLink`, `User 1-n EntitlementTicket`, `User 1-n Conversation`, `Conversation 1-n ConversationMessage`, `Conversation 1-n MediaUploadSession`, `User 1-n PersonalVoiceProfile`, `User 1-n WorkflowGraph`.

## Feature matrix

See `features.csv`. Must: 23, should: 13, could: 8, skip: 3 (44 scored features, 3 explicit out-of-scope skips).

## Out of scope (cannot or should not be cloned)

- macOS and Linux desktop hosts (deferred past initial Windows Host + Android Client commercial release).
- iOS mobile client (.IPA / App Store, deferred past initial Android release).
- Original brand identity, name, color trade dress, copy, curated third-party playbook payloads, and existing user/affiliate network (clean-room rebuild writes everything original).

## Size

Screens 20, flows 14, entities 17. Hard parts: (1) sub-50ms hardware screen capture, H.264/HEVC encoding/decoding, and adaptive jitter recovery on Windows + Android; (2) Windows Virtual Extended Display driver integration, mixed-DPI stitching, UAC Secure Desktop continuity, and Zero-Steal Ghost Pointer UIA/Browser automation; (3) zero-knowledge E2EE 4G/5G cloud relay with LAN failover, Ed25519 offline-grace entitlements, instant Device Lock revocation, and local STT/TTS + raw-audio-purging voice cloning. Size: L (build thin vertical slices across all 4 parallel subsystems first, then integrate, test, rebrand, and ship).
