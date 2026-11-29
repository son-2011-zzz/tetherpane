# Deploy checklist: TetherPane

Wave 3 preflight ran on 2026-11-29 in the local Windows workspace. Wave 8 added the Android debug APK and a live smoke test of the Windows release Host and Bridge. The defect register has no open S1, S2, or S3 defects. The parity threshold, production approval and credentials, and remaining physical-device checks are pending.

## Preflight (all must pass)

- [x] `npx.cmd --prefix apps/web playwright test` passed 30/30. Chromium 1255 passed all 11 route checks at both viewports with zero serious or critical axe WCAG 2A/2AA violations, page or console errors, HTTP 5xx responses, or overflow. The focused `-g "stream preview" --repeat-each=5` run passed 10/10 across desktop and mobile with zero timeouts. Wave 2 captures are in `replica/clone-screens`.
- [x] `python scripts/cross_stack_smoke.py` passed 8/8 checks in 3/3 consecutive post-merge runs. Signed Relay kill closed both peers, restored Host topology, and rejected reconnect with HTTP 403 each time. All three loopback processes stopped after each run.
- [x] `cargo test --workspace` passed 20/20 tests with zero warnings in 3/3 consecutive post-merge runs. The `w7d` Relay fix (`7075b22`) passed 15/15 post-fix stress runs.
- [x] `python -m unittest discover -s apps/voice-agent-bridge/tests -v` passed 18 tests.
- [x] `npm.cmd --prefix apps/web ci` installed 441 packages. Its audit of the full dependency tree reported 3 development advisories (2 critical, 1 moderate). The runtime-only audit passed separately.
- [x] `npm.cmd --prefix apps/web test` passed 21 tests across 3 files, including 10 Drizzle/PGlite tests in `postgres-store.test.ts`.
- [x] Android CI ran `validate_structure.py` across 33 Kotlin sources, 9 XML files, and Gradle and CI configuration with 0 errors. JUnit passed 34/34 with 0 failures, 0 errors, and 0 skipped. `assembleDebug` built the signed debug APK, downloaded to `dist/TetherPane-android-debug.apk` (24,308,101 bytes, SHA-256 `F26C52DB82323AE708F78FD1369487EE55DE1F3D76CD274A55A48EB69F60685C`). The signed Play Store `.aab` and physical Android phone verification are pending. [GitHub Actions run 46261984545](https://github.com/son-2011-zzz/tetherpane/actions/runs/46261984545)
- [x] `cargo build --release --workspace` built `dist/tetherpane-host.exe` and `dist/tetherpane-relay.exe` with 0 warnings. Live smoke verified the Host dashboard, physical display enumeration, QR invite, UDP reply, and Bridge Win32 window enumeration and MCP tool listing. The one-click launcher verified Host TCP `19420`, LAN discovery UDP `38444`, and loopback Bridge TCP `18790`. [Wave 8 build log](build-log.md#2026-11-29--wave-8)
- [x] No open S1/S2 defects. `replica/bugs.md` records zero open defects in each of S1, S2, and S3 for software preflight.
- [ ] All must-haves complete and parity at least 80/100. `parity.py replica/features.csv --json` reports 62.6/100, 5/23 must-haves complete, 44 counted features, and 0 matrix problems (`problems: []`).
- [x] `contrast.py replica/design/tokens.json` exited 0 with 29 pairs and 0 AA failures.
- [x] After `cargo clean`, `sweep.py <tracked-source-export> --config replica/brand.json --json` exited 0 with 0 hits (`[]`). The worktree scan found one hit in its `.git` pointer. The six Wave 3 documents had 0 legacy-brand matches.
- [x] `listing.py replica/launch/listing.json` exited 0 with 0 errors and 0 warnings. Google Play title, short description, and full description have 30, 76, and 1114 characters.
- [x] `npm.cmd --prefix apps/web run build` exited 0. Next.js 16.4.6 compiled, passed TypeScript checks, and completed static generation 27/27.
- [x] `/privacy` and `/terms` returned 200 and passed Playwright at both viewports. The local privacy page lists Vercel, Supabase, Stripe, Google Play, Fly.io, and Resend.
- [ ] Publish privacy policy and terms on the owner-approved production domain.
- [x] Local account deletion verified end-to-end. The browser confirmed deletion, cleared the session, and rejected old credentials. PGlite verified the SQL cascade and tenant isolation.
- [x] Reviewed the TetherPane favicon, page titles, Open Graph image, Android adaptive icon and configured email sender in source. The Playwright captures verified the portal wordmark.
- [ ] Send and verify TetherPane-branded transactional email through the production sender.
- [x] `npm.cmd --prefix apps/web audit --omit=dev` reported 0 runtime vulnerabilities.

## Production (Owner Account Steps)

- [ ] Provision a separate production database (Supabase or Neon) and enable backups. Apply `replica/schema.sql` first, then `apps/web/src/db/migrations/0001_web_store.sql`. Set the web server's `DATABASE_URL` to a server-only database role that can bypass row-level security (RLS).
- [ ] env vars set in Vercel & Fly.io matching `.env.example` (live keys only)
- [ ] Stripe live: create `TetherPane Pro` ($4.99/mo, $49/yr), `TetherPane Premium` ($9.99/mo, $99/yr), `TetherPane Ultra` ($19.90/mo, $199/yr), configure live webhook endpoint + signing secret, test one real purchase and refund
- [ ] Google OAuth: add production domain to redirect URIs and authorized origins
- [ ] Resend email sending domain verified
- [ ] Fly.io Rust Relay deployed (`apps/relay/fly.toml`) with `RELAY_ED25519_PUBLIC_KEY_B64` and `RELAY_INTERNAL_HMAC_SECRET`

## Domain & Email DNS (Owner Registrar)

- [ ] `A @ -> <Vercel apex IP>`
- [ ] `CNAME www -> cname.vercel-dns.com`
- [ ] `SPF` (TXT), `DKIM` (CNAME/TXT), `DMARC` (`v=DMARC1; p=none; rua=mailto:security@<domain>`, tighten to `quarantine` once clean)
- [ ] canonical host chosen (`www` or apex), the other redirects
- [ ] HTTPS active

## Watch & Mobile Release

- [ ] privacy-friendly analytics + Sentry error tracking (PII scrubbing)
- [ ] uptime checks on `/`, `/pricing`, `/api/v1/account/overview`, and relay `/health`
- [ ] Google Play Console internal/closed testing upload (`app-release.aab`) + Data Safety + demo account review notes
- [ ] Install the signed build on a physical Android phone and verify pairing, discovery, playback, input, and relay over 4G/5G end to end with a Windows Host.
