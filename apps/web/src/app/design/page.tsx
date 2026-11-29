'use client';

import React, { useState } from 'react';
import {
  AuthForm,
  Button,
  ConfirmModal,
  DeviceRow,
  FloatingControlBar,
  MonitorLayoutGrid,
  PricingTierCard,
  QrCard,
  QualitySliderGroup,
  StatusBadge,
  TierGateBanner,
  Toast,
} from '@/components/ui';

export default function DesignSystemShowcasePage() {
  const [modalOpen, setModalOpen] = useState(false);
  const [barExpanded, setBarExpanded] = useState(true);
  const [kbOpen, setKbOpen] = useState(false);
  const [privacyOn, setPrivacyOn] = useState(false);
  const [audioOn, setAudioOn] = useState(true);
  const [activeMon, setActiveMon] = useState('mon-1');
  const [resolution, setResolution] = useState<'1080p' | '1440p' | '4K'>('1440p');
  const [fps, setFps] = useState<30 | 60 | 120>(60);
  const [bitrate, setBitrate] = useState(24);
  const [chroma444, setChroma444] = useState(false);
  const [bannerDismissed, setBannerDismissed] = useState(false);

  return (
    <div className="mx-auto max-w-container px-4 py-10 sm:px-6 space-y-12">
      <header className="border-b border-border pb-6">
        <p className="text-xs font-semibold uppercase tracking-wider text-accent">
          /replica-design · Clean-Room System
        </p>
        <h1 className="mt-2 text-3xl font-bold tracking-tight text-text">
          TetherPane Design System Primitives
        </h1>
        <p className="mt-2 max-w-2xl text-sm text-text-muted">
          All 12 primitives wired strictly to CSS custom properties from{' '}
          <code className="font-mono text-xs bg-surface-subtle px-1.5 py-0.5 rounded-sm">
            replica/design/tokens.css
          </code>{' '}
          with zero raw hex values and WCAG 2.2 AA contrast verification.
        </p>
      </header>

      {/* 1. Button */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">1. Button</h2>
        <div className="flex flex-wrap items-center gap-3 rounded-lg border border-border bg-surface p-5">
          <Button variant="primary">Primary</Button>
          <Button variant="secondary">Secondary</Button>
          <Button variant="ghost">Ghost</Button>
          <Button variant="danger">Danger</Button>
          <Button variant="primary" size="sm">Small</Button>
          <Button variant="primary" size="lg">Large</Button>
          <Button variant="primary" loading>Loading</Button>
          <Button variant="secondary" disabled>Disabled</Button>
        </div>
      </section>

      {/* 2. StatusBadge */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">2. StatusBadge</h2>
        <div className="flex flex-wrap items-center gap-3 rounded-lg border border-border bg-surface p-5">
          <StatusBadge variant="online-lan" />
          <StatusBadge variant="online-relay" />
          <StatusBadge variant="offline" />
          <StatusBadge variant="plan-locked" />
          <StatusBadge variant="error" />
          <StatusBadge loading />
        </div>
      </section>

      {/* 3. TierGateBanner */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">3. TierGateBanner</h2>
        <div className="space-y-3">
          <TierGateBanner
            variant="pro"
            title="E2EE 4G/5G Cloud Relay"
            description="Connect to your linked Windows workstation from outside your local Wi-Fi network."
            onUpgrade={() => {}}
            dismissed={bannerDismissed}
            onDismiss={() => setBannerDismissed(true)}
          />
          {bannerDismissed && (
            <Button size="sm" variant="secondary" onClick={() => setBannerDismissed(false)}>
              Restore dismissed banner
            </Button>
          )}
          <TierGateBanner
            variant="premium"
            title="Hardware-Bound Device Lock"
            description="Bind each Android viewer to its cryptographic device fingerprint with instant HTTP 403 revocation."
            onUpgrade={() => {}}
          />
          <TierGateBanner
            variant="ultra"
            title="4K 120 FPS · 4:4:4 Chroma · Stylus Tilt"
            description="Unlock lossless text chroma subsampling, pen pressure forwarding, and 10-PC 4-edge KVM."
            onUpgrade={() => {}}
          />
        </div>
      </section>

      {/* 4. QrCard */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">4. QrCard</h2>
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <QrCard state="ready" pairingCode="SD-492-X7M" lanAddress="192.168.1.42:48200" />
          <QrCard state="loading" />
          <QrCard variant="expired-refresh" onRefresh={() => {}} />
          <QrCard state="error" onRefresh={() => {}} />
        </div>
      </section>

      {/* 5. DeviceRow */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">5. DeviceRow</h2>
        <div className="space-y-3">
          <DeviceRow
            variant="host-pc"
            name="Studio-RTX4080-Win11"
            subtitle="Windows 11 · 2 physical monitors + Virtual Display · v0.1.0"
            fingerprint="hwfp_9a81f0b2c4e1"
            statusVariant="online-relay"
          />
          <DeviceRow
            variant="mobile-client"
            name="Pixel 9 Pro Tablet"
            subtitle="Android 15 · Last seen 2m ago via LAN"
            fingerprint="ed25519_4f77a9e01c8b"
            onToggleLock={() => {}}
            onRevoke={() => setModalOpen(true)}
          />
          <DeviceRow
            variant="locked-device"
            name="Galaxy Tab S9 Ultra"
            subtitle="Android 14 · Hardware-bound key active"
            fingerprint="ed25519_d201c847bb32"
            deviceLockEnabled
            onToggleLock={() => {}}
            onRevoke={() => setModalOpen(true)}
          />
          <DeviceRow
            variant="revoked"
            name="Lost Travel Phone"
            subtitle="Revoked today · Active sessions terminated"
            fingerprint="ed25519_009a1e3347aa"
            onRevoke={() => {}}
          />
          <DeviceRow variant="host-pc" name="" subtitle="" loading />
        </div>
      </section>

      {/* 6. MonitorLayoutGrid */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">6. MonitorLayoutGrid</h2>
        <div className="grid gap-4 lg:grid-cols-2">
          <MonitorLayoutGrid
            variant="with-virtual"
            activeId={activeMon}
            onSelect={setActiveMon}
            monitors={[
              { id: 'mon-1', label: 'Primary Display 1', resolution: '2560×1440', refreshHz: 144 },
              { id: 'mon-2', label: 'Virtual Extended', resolution: '2800×1752', refreshHz: 60, isVirtual: true },
            ]}
          />
          <MonitorLayoutGrid
            variant="kvm-4-edge"
            activeId="kvm-center"
            monitors={[
              { id: 'kvm-left', label: 'Render-Node-02', resolution: '1920×1080', refreshHz: 60, edge: 'left' },
              { id: 'kvm-center', label: 'Main-Workstation', resolution: '3840×2160', refreshHz: 120, edge: 'center' },
              { id: 'kvm-right', label: 'QA-Laptop-Win', resolution: '2560×1600', refreshHz: 60, edge: 'right' },
            ]}
          />
        </div>
      </section>

      {/* 7. FloatingControlBar */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">7. FloatingControlBar</h2>
        <div className="flex flex-col items-start gap-4 rounded-lg bg-canvas p-6">
          <FloatingControlBar
            variant={barExpanded ? 'expanded-bar' : 'collapsed-pill'}
            pinnedKeyboardOpen={kbOpen}
            privacyCurtainOn={privacyOn}
            audioOn={audioOn}
            onToggleExpand={() => setBarExpanded((v) => !v)}
            onToggleKeyboard={() => setKbOpen((v) => !v)}
            onTogglePrivacy={() => setPrivacyOn((v) => !v)}
            onToggleAudio={() => setAudioOn((v) => !v)}
            onSwitchMonitor={() => {}}
            onRequestIdr={() => {}}
            onOpenQuality={() => {}}
          />
          <FloatingControlBar variant="collapsed-pill" reconnecting />
        </div>
      </section>

      {/* 8. QualitySliderGroup */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">8. QualitySliderGroup</h2>
        <div className="grid gap-4 lg:grid-cols-3">
          <QualitySliderGroup
            variant="resolution-fps"
            resolution={resolution}
            fps={fps}
            onResolutionChange={setResolution}
            onFpsChange={setFps}
          />
          <QualitySliderGroup
            variant="bitrate"
            bitrateMbps={bitrate}
            onBitrateChange={setBitrate}
          />
          <QualitySliderGroup
            variant="chroma-444"
            chroma444={chroma444}
            onChromaChange={setChroma444}
            planGatedLabel="Ultra Tier"
          />
        </div>
      </section>

      {/* 9. AuthForm */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">9. AuthForm</h2>
        <div className="grid gap-6 lg:grid-cols-2">
          <AuthForm
            variant="email-signin"
            onGoogleAuth={() => {}}
            onForgotPassword={() => {}}
            onSubmit={() => {}}
          />
          <AuthForm
            variant="email-signup"
            error="Example validation error: that email address is already registered."
            onGoogleAuth={() => {}}
            onSubmit={() => {}}
          />
        </div>
      </section>

      {/* 10. PricingTierCard */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">10. PricingTierCard</h2>
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          <PricingTierCard
            variant="free"
            name="Free"
            priceLabel="$0"
            tagline="Local LAN remote desktop & virtual display"
            currentPlan
            features={['1 Windows host PC', 'Up to 1080p 30 FPS LAN', 'Touch, trackpad & pinned keyboard']}
          />
          <PricingTierCard
            variant="pro"
            name="Pro"
            priceLabel="$4.99"
            tagline="4G/5G E2EE relay & 2K 60 FPS"
            highlighted
            features={['Up to 2 Windows PCs', '2K 60 FPS + Cloud Relay', '2-PC same-OS KVM & clipboard']}
          />
          <PricingTierCard
            variant="premium"
            name="Premium"
            priceLabel="$9.99"
            tagline="4K 60 FPS & hardware Device Lock"
            features={['Up to 5 Windows PCs', '4K 60 FPS streaming', 'Hardware-bound Device Lock']}
          />
          <PricingTierCard
            variant="ultra"
            name="Ultra"
            priceLabel="$19.90"
            tagline="4K 120 FPS 4:4:4 & 10-PC 4-edge KVM"
            features={['Up to 10 Windows PCs', '4K 120 FPS + 4:4:4 + Stylus', 'Priority relay routing']}
          />
        </div>
      </section>

      {/* 11. ConfirmModal & 12. Toast */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">11. ConfirmModal &amp; 12. Toast</h2>
        <div className="flex flex-wrap items-center gap-4">
          <Button variant="danger" onClick={() => setModalOpen(true)}>
            Open Revoke ConfirmModal
          </Button>
        </div>

        <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
          <Toast variant="info" title="LAN host ready" description="Listening on 192.168.1.42:48200" onDismiss={() => {}} />
          <Toast variant="success" title="Device paired" description="Ed25519 key verified and stored." onDismiss={() => {}} />
          <Toast variant="warning" title="Offline grace active" description="Entitlement ticket valid for 23h." onDismiss={() => {}} />
          <Toast variant="error" title="Access revoked (403)" description="This device was revoked from the portal." onDismiss={() => {}} />
        </div>

        <ConfirmModal
          variant="revoke-device"
          open={modalOpen}
          title="Revoke paired device?"
          description="Any active stream or cloud relay tunnel for this device will terminate immediately and return HTTP 403 until re-paired with a new QR scan."
          confirmLabel="Revoke immediately"
          onConfirm={() => setModalOpen(false)}
          onClose={() => setModalOpen(false)}
        />
      </section>
    </div>
  );
}
