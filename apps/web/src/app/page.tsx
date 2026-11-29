import React from 'react';
import Link from 'next/link';
import {
  ArrowRight,
  Cpu,
  EyeOff,
  KeyRound,
  Layers,
  Monitor,
  ShieldCheck,
  Smartphone,
  Wifi,
} from 'lucide-react';
import { PricingTierCard, StatusBadge } from '@/components/ui';
import { TIER_ORDER, TIER_SPECS } from '@/lib/tiers';

const featureCards = [
  {
    icon: Cpu,
    title: 'Hardware-Accelerated Streaming',
    description:
      'DXGI desktop capture with GPU H.264/HEVC encoding on Windows and MediaCodec surface decoding on Android from 1080p 30 FPS up to 4K 120 FPS 4:4:4.',
  },
  {
    icon: Layers,
    title: 'HiDPI Virtual Extended Display',
    description:
      'Turn any Android tablet into a crisp secondary monitor on Windows with custom resolution, refresh rate, and mixed-DPI layout stitching.',
  },
  {
    icon: EyeOff,
    title: 'Host Privacy Curtain & PC Audio',
    description:
      'Blank the physical Windows display during remote control while streaming low-latency system audio directly to your mobile client.',
  },
  {
    icon: Wifi,
    title: 'Local-First LAN + E2EE 4G/5G Relay',
    description:
      'Pair over local Wi-Fi with zero cloud dependency on Free, or roam seamlessly over 4G/5G via zero-knowledge end-to-end encrypted relay nodes.',
  },
  {
    icon: KeyRound,
    title: 'Device Lock & Instant 403 Revocation',
    description:
      'Bind paired devices to Ed25519 hardware fingerprints and sever lost phones within a second from your web account portal.',
  },
  {
    icon: Monitor,
    title: 'Multi-PC KVM & Transient Clipboard',
    description:
      'Glide mouse, keyboard, and in-memory clipboard across up to 10 Windows workstations arranged on all four screen edges.',
  },
];

