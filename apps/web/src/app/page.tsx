import React from 'react';
import Link from 'next/link';
import {
  ArrowRight,
  Cpu,
  Globe,
  Layers,
  MessageSquareText,
  Mic,
  Monitor,
  QrCode,
  RotateCcw,
  ShieldCheck,
  Smartphone,
  Sparkles,
} from 'lucide-react';
import { PricingTierCard, StatusBadge } from '@/components/ui';
import { TIER_ORDER, TIER_SPECS } from '@/lib/tiers';

const howItWorksSteps = [
  {
    step: '01',
    icon: Monitor,
    title: 'Run TetherPane on Windows',
    description:
      'Launch the native Rust host on Windows 10/11. No cloud account, credit card, or VPN plumbing required on local Wi-Fi.',
  },
  {
    step: '02',
    icon: QrCode,
    title: 'Scan the rotating QR code',
    description:
      'Point TetherPane Viewer on your Android phone or tablet at the desk QR code to pair in seconds with ephemeral X25519 keys.',
  },
  {
    step: '03',
    icon: Sparkles,
    title: 'Extend, blank, or speak locally',
    description:
      'Drag windows onto a HiDPI virtual display, blank your physical monitor, or speak commands straight to your local coding agents.',
  },
];

const differentiators = [
  {
    icon: Cpu,
    title: 'Text-Sharp 4:4:4 with live latency and FPS',
    description:
      'Enable Ultra’s Text-Sharp preset to preserve fine color detail in code and UI text. The stream overlay shows live latency and frame rate.',
  },
  {
    icon: RotateCcw,
    title: 'Safe-mode display topology rollback',
    description:
      'A signed recovery guard saves your physical monitor layout before attaching a virtual display so Windows can restore it after a crash or disconnect.',
  },
  {
    icon: Layers,
    title: 'One-click virtual display presets',
    description:
      'Extend your desktop with a 1080p, 1440p, 4K, or portrait tablet preset with matching display scaling.',
  },
  {
    icon: MessageSquareText,
    title: 'Always-visible actionable transcript cards',
    description:
      'Read the command transcript and action summary alongside the spoken reply. The cards redact detected passwords and keys.',
  },
  {
    icon: Mic,
    title: 'Local voice with zero telemetry and chunked media',
    description:
      'Speech recognition, speech synthesis, and the 13-tool MCP bridge run on your hardware. Raw WAV samples are purged after voice cloning. Premium and Ultra support chunked media and file sync.',
  },
  {
    icon: Globe,
    title: 'Native UTF-8 IME input',
    description:
      'Send committed Vietnamese, CJK, accented text, and emoji to Windows as UTF-8 text frames.',
  },
];

const faqs = [
  {
    q: 'Does LAN streaming work without an account?',
    a: 'Yes. Free ($0 forever) runs completely offline on local Wi-Fi with zero cloud login required — including 1080p 30 FPS remote desktop, Virtual Extended Display, Privacy Screen, offline STT/TTS, and the 13-tool MCP server.',
  },
  {
    q: 'Is my voice audio uploaded to the cloud?',
    a: 'Voice processing stays on your hardware. Raw WAV clips are deleted after speaker embedding extraction. When you choose 4G/5G relay, relay nodes forward encrypted stream data without access to the decryption keys.',
  },
  {
    q: 'How does Device Lock and instant revocation work?',
    a: 'On Premium and Ultra, Device Lock binds each paired Android client to its Ed25519 public-key fingerprint. Revoking a lost device from your Dashboard returns HTTP 403 immediately and dispatches a signed kill-session signal to drop active relay streams at once.',
  },
  {
    q: 'Can I cancel a paid plan or delete my account in one click?',
    a: 'Manage web billing in the Stripe Customer Portal and Android billing in Google Play. Use Delete Account in Account Settings to erase your TetherPane account and revoke its entitlements.',
  },
];

