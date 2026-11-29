# Test plan: TetherPane (Full Suite Clone)

Build: post-Wave-1 integration  Date: 2026-11-29  Env: local seed data + loopback servers

| case | flow | type | steps | expected | auto | result |
| --- | --- | --- | --- | --- | --- | --- |
| F01-H1 | Pair Android with Windows Host via QR | happy | Host `POST /local/v1/pairing/invite` -> Client `POST /local/v1/pairing/redeem` -> `WS /local/v1/stream` | `X-Peer-Ticket` issued, `hello`/`welcome` handshake completes | rust+py+e2e | |
| F01-E1 | Expired QR pairing invite | edge | Redeem invite after TTL expiry | Rejected HTTP 400/410, no device paired | rust | |
| F01-N1 | Revoked device attempts stream reconnect | negative | `DELETE /local/v1/devices/{id}` then connect `WS /local/v1/stream` | Rejected with HTTP 403 | rust | |
| F02-H1 | Remote mouse, 320ms drag, trackpad, keyboard, stylus | happy | Send `mouse_move`, `touch_drag` >=320ms, `touch_drag` lift, 2-finger drag, `key`, UTF-8 `text`, `stylus` | Host decodes all frames; Android `GestureControllerTest` passes | rust+junit | |
| F02-E1 | Mixed-locale UTF-8 text input | edge | Send accented Vietnamese/CJK string via `text` event | Host receives intact UTF-8 payload without mojibake | rust+junit | |
| F02-E2 | Pinned keyboard open on Android stream | edge | Toggle pinned keyboard on `S09` | Viewport remains stable without layout jump | manual/ci | |
| F03-H1 | Virtual extended display creation & switch | happy | `GET /local/v1/displays` -> `POST /local/v1/displays/virtual` (1080p/2K/4K preset) | Virtual display active and returned in display list | rust | |
| F03-E1 | Display rollback on error/disconnect | edge | Simulate disconnect with active virtual profile | Safe rollback restores physical monitor config | rust | |
| F04-H1 | Privacy screen blanking & PC audio toggle | happy | `POST /local/v1/privacy-curtain` `{"enabled":true}` + `toggle_audio` control frame | Privacy state active, audio stream toggles cleanly | rust | |
| F05-H1 | Account signup, Stripe Checkout & Portal | happy | Web `/signup` -> `/billing` -> `POST /api/v1/billing/stripe/checkout` + signed webhook | Profile created, tier updated idempotently, 1-click portal ready | e2e+vitest | |
| F05-N1 | Declined / invalid webhook signature | negative | `POST /api/v1/webhooks/stripe` with bad signature + card `4000 0000 0000 0002` doc check | Rejected HTTP 400; duplicate valid webhook idempotent | vitest+e2e | |
| F05-E1 | PC cap race condition (Free 1 PC limit) | edge | Attempt registering 2nd PC under Free tier | Rejected HTTP 403 `plan_gated` | vitest | |
| F06-H1 | E2EE 4G/5G Cloud Relay tunnel | happy | Host + Client connect `WS /relay/v1/tunnel` with valid Ed25519 `X-Relay-Ticket` | Encrypted `RD` bytes forwarded end-to-end without inspection | rust | |
| F06-N1 | Free tier relay request | negative | `POST /api/v1/relay/sessions` on Free user | Rejected HTTP 403 `plan_gated` | vitest | |
| F07-H1 | Device Lock & instant revocation | happy | Enable Device Lock (Premium) -> revoke device -> `POST /internal/v1/kill-session` | Active relay socket drops immediately; reconnect gets HTTP 403 | rust+vitest | |
| F08-H1 | Multi-PC KVM edges & transient clipboard | happy | Assign `right`/`left` edge in `kvm_meshes` -> send `kvm_clipboard` control <= 2 MB | Transient RAM clipboard updated; >2 MB rejected | rust+vitest | |
| F09-H1 | GDPR permanent account deletion | happy | `POST /api/v1/account/delete` with confirm email on S16 | User, hosts, devices, subs wiped; subsequent overview returns 401/404 | e2e+vitest | |
| F09-E1 | Second user isolation | edge | User B queries User A hosts/devices | User B sees zero rows from User A | vitest | |
| F10-H1 | Local STT (7 langs) + TTS (56 voices) + transcript card | happy | `POST /local/v1/voice/transcribe` -> `POST /local/v1/conversations/{cid}/messages` -> `POST /local/v1/voice/speak` | All 7 langs valid, transcript returned, credentials redacted before TTS | py-unit | |
| F10-E1 | Credential redaction in TTS | edge | Speak text containing `password=Secret123` and `sk-testkey999` | Output audio text replaces secrets with `[redacted]` | py-unit | |
| F11-H1 | Personal Voice Cloning + raw WAV purge | happy | `POST /local/v1/voice/clone` with sample WAV | Vector saved, `raw_audio_deleted=true`, raw file unlinked, cap 1/2/5/unlimited enforced | py-unit | |
| F12-H1 | Multi-conversation chat & chunked upload SHA-256 | happy | Create/pin/star conversation -> `init` -> `chunk` -> `complete` | Reassembled SHA-256 matches; Free >5 MB & Pro >20 MB rejected | py-unit | |
| F13-H1 | 13-tool MCP stdio/HTTP + Multi-IDE Linker + DAG | happy | Run `python -m stagedesk_bridge --mcp` -> `tools/list` (13) + `bridge_speak`; link IDEs in temp dir; run/gate/rollback DAG | All 13 tools work, zero real home config touched | py-unit | |
| F14-H1 | Ed25519 Playbook verify & Zero-PII scrubbing | happy | Verify valid Ed25519 manifest -> tamper byte -> contribute anchor with email/UUID/`javascript:` | Valid passes, tampered fails closed, PII/dangerous URI stripped | py-unit | |
| S13-S16 | Web Portal accessibility, 390px/1440px, console/5xx | e2e | Playwright walks `/`, `/pricing`, `/login`, `/signup`, `/dashboard`, `/billing`, `/account`, `/design`, `/preview-stream` + `@axe-core/playwright` | Zero console errors, zero 5xx, zero critical axe violations | e2e | |