export default function LandingPage() {
  return (
    <div>
      {/* Hero */}
      <section className="border-b border-border bg-surface">
        <div className="mx-auto max-w-container px-4 py-16 sm:px-6 lg:py-24">
          <div className="grid gap-10 lg:grid-cols-12 lg:items-center">
            <div className="lg:col-span-7">
              <div className="inline-flex items-center gap-2 rounded-pill border border-border bg-bg px-3 py-1">
                <StatusBadge variant="online-lan" label="Local-First LAN" size="sm" />
                <span className="text-xs font-medium text-text-muted">
                  Windows 11 Host + Android Client · Clean-Room Architecture
                </span>
              </div>

              <h1 className="mt-5 text-4xl font-bold tracking-tight text-text sm:text-5xl">
                Your Windows workstation, streamed or extended to Android at native speed.
              </h1>

              <p className="mt-4 max-w-2xl text-base leading-relaxed text-text-muted">
                StageDesk pairs your Windows PC with your Android phone or tablet over local Wi-Fi
                or an end-to-end encrypted 4G/5G relay. Work with touch, trackpad, 320ms hold-drag,
                pinned hotkeys, stylus tilt, and instant host screen blanking.
              </p>

              <div className="mt-8 flex flex-wrap items-center gap-3">
                <Link
                  href="/signup"
                  className="inline-flex h-12 items-center justify-center gap-2 rounded-md bg-accent px-5 text-sm font-semibold text-on-accent hover:bg-accent-hover shadow-card transition-colors"
                >
                  <span>Start Free on LAN</span>
                  <ArrowRight className="h-4 w-4" aria-hidden="true" />
                </Link>
                <Link
                  href="/pricing"
                  className="inline-flex h-12 items-center justify-center rounded-md border border-border-input bg-surface-elevated px-5 text-sm font-semibold text-text hover:bg-surface-subtle transition-colors"
                >
                  Compare 4 Plans
                </Link>
                <Link
                  href="/preview-stream"
                  className="inline-flex h-12 items-center justify-center rounded-md px-4 text-sm font-semibold text-accent hover:bg-accent-subtle transition-colors"
                >
                  Open Browser Stream Viewer
                </Link>
              </div>
            </div>

            <div className="lg:col-span-5">
              <div className="rounded-lg border border-border bg-canvas p-5 text-on-canvas shadow-floating">
                <div className="flex items-center justify-between border-b border-on-canvas/10 pb-3">
                  <div className="flex items-center gap-2">
                    <Monitor className="h-4 w-4 text-accent" aria-hidden="true" />
                    <span className="font-mono text-xs">Studio-RTX4080 · 2560×1440 @ 60 FPS</span>
                  </div>
                  <StatusBadge variant="online-relay" label="AES-256-GCM" size="sm" />
                </div>
                <div className="mt-4 grid grid-cols-2 gap-3 text-xs">
                  <div className="rounded-md bg-canvas-surface p-3">
                    <p className="text-on-canvas-muted">Transport</p>
                    <p className="mt-1 font-mono font-semibold text-on-canvas">X25519 + E2EE</p>
                  </div>
                  <div className="rounded-md bg-canvas-surface p-3">
                    <p className="text-on-canvas-muted">Offline Grace</p>
                    <p className="mt-1 font-mono font-semibold text-on-canvas">Ed25519 24h Ticket</p>
                  </div>
                  <div className="rounded-md bg-canvas-surface p-3">
                    <p className="text-on-canvas-muted">Display Mode</p>
                    <p className="mt-1 font-mono font-semibold text-on-canvas">Virtual HiDPI</p>
                  </div>
                  <div className="rounded-md bg-canvas-surface p-3">
                    <p className="text-on-canvas-muted">Privacy Curtain</p>
                    <p className="mt-1 font-mono font-semibold text-on-canvas">Host Blanked</p>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>

      {/* Feature grid */}
      <section className="mx-auto max-w-container px-4 py-16 sm:px-6">
        <div className="max-w-2xl">
          <h2 className="text-2xl font-bold tracking-tight text-text">
            Built for daily engineering, design, and studio workflows
          </h2>
          <p className="mt-2 text-sm text-text-muted">
            Every layer from DXGI screen capture to Ed25519 offline-grace entitlements is designed
            for sub-frame responsiveness and zero cloud spying.
          </p>
        </div>

        <div className="mt-8 grid gap-5 sm:grid-cols-2 lg:grid-cols-3">
          {featureCards.map((item) => {
            const Icon = item.icon;
            return (
              <div
                key={item.title}
                className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card"
              >
                <div className="flex h-10 w-10 items-center justify-center rounded-md bg-accent-subtle text-accent">
                  <Icon className="h-5 w-5" aria-hidden="true" />
                </div>
                <h3 className="mt-4 text-base font-semibold text-text">{item.title}</h3>
                <p className="mt-1.5 text-sm leading-relaxed text-text-muted">{item.description}</p>
              </div>
            );
          })}
        </div>
      </section>

      {/* Security Highlights */}
      <section id="security" className="border-y border-border bg-surface">
        <div className="mx-auto max-w-container px-4 py-14 sm:px-6">
          <div className="flex flex-col gap-6 lg:flex-row lg:items-center lg:justify-between">
            <div className="max-w-2xl">
              <div className="inline-flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-success">
                <ShieldCheck className="h-4 w-4" aria-hidden="true" />
                <span>Zero-Knowledge Privacy Architecture</span>
              </div>
              <h2 className="mt-2 text-2xl font-bold tracking-tight text-text">
                Plaintext video, audio, and clipboard never touch our servers.
              </h2>
              <p className="mt-2 text-sm leading-relaxed text-text-muted">
                Host and client establish ephemeral X25519 keys directly and wrap every video,
                audio, and input frame in AES-256-GCM before transport. Regional relay nodes only
                forward opaque ciphertext bytes and honor signed instant revocation kill signals.
              </p>
            </div>
            <div className="flex flex-wrap gap-3">
              <Link
                href="/dashboard"
                className="inline-flex h-10 items-center justify-center rounded-md border border-border-input bg-surface-elevated px-4 text-sm font-semibold text-text hover:bg-surface-subtle"
              >
                Inspect Device Lock Controls
              </Link>
            </div>
          </div>
        </div>
      </section>

      {/* Pricing preview */}
      <section className="mx-auto max-w-container px-4 py-16 sm:px-6">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
          <div>
            <h2 className="text-2xl font-bold tracking-tight text-text">
              Transparent plans from free LAN to 4K 120 FPS Ultra
            </h2>
            <p className="mt-1 text-sm text-text-muted">
              Start free on local Wi-Fi with zero credit card. Upgrade or cancel in one click.
            </p>
          </div>
          <Link href="/pricing" className="text-sm font-semibold text-accent hover:underline">
            View full comparison table →
          </Link>
        </div>

        <div className="mt-8 grid gap-5 sm:grid-cols-2 lg:grid-cols-4">
          {TIER_ORDER.map((tierId) => {
            const spec = TIER_SPECS[tierId];
            return (
              <PricingTierCard
                key={tierId}
                variant={tierId}
                name={spec.name}
                priceLabel={spec.priceLabel}
                tagline={spec.tagline}
                features={spec.features}
                highlighted={tierId === 'pro'}
                ctaLabel={tierId === 'free' ? 'Get Started Free' : `Choose ${spec.name}`}
              />
            );
          })}
        </div>
      </section>

      {/* Download placeholders */}
      <section id="downloads" className="border-t border-border bg-surface">
        <div className="mx-auto max-w-container px-4 py-14 sm:px-6">
          <h2 className="text-xl font-bold text-text">Download StageDesk Clients</h2>
          <p className="mt-1 text-sm text-text-muted">
            Installers will be published here following final signing in deployment.
          </p>
          <div className="mt-6 grid gap-4 sm:grid-cols-2">
            <div className="flex items-start justify-between gap-4 rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
              <div className="flex items-start gap-3">
                <Monitor className="mt-0.5 h-5 w-5 text-accent" aria-hidden="true" />
                <div>
                  <h3 className="text-sm font-semibold text-text">StageDesk Host for Windows 10/11</h3>
                  <p className="mt-1 text-xs text-text-muted">
                    x64 native Rust + Tauri v2 host · DXGI capture, Virtual Display Driver hook, optional UAC service.
                  </p>
                </div>
              </div>
              <span className="rounded-pill bg-surface-subtle px-2.5 py-1 text-xs font-semibold text-text-muted whitespace-nowrap">
                v0.1.0 Preview
              </span>
            </div>

            <div className="flex items-start justify-between gap-4 rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
              <div className="flex items-start gap-3">
                <Smartphone className="mt-0.5 h-5 w-5 text-accent" aria-hidden="true" />
                <div>
                  <h3 className="text-sm font-semibold text-text">StageDesk Viewer for Android</h3>
                  <p className="mt-1 text-xs text-text-muted">
                    Android 11+ · Hardware MediaCodec decode, CameraX QR pairing, touch/trackpad/stylus input.
                  </p>
                </div>
              </div>
              <span className="rounded-pill bg-surface-subtle px-2.5 py-1 text-xs font-semibold text-text-muted whitespace-nowrap">
                Closed Beta APK
              </span>
            </div>
          </div>
        </div>
      </section>
    </div>
  );
}
