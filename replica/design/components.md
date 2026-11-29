# TetherPane Design System — Component Specifications

All 12 core primitives derived from `replica/recon.md` and mapped to `replica/design/tokens.json` / `replica/design/tokens.css`. Components consume semantic CSS custom properties only (zero raw hex values) and support full keyboard navigation and WCAG 2.2 AA contrast.

---

## 1. Button

```
Button
  variants  primary, secondary, ghost, danger
  sizes     sm 32px, md 40px, lg 48px
  states    default, hover, active, focus-visible (2px ring, accent), disabled, loading, error, empty (icon-only requires aria-label)
  tokens    primary: bg accent / accent-hover, text on-accent
            secondary: bg surface-elevated, border border-input, text text
            ghost: bg transparent / surface-subtle, text text
            danger: bg danger / danger-hover, text on-danger
            radius md, font sm/600, motion fast
  a11y      native <button type="button|submit">; aria-busy="true" when loading while keeping label readable for screen readers; disabled uses native disabled attribute; focus-visible 2px outline offset 2px
  used on   S01-S16
```

## 2. StatusBadge

```
StatusBadge
  variants  online-lan, online-relay, offline, plan-locked, error
  sizes     sm 22px, md 26px
  states    default, hover (tooltip trigger when interactive), active, focus-visible, disabled, loading (skeleton pill), error, empty (renders neutral offline label)
  tokens    online-lan: bg success-subtle, text success
            online-relay: bg accent-subtle, text accent
            offline: bg surface-subtle, text text-muted
            plan-locked: bg warning-subtle, text warning
            error: bg danger-subtle, text danger
            radius pill, font xs/600
  a11y      role="status" when representing live connection changes; includes text label (never color-only indicator); decorative dot uses aria-hidden="true"
  used on   S02, S03, S08, S09, S15
```

## 3. TierGateBanner

```
TierGateBanner
  variants  pro, premium, ultra
  sizes     compact (inline card), full (page banner)
  states    default (visible), hover (CTA hover), active, focus-visible, disabled (CTA disabled while navigating), loading, error (upgrade redirect error), empty (dismissed / hidden)
  tokens    bg warning-subtle (pro/premium) or accent-subtle (ultra), border border, text text, accent CTA, radius lg, shadow card
  a11y      role="region" with aria-label naming the gated feature and required plan; dismiss button has aria-label="Dismiss upgrade notice"; keyboard-reachable primary CTA
  used on   S04, S05, S06, S10, S11, S12, S15
```

## 4. QrCard

```
QrCard
  variants  standard, expired-refresh
  sizes     md 280px card, lg 320px card
  states    default (ready), hover (copy code hover), active, focus-visible, disabled, loading (shimmer box + aria-busy), error (retry CTA), empty (no active invite yet)
  tokens    bg surface-elevated, border border, text text, text-muted countdown, mono peer code in surface-subtle, radius lg, shadow card
  a11y      QR graphic includes accessible description & textual pairing code fallback; expiry countdown uses polite live announcements only on state transitions; copy button announces "Copied" via aria-live="polite"
  used on   S03
```

## 5. DeviceRow

```
DeviceRow
  variants  mobile-client, host-pc, locked-device, revoked
  sizes     compact (single line mobile), standard (desktop table row/card)
  states    default, hover, active (selected), focus-visible, disabled (revoked actions disabled), loading (row skeleton or action spinner), error (inline action failure), empty (zero-state placeholder row)
  tokens    bg surface-elevated / surface-subtle on hover, border border, text text, text-muted metadata, danger badge for revoked, accent badge for Device Lock, radius md
  a11y      semantic list item or table row; interactive controls (Device Lock switch, Revoke button) include device name in aria-label (e.g., "Revoke Pixel 9 Pro"); revoked state announced via text badge
  used on   S03, S15
```

## 6. MonitorLayoutGrid

```
MonitorLayoutGrid
  variants  physical-only, with-virtual, kvm-4-edge
  sizes     sm (compact mobile preview), md (dashboard canvas), lg (full host editor)
  states    default, hover (tile highlight), active (selected monitor / dragging edge), focus-visible (keyboard tile select), disabled, loading (grid skeleton), error (display enumeration failed), empty (no monitors detected)
  tokens    bg surface, border border, active tile border accent + bg accent-subtle, virtual tile dashed border accent, text text, radius lg
  a11y      roving tabindex or button tiles with aria-pressed for active monitor; keyboard alternative controls (arrow buttons or edge selector) alongside pointer drag-and-drop
  used on   S04, S05, S11
```

