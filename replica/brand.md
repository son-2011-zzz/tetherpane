# Brand Identity (`/replica-brand`)

> Note: Pending final owner confirmation between **TetherPane** (recommended) vs keeping a custom wordmark; no original name, domain, color, or logo asset is used anywhere in the product.

## 1. Name Selection & Real Screening Checks (2026-11-29)

From 20 candidates across descriptive, compound, invented, metaphor, and verb styles, cut to 5 screened candidates (plus an explicit check on `"Nome"`):

| Candidate | Style | `.com` RDAP | `.dev` / `.app` RDAP | GitHub `@handle` | App Store Exact Search | Web / Play Store / Trademark Screening | Status |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **TetherPane** *(Recommended)* | Compound | Unregistered (`404`, 2026-11-29) | Unregistered (`404`, 2026-11-29) | Available (`404`, 2026-11-29) | 0 matches | Web/Play search: 0 software conflicts (`facundoPri/tetherpane` single unrelated repo); USPTO/EUIPO/WIPO/Canada formal filing: **to run** with counsel | **Selected** |
| **KestrelPane** | Metaphor | Unregistered (`404`, 2026-11-29) | Unregistered (`404`, 2026-11-29) | Available (`404`, 2026-11-29) | 0 matches | Web/Play search: 0 compound conflicts (`Kestrel Browser` separate); USPTO/EUIPO/WIPO/Canada: **to run** | Backup #1 |
| **BreezePane** | Metaphor | Unregistered (`404`, 2026-11-29) | Unregistered (`404`, 2026-11-29) | Available (`404`, 2026-11-29) | 0 matches | Web/Play search: 0 conflicts; USPTO/EUIPO/WIPO/Canada: **to run** | Backup #2 |
| **VervePane** | Compound | Unregistered (`404`, 2026-11-29) | Unregistered (`404`, 2026-11-29) | Available (`404`, 2026-11-29) | 0 matches | Web/Play search: 0 conflicts; USPTO/EUIPO/WIPO/Canada: **to run** | Backup #3 |
| **LoomPane** | Compound | Registered (`200`, 2026-11-29) | Unregistered (`404`, 2026-11-29) | Available (`404`, 2026-11-29) | 0 matches | `.com` taken + "Loom" trademark risk in screen video software | Rejected |
| *(Checked)* **Nome** | Short word | Registered (`200`, 2026-11-29) | `.app` Registered (`200`), `.dev` Unregistered | Taken (`200`) | 2 apps (`NOME: Anti-Social Selfie`, `Nome - Breathwork & Calm`) | Conflicts with `GNOME Remote Desktop`, `NoMachine`, `NOMone Desktop` on Play Store | Not recommended |

*Disclaimer: Domain RDAP, GitHub, App Store, and web checks above are preliminary screening run on 2026-11-29, not formal legal trademark clearance. Formal USPTO (Classes 9 & 42), EUIPO TMview, CIPO, and WIPO Global Brand Database clearance must run before paid marketing or incorporation.*

## 2. Brand Palette (Distinct Emerald & Warm Slate — NOT original blue)

Mapped directly into `replica/design/tokens.json` role names and verified via `contrast.py` (>= 4.5:1 body text, >= 3:1 large text & UI borders):

- `bg`: `#f8faf9` (cool alabaster canvas)
- `surface`: `#eff4f1` (soft sage card surface)
- `border`: `#d5dfd9`
- `border-input`: `#6a7871` (passes 3:1 UI border ratio on `bg`)
- `text`: `#0f1f18` (deep forest ink)
- `text-muted`: `#4a5d54`
- `accent`: `#0f766e` (deep teal-emerald — distinct from original blue hue family)
- `on-accent`: `#ffffff`
- `danger`: `#b91c1c`
- `success`: `#15803d`
- `warning`: `#b45309`

## 3. Logo Brief

- **Idea in one line:** Two overlapping beveled display panes linked by a clean geometric tether bridge — symbolizing a Windows workstation snapping seamlessly into an Android handheld screen.
- **Mark type:** Geometric symbol + crisp geometric sans wordmark (`TetherPane`).
- **Requirements:** Legible at 16x16 favicon and 1024x1024 store icon (solid opaque background `#0f766e` with white/mint interlocking pane mark, no transparency for store compliance).
- **Deliverables:** Vector SVG (`apps/web/public/icon.svg`, favicon), 1024x1024 icon, 1200x630 Open Graph preview, monochrome tray icon for Windows.
- **Originality rule:** Zero shared sparkles, circular audio rings, mascot silhouettes, or letterforms from the original app.

## 4. Brand Voice Guide

- **Three words:** Crisp, grounded, candid.
  - **Crisp** (clear, technical, concise) — *not* robotic or jargon-heavy.
  - **Grounded** (local-first, honest limits, plain numbers) — *not* hype or inflated promises.
  - **Candid** (transparent about tier caps, billing, and privacy) — *not* salesy.
- **5 Do / Don't pairs:**
  1. Do: "Stream your Windows desktop at 4:4:4 clarity over LAN or encrypted relay." / Don't: "Revolutionary zero-lag cloud magic!"
  2. Do: "Free forever on local Wi-Fi. Cancel Pro in one click." / Don't: "Unlock unlimited possibilities today!"
  3. Do: "Raw voice clips are deleted immediately after local vector extraction." / Don't: "Enterprise-grade military AI privacy."
  4. Do: "Revoked devices receive HTTP 403 immediately and drop active streams." / Don't: "Oops! Something went wrong."
  5. Do: "Connects via QR code on your desk in 10 seconds." / Don't: "Seamless next-gen ecosystem synergy."

### Top 10 Core Strings (Fresh Original Copy)
1. **Hero CTA:** "Connect this PC" / "Start free on LAN"
2. **Sign up headline:** "Create your TetherPane workspace"
3. **Empty hosts state:** "No Windows PCs linked yet. Open TetherPane on your PC and scan its QR code."
4. **Empty voice slots:** "No custom voice slots saved. Record a short clip to build a local speaker profile — your raw recording is deleted right away."
5. **Pairing confirmation:** "Device paired. Local LAN stream ready with end-to-end encryption."
6. **Virtual display toggle:** "Add a HiDPI virtual display to extend your Windows desktop onto this screen."
7. **Privacy screen banner:** "Host screen blanked. Input remains active only from this paired device."
8. **Revocation modal:** "Revoke Pixel 8 Pro? Active streams terminate at once and future connections are blocked."
9. **Tier gate notice:** "4G/5G encrypted relay requires Pro ($4.99/mo). Local Wi-Fi streaming stays free."
10. **Generic connection error:** "Cannot reach host PC on this network. Check Windows Firewall or switch to encrypted relay."
