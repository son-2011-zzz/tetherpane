# Deploy checklist: TetherPane

Date: 2026-11-29  Commit: pending-wave1-merge  Go from user: not yet

## Preflight (all must pass)

- [ ] e2e suite green: pending integration + Playwright run
- [ ] Rust workspace (`crates/protocol`, `apps/host-windows`, `apps/relay`) `cargo test --workspace` green
- [ ] Python bridge (`apps/voice-agent-bridge`) `unittest` green
- [ ] Android client (`apps/android`) structural checks & GitHub Actions APK CI config ready
- [ ] no open S1 or S2 bugs (`replica/bugs.md`)
- [ ] parity: all must-haves done, feature score 80+ (`parity.py`)
- [ ] design contrast check (`contrast.py` exit 0)
- [ ] rebrand sweep clean (`sweep.py` exit 0)
- [ ] store listing passes (`listing.py` exit 0)
- [ ] production web build passes (`npm run build`)
- [ ] privacy policy and terms live, every processor listed (Supabase, Stripe, Google Play, Fly.io, Resend)
- [ ] account deletion works end-to-end
- [ ] favicon, titles, OG image, emails, app icon are TetherPane originals

## Production (Owner Account Steps)

- [ ] separate production database (Supabase/Neon), backups on, migrations (`replica/schema.sql` / Drizzle) applied
- [ ] env vars set in Vercel & Fly.io matching `.env.example` (live keys only)
- [ ] Stripe live: create `TetherPane Pro` ($4.99/mo, $49/yr), `TetherPane Premium` ($9.99/mo, $99/yr), `TetherPane Ultra` ($19.90/mo, $199/yr), configure live webhook endpoint + signing secret, test one real purchase and refund
- [ ] Google OAuth: add production domain to redirect URIs and authorized origins
- [ ] Resend email sending domain verified
- [ ] Fly.io Rust Relay deployed (`apps/relay/fly.toml`) with `RELAY_ED25519_PUBLIC_KEY` and `INTERNAL_KILL_HMAC_SECRET`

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