## 7. FloatingControlBar

```
FloatingControlBar
  variants  collapsed-pill, expanded-bar
  sizes     sm (mobile overlay), md (browser stream viewer)
  states    default, hover, active (dragging / pinned-kb-open), focus-visible, disabled (disconnected), loading (reconnecting indicator), error (transport warning dot), empty (hidden when stream unmounted)
  tokens    bg canvas-surface, text on-canvas, muted on-canvas-muted, active toggle bg accent text on-accent, radius pill / lg, shadow floating
  a11y      role="toolbar" aria-label="Remote stream controls"; toggle buttons expose aria-pressed; collapse/expand exposes aria-expanded; Escape collapses expanded drawer; minimum 40px touch targets
  used on   S09, /preview-stream
```

## 8. QualitySliderGroup

```
QualitySliderGroup
  variants  resolution-fps, bitrate, chroma-444
  sizes     md (drawer width)
  states    default, hover, active, focus-visible, disabled, loading, error (invalid combination warning), empty (awaiting host capability handshake), plan-gated (locked slider with tier badge)
  tokens    bg surface, border border, slider track border-input, active fill accent, text text, text-muted unit readout, radius md
  a11y      native <input type="range"> or segmented <button role="radio"> with explicit <label>, aria-valuetext (e.g., "1080p at 60 frames per second"), and aria-disabled with plan explanation when tier-gated
  used on   S10, /preview-stream
```

## 9. AuthForm

```
AuthForm
  variants  email-signin, email-signup, oauth, password-reset
  sizes     md (max 420px centered card)
  states    default (empty), hover, active (valid/editing), focus-visible, disabled, loading (submitting), error (field + form-level alert), empty (initial blank fields)
  tokens    bg surface-elevated, border border, input border border-input, focus ring accent, danger inline errors in danger-subtle, radius lg, shadow card
  a11y      real <form> with associated <label htmlFor>; aria-invalid and aria-describedby linking inline error text; form-level error rendered with role="alert"; autocomplete attributes set (`email`, `current-password`, `new-password`)
  used on   S14
```

## 10. PricingTierCard

```
PricingTierCard
  variants  free, pro, premium, ultra
  sizes     md (grid column), lg (featured card)
  states    default, hover, active (current-plan / highlighted), focus-visible, disabled (current plan button), loading (checkout redirect), error (checkout unavailable), empty (skeleton card)
  tokens    bg surface-elevated, highlighted border 2px accent + shadow pop, current-plan badge bg success-subtle text success, price text xl/700, radius lg
  a11y      article or section heading with tier name and explicit price/period text; feature checklist uses <ul> with accessible check/lock descriptions; CTA button clearly names tier ("Upgrade to Pro")
  used on   S12, S13, S16
```

## 11. ConfirmModal

```
ConfirmModal
  variants  revoke-device, delete-account, uac-install
  sizes     sm 420px, md 520px
  states    default (open), hover, active, focus-visible, disabled (confirmation text mismatch), loading (confirming), error (server failure banner inside modal), empty (closed / unmounted)
  tokens    backdrop rgba(15, 20, 32, 0.56), surface bg surface-elevated, border border, danger CTA for destructive variants, radius lg, shadow pop
  a11y      role="dialog" aria-modal="true" aria-labelledby + aria-describedby; Escape closes unless confirming; traps keyboard focus while open and restores focus to trigger on close
  used on   S03, S04, S15, S16
```

## 12. Toast

```
Toast
  variants  info, success, warning, error
  sizes     md (max 380px width)
  states    default (visible), hover (pause auto-dismiss), active (entering / dismissing), focus-visible (close button focus), disabled, loading (progress indicator), error (error variant), empty (queue empty)
  tokens    info: bg surface-elevated border border text text
            success: bg success-subtle border success text success
            warning: bg warning-subtle border warning text warning
            error: bg danger-subtle border danger text danger
            radius md, shadow pop, motion base
  a11y      role="status" aria-live="polite" for info/success; role="alert" aria-live="assertive" for error/warning; dismiss button has aria-label="Dismiss notification"
  used on   S01-S16
```
