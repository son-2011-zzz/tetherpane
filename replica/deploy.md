# Deploy checklist: TetherPane

Wave 3 preflight ran on 2026-11-29 in the local Windows workspace. Production approval, credentials, and physical-device checks are pending.

## Preflight (all must pass)

- [ ] `npx.cmd --prefix apps/web playwright test` passed 29 of 30 tests. Chromium 1255 passed all 11 route checks at both viewports with 0 serious or critical axe WCAG 2A/2AA violations, page or console errors, HTTP 5xx responses, or overflow. The stream preview timed out waiting for latency on desktop. A focused run passed 7 of 8 cases and reproduced the timeout on mobile. Wave 2 captures are in `replica/clone-screens`.
- [ ] `python scripts/cross_stack_smoke.py` completed 8/8 checks on a passing run and stopped all three processes. Signed Relay close delivery failed in 1 of 8 repeats.
- [ ] `cargo test --workspace` passed 20 tests with 0 warnings on rerun. The first run failed the outbound relay revocation test, and the failure reproduced in 3 of 12 Host integration suite repeats.
- [x] `python -m unittest discover -s apps/voice-agent-bridge/tests -v` passed 18 tests.
- [x] `npm.cmd --prefix apps/web ci` installed 441 packages. Its audit of the full dependency tree reported 3 development advisories (2 critical, 1 moderate). The runtime-only audit passed separately.
- [x] `npm.cmd --prefix apps/web test` passed 21 tests across 3 files, including 10 Drizzle/PGlite tests in `postgres-store.test.ts`.
- [x] `python apps/android/scripts/validate_structure.py` checked 30 Kotlin sources, 9 XML files, Gradle and GitHub Actions configuration with 0 errors. APK assembly and Android device execution remain pending.
- [ ] No open S1/S2 defects. `replica/bugs.md` records 0 open S1 defects and 1 open S2 defect in Relay close delivery.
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
- [ ] Install the signed release APK and verify pairing, discovery, playback, input, and relay over 4G/5G with a physical Android phone and Windows Host.
