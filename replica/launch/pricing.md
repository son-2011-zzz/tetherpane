# Pricing Comparison & Billing Model (`/replica-launch`)

Read date: 2026-11-29

## Public Benchmark Pricing

| Product | Source URL | Free Tier | Paid Tiers | Notes |
| --- | --- | --- | --- | --- |
| Hey Dani | https://heydani.me/ | Free ($0 forever: local LAN, 1 PC, 1080p30, 5 MB upload, 1 personal voice) | Pro $4.99/mo (2 PCs, 2K60, 20 MB, 2 voices, relay), Premium $9.99/mo (5 PCs, 4K60, unlimited chunked, 5 voices, Device Lock), Ultra $19.90/mo (10 PCs, 4K120 4:4:4, stylus, 4-edge KVM, unlimited voices) | Monthly pricing benchmark |
| Parsec | https://parsec.app/pricing | Free for personal streaming | Warp ~$9.99/mo (4:4:4 color, multi-monitor, pen) | Strong 4:4:4 benchmark; no local AI voice/MCP |
| RustDesk | https://rustdesk.com/pricing | Open-source self-host basic | Pro tiers starting $9.90/mo+ for self-hosted console & device caps | Self-hosters dislike recurring gates on own servers |

## What Reviewers Complain About (from `replica/feedback.md`)
- Price and paywalls (12 reviews across 2 sources) & login/account problems (4 reviews): surprise enterprise shifts, unclear free limits, and hard-to-cancel billing.
- Fix baked into our billing design: **100% free local LAN + offline voice forever with no account required**, transparent flat monthly & annual pricing (2 months free on annual), **1-click Stripe Customer Portal cancel**, and **1-click permanent GDPR account deletion**.

## TetherPane Pricing Structure (3 Paid Plans + Free Local)

1. **Free — Local ($0 / forever)**
   - No account required on LAN. 1 Windows PC, 1080p @ 30fps, PC audio, Privacy Screen, Virtual Extended Display, 56 neural TTS voices + offline STT, 1 local Personal Voice slot, up to 5 MB attachments, 13-tool MCP server.
2. **Pro — Mobile & Relay ($4.99/mo or $49/yr)**
   - For solo builders working away from their desk: up to 2 Windows PCs, E2EE 4G/5G Cloud Relay, 2K @ 60fps, 20 MB attachments, 2 Personal Voice slots, 2-PC same-OS KVM + transient RAM clipboard.
3. **Premium — Studio & Lock ($9.99/mo or $99/yr)**
   - For multi-machine creators: up to 5 PCs, priority E2EE Cloud Relay, 4K @ 60fps, unlimited chunked video/file sync, 5 Personal Voice slots, hardware-bound Device Lock + instant HTTP 403 revocation.
4. **Ultra — 4:4:4 & Multi-PC KVM ($19.90/mo or $199/yr)** *(Add-on tier for power workstations)*
   - Up to 10 PCs, highest-priority relay, 4K @ 120fps with crisp 4:4:4 text/color accuracy, Wacom/stylus pressure + tilt, 4-edge multi-PC KVM mesh, unlimited Personal Voice slots.

## Stripe Products & Prices (for Owner to Create in Test/Live Mode)
- `TetherPane Pro` (`prod_tetherpane_pro`): `$4.99/mo`, `$49.00/yr`
- `TetherPane Premium` (`prod_tetherpane_premium`): `$9.99/mo`, `$99.00/yr`
- `TetherPane Ultra` (`prod_tetherpane_ultra`): `$19.90/mo`, `$199.00/yr`
- Google Play IAP SKUs (Android): `tetherpane_pro_monthly`, `tetherpane_premium_monthly`
