# Deploy checklist: TetherPane

Preflight date 2026-11-29. QA ran on the local Windows workspace. Production approval and keys are pending.

## Preflight (all must pass)

- [x] `npx.cmd --prefix apps/web playwright test` passed 30 tests. Chromium 1255 verified 11 routes and four flows at each viewport, with zero serious/critical axe WCAG 2A/2AA failures, page errors, console errors, HTTP 5xx, or page overflow. Four full-page captures are in `replica/clone-screens`.
- [x] `python scripts/cross_stack_smoke.py` passed 7/7 live loopback checks and stopped all three test processes.
- [x] `cargo test --workspace` passed 17 tests with zero failures.
- [x] `python -m unittest discover -s apps/voice-agent-bridge/tests -v` passed 18 tests after the editable package install.
- [x] `npm.cmd --prefix apps/web test` passed 11 tests across 2 files.
- [x] `python apps/android/scripts/validate_structure.py` checked 30 Kotlin sources, 9 XML files, Gradle and GitHub Actions configuration with 0 errors. APK assembly and Android device execution remain pending.
- [ ] No open S1/S2 defects. Local preflight has 0 open S1/S2 defects. `replica/bugs.md` lists 2 production S2 blockers.
- [ ] All must-haves complete and parity at least 80/100. `parity.py replica/features.csv --json` reports 60.2/100, 4/23 must-haves complete, 44 counted features, and 0 matrix problems.
- [x] `contrast.py replica/design/tokens.json` exited 0 with 29 pairs and 0 AA failures.
- [x] `sweep.py <staged-source-export> --config replica/brand.json` exited 0 with zero name, domain, or color hits. The worktree-root scan after `cargo clean` reported one hit in Git's worktree pointer.
- [x] `listing.py replica/launch/listing.json` exited 0 with 0 errors and 0 warnings. Google Play title, short description, and full description have 30, 76, and 1114 characters.
- [x] `npm.cmd --prefix apps/web run build` exited 0. Next.js compiled, passed lint/type checks, and completed static generation 28/28.
- [x] `/privacy` and `/terms` returned 200 and passed Playwright at both viewports. The local privacy page lists Vercel, Supabase, Stripe, Google Play, Fly.io, and Resend.
- [ ] Publish privacy policy and terms on the owner-approved production domain.
- [x] Local account deletion verified end-to-end. The confirmation gated deletion, browser session was cleared, old credentials were rejected, and the API suite verified child-data deletion.
- [x] Reviewed the TetherPane favicon, page titles, Open Graph image, Android adaptive icon and configured email sender in source. The Playwright captures verified the portal wordmark.
- [ ] Send and verify TetherPane-branded transactional email through the production sender.
- [ ] Clear production dependency advisories. `npm.cmd --prefix apps/web audit --omit=dev --json` reported 3 high, 1 moderate, and 0 critical advisories in the existing runtime dependency tree.

## Production (Owner Account Steps)

- [ ] separate production database (Supabase/Neon), backups on, migrations (`replica/schema.sql` / Drizzle) applied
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
- [ ] core flow verified on live desktop and Android phone