export default function LandingPage() {
  const windowsDownload = process.env.NEXT_PUBLIC_WINDOWS_DOWNLOAD_URL;
  const androidDownload = process.env.NEXT_PUBLIC_ANDROID_DOWNLOAD_URL;

  return (
    <div>
      {/* 1. Hero */}
      <section className="border-b border-border bg-surface">
        <div className="mx-auto max-w-container px-4 py-16 sm:px-6 lg:py-24">
          <div className="grid gap-10 lg:grid-cols-12 lg:items-center">
            <div className="lg:col-span-7">
              <div className="inline-flex items-center gap-2 rounded-pill border border-border bg-bg px-3 py-1">
                <StatusBadge variant="online-lan" label="Free Forever on LAN" size="sm" />
                <span className="text-xs font-medium text-text-muted">
                  Windows 10/11 Host + Android Viewer · Local-First Voice &amp; MCP
                </span>
              </div>

              <h1 className="mt-5 text-4xl font-bold tracking-tight text-text sm:text-5xl">
                Crisp 4:4:4 remote screens and local AI voice, tethered to your desk.
              </h1>

              <p className="mt-4 max-w-2xl text-base leading-relaxed text-text-muted">
                Turn any Android phone or tablet into a low-latency Windows monitor, extended
                display, and local-first voice bridge — zero cloud audio uploads, zero VPN plumbing.
              </p>

              <div className="mt-8 flex flex-wrap items-center gap-3">
                <Link
                  href={windowsDownload || '#downloads'}
                  className="inline-flex h-12 items-center justify-center gap-2 rounded-md bg-accent px-5 text-sm font-semibold text-on-accent hover:bg-accent-hover shadow-card transition-colors"
                >
                  <span>Download for Windows</span>
                  <ArrowRight className="h-4 w-4" aria-hidden="true" />
                </Link>
                <Link
                  href="/dashboard"
                  className="inline-flex h-12 items-center justify-center rounded-md border border-border-input bg-surface-elevated px-5 text-sm font-semibold text-text hover:bg-surface-subtle transition-colors"
                >
                  Open Dashboard
                </Link>
                <Link
                  href="/preview-stream"
                  className="inline-flex h-12 items-center justify-center rounded-md px-4 text-sm font-semibold text-accent hover:bg-accent-subtle transition-colors"
                >
                  Live Stream Preview
                </Link>
              </div>
            </div>

            {/* Product Preview Visual */}
            <div className="lg:col-span-5">
              <div className="rounded-lg border border-border bg-canvas p-5 text-on-canvas shadow-floating space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-on-canvas/10 pb-3">
                  <div className="flex items-center gap-2">
                    <Monitor className="h-4 w-4 text-accent" aria-hidden="true" />
                    <span className="font-mono text-xs">Workstation-Win11 · 2560×1440</span>
                  </div>
                  <span className="inline-flex items-center gap-1.5 rounded-pill bg-canvas-surface px-2.5 py-0.5 font-mono text-[11px] font-semibold text-on-canvas border border-on-canvas/15">
                    <span className="h-2 w-2 rounded-pill bg-accent" aria-hidden="true" />
                    Example monitor layout
                  </span>
                </div>

                {/* Host Monitor + Virtual Display Layout Preview */}
                <div className="grid grid-cols-2 gap-3">
                  <div className="rounded-md border border-on-canvas/20 bg-canvas-surface p-3">
                    <p className="font-mono text-[11px] text-on-canvas-muted">Display 1 · Physical</p>
                    <p className="mt-1 font-mono text-xs font-semibold text-on-canvas">2560×1440 · 144 Hz</p>
                    <p className="mt-2 text-[11px] text-on-canvas-muted">Privacy Curtain: Blanked</p>
                  </div>
                  <div className="rounded-md border border-dashed border-accent bg-canvas-surface p-3">
                    <p className="font-mono text-[11px] text-on-canvas-muted">Display 2 · Virtual HiDPI</p>
                    <p className="mt-1 font-mono text-xs font-semibold text-on-canvas">2560×1600 · 60 Hz</p>
                    <p className="mt-2 text-[11px] text-on-canvas-muted">Rollback Guard: Armed</p>
                  </div>
                </div>

                <div className="grid grid-cols-2 gap-3 text-xs">
                  <div className="rounded-md bg-canvas-surface p-3">
                    <p className="text-on-canvas-muted">Transport E2EE</p>
                    <p className="mt-1 font-mono font-semibold text-on-canvas">Encrypted relay</p>
                  </div>
                  <div className="rounded-md bg-canvas-surface p-3">
                    <p className="text-on-canvas-muted">Voice &amp; Agents</p>
                    <p className="mt-1 font-mono font-semibold text-on-canvas">100% Local · 13 MCP</p>
                  </div>
                </div>

                <div className="flex items-center justify-between border-t border-on-canvas/10 pt-3 text-xs">
                  <span className="font-mono text-on-canvas-muted">
                    UTF-8 IME &amp; Actionable Transcript Ready
                  </span>
                  <Link
                    href="/preview-stream"
                    className="font-semibold text-on-canvas underline decoration-accent underline-offset-4 hover:opacity-90"
                  >
                    Try Viewer →
                  </Link>
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>

      {/* 2. The Problem */}
      <section className="mx-auto max-w-container px-4 py-16 sm:px-6">
        <div className="max-w-2xl">
          <p className="text-xs font-semibold uppercase tracking-wider text-accent">
            Why We Built TetherPane
          </p>
          <h2 className="mt-2 text-2xl font-bold tracking-tight text-text">
            Built to fix the two frustrations remote developers hit every day
          </h2>
        </div>

        <div className="mt-8 grid gap-5 md:grid-cols-2">
          <article className="rounded-lg border border-border bg-surface p-6">
            <h3 className="text-base font-semibold text-text">
              Blurry code editors &amp; fragile virtual-display hacks
            </h3>
            <p className="mt-2 text-sm leading-relaxed text-text-muted">
              Gaming streamers crush small IDE fonts with 4:2:0 chroma subsampling, DIY virtual
              display drivers require painful manual setup and can leave monitors stranded after a
              crash, and mobile remote keyboards routinely break non-ASCII and IME text input.
            </p>
          </article>
          <article className="rounded-lg border border-border bg-surface p-6">
            <h3 className="text-base font-semibold text-text">
              Cloud voice uploads &amp; surprise commercial paywalls
            </h3>
            <p className="mt-2 text-sm leading-relaxed text-text-muted">
              Voice companions ship private microphone audio to third-party servers or drop silent
              audio blobs you cannot read in meetings — while legacy remote desktop vendors gate
              basic local LAN use behind enterprise per-seat licenses and hard-to-cancel billing.
            </p>
          </article>
        </div>
      </section>

      {/* 3. How It Works (3 Steps) */}
      <section className="border-y border-border bg-surface">
        <div className="mx-auto max-w-container px-4 py-14 sm:px-6">
          <div className="max-w-2xl">
            <p className="text-xs font-semibold uppercase tracking-wider text-accent">
              How It Works
            </p>
            <h2 className="mt-2 text-2xl font-bold tracking-tight text-text">
              Connects via QR code on your desk in seconds
            </h2>
          </div>

          <div className="mt-8 grid gap-5 md:grid-cols-3">
            {howItWorksSteps.map((item) => {
              const Icon = item.icon;
              return (
                <div
                  key={item.step}
                  className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card"
                >
                  <div className="flex items-center justify-between">
                    <span className="flex h-10 w-10 items-center justify-center rounded-md bg-accent-subtle text-accent">
                      <Icon className="h-5 w-5" aria-hidden="true" />
                    </span>
                    <span className="font-mono text-xs font-semibold text-text-muted">
                      Step {item.step}
                    </span>
                  </div>
                  <h3 className="mt-4 text-base font-semibold text-text">{item.title}</h3>
                  <p className="mt-1.5 text-sm leading-relaxed text-text-muted">
                    {item.description}
                  </p>
                </div>
              );
            })}
          </div>
        </div>
      </section>

      {/* 4. Lead Differentiators (The 6 Entrepreneur Fixes) */}
      <section className="mx-auto max-w-container px-4 py-16 sm:px-6">
        <h2 className="text-2xl font-bold tracking-tight text-text">
          Tools for working remotely from Android
        </h2>

        <div className="mt-8 grid gap-5 sm:grid-cols-2 lg:grid-cols-3">
          {differentiators.map((item) => {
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

      {/* 5. Security Highlights */}
      <section id="security" className="border-y border-border bg-surface">
        <div className="mx-auto max-w-container px-4 py-14 sm:px-6">
          <div className="flex flex-col gap-6 lg:flex-row lg:items-center lg:justify-between">
            <div className="max-w-2xl">
              <div className="inline-flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-success">
                <ShieldCheck className="h-4 w-4" aria-hidden="true" />
                <span>Zero-Knowledge Privacy Architecture</span>
              </div>
              <h2 className="mt-2 text-2xl font-bold tracking-tight text-text">
                Your devices keep the keys. Relay nodes forward encrypted media.
              </h2>
              <p className="mt-2 text-sm leading-relaxed text-text-muted">
                Host and client establish ephemeral X25519 keys directly. Voice processing stays
                on your hardware, and raw voice samples are deleted after speaker embedding extraction.
              </p>
            </div>
            <div className="flex flex-wrap gap-3">
              <Link
                href="/privacy"
                className="inline-flex h-10 items-center justify-center rounded-md border border-border-input bg-surface-elevated px-4 text-sm font-semibold text-text hover:bg-surface-subtle"
              >
                Read Privacy Policy
              </Link>
              <Link
                href="/dashboard"
                className="inline-flex h-10 items-center justify-center rounded-md bg-accent px-4 text-sm font-semibold text-on-accent hover:bg-accent-hover"
              >
                Device Lock Controls
              </Link>
            </div>
          </div>
        </div>
      </section>

      {/* 6. Pricing Table */}
      <section className="mx-auto max-w-container px-4 py-16 sm:px-6">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
          <div>
            <h2 className="text-2xl font-bold tracking-tight text-text">
              Free forever on local Wi-Fi. Flat-rate 4G/5G relay when you roam.
            </h2>
            <p className="mt-1 text-sm text-text-muted">
              No account needed on LAN. Save 2 months on annual billing, or cancel Pro in one click.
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
                ctaLabel={tierId === 'free' ? 'Start Free on LAN' : `Choose ${spec.name}`}
              />
            );
          })}
        </div>
      </section>

      {/* 7. FAQ */}
      <section id="faq" className="border-t border-border bg-surface">
        <div className="mx-auto max-w-container px-4 py-14 sm:px-6">
          <h2 className="text-2xl font-bold tracking-tight text-text">
            Frequently Asked Questions
          </h2>
          <div className="mt-6 grid gap-5 md:grid-cols-2">
            {faqs.map((item) => (
              <article
                key={item.q}
                className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card"
              >
                <h3 className="text-sm font-semibold text-text">{item.q}</h3>
                <p className="mt-2 text-sm leading-relaxed text-text-muted">{item.a}</p>
              </article>
            ))}
          </div>
        </div>
      </section>

      {/* 8. Downloads & Final CTA */}
      <section id="downloads" className="border-t border-border bg-bg">
        <div className="mx-auto max-w-container px-4 py-14 sm:px-6">
          <div className="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
            <div>
              <h2 className="text-xl font-bold text-text">Download TetherPane Clients</h2>
              <p className="mt-1 text-sm text-text-muted">
                Install the Windows host and Android viewer, then pair them over local Wi-Fi.
              </p>
            </div>
            <div className="flex flex-wrap gap-2">
              <Link
                href="/signup"
                className="inline-flex h-10 items-center justify-center rounded-md bg-accent px-4 text-sm font-semibold text-on-accent hover:bg-accent-hover"
              >
                Create Workspace
              </Link>
              <Link
                href="/preview-stream"
                className="inline-flex h-10 items-center justify-center rounded-md border border-border-input bg-surface-elevated px-4 text-sm font-semibold text-text hover:bg-surface-subtle"
              >
                Open Preview Stream
              </Link>
            </div>
          </div>

          <div className="mt-6 grid gap-4 sm:grid-cols-2">
            <div className="flex items-start justify-between gap-4 rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
              <div className="flex items-start gap-3">
                <Monitor className="mt-0.5 h-5 w-5 text-accent" aria-hidden="true" />
                <div>
                  <h3 className="text-sm font-semibold text-text">
                    TetherPane Host for Windows 10/11
                  </h3>
                  <p className="mt-1 text-xs text-text-muted">
                    x64 native Rust host · DXGI capture, Virtual Display safe-mode rollback, local
                    STT/TTS &amp; 13-tool MCP bridge.
                  </p>
                </div>
              </div>
              {windowsDownload ? (
                <Link href={windowsDownload} className="whitespace-nowrap text-xs font-semibold text-accent underline">
                  Download x64
                </Link>
              ) : (
                <span className="text-xs text-text-muted">Installer pending</span>
              )}
            </div>

            <div className="flex items-start justify-between gap-4 rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
              <div className="flex items-start gap-3">
                <Smartphone className="mt-0.5 h-5 w-5 text-accent" aria-hidden="true" />
                <div>
                  <h3 className="text-sm font-semibold text-text">
                    TetherPane Viewer for Android
                  </h3>
                  <p className="mt-1 text-xs text-text-muted">
                    Android 11+ · Hardware MediaCodec decode, CameraX QR pairing, 4:4:4 HUD, UTF-8
                    IME &amp; stylus tilt input.
                  </p>
                </div>
              </div>
              {androidDownload ? (
                <Link href={androidDownload} className="whitespace-nowrap text-xs font-semibold text-accent underline">
                  Get Android app
                </Link>
              ) : (
                <span className="text-xs text-text-muted">Release pending</span>
              )}
            </div>
          </div>

          <p className="mt-6 text-xs text-text-muted">
            Infrastructure subprocessors: Supabase, Stripe, Google Play, Fly.io, and Resend. Review
            our{' '}
            <Link href="/privacy" className="font-semibold text-accent hover:underline">
              Privacy Policy
            </Link>{' '}
            and{' '}
            <Link href="/terms" className="font-semibold text-accent hover:underline">
              Terms of Service
            </Link>
            .
          </p>
        </div>
      </section>
    </div>
  );
}
