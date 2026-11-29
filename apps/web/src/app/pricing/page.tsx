'use client';

import React, { useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { ShieldCheck } from 'lucide-react';
import { PricingTierCard, Toast } from '@/components/ui';
import { TIER_ORDER, TIER_SPECS, type SubscriptionTier } from '@/lib/tiers';
import { cn } from '@/lib/cn';

const comparisonRows = [
  { label: 'Linked Windows Host PCs', values: ['1 PC', '2 PCs', '5 PCs', '10 PCs'] },
  { label: 'Max Resolution & FPS', values: ['1080p 30 FPS', '2K 60 FPS', '4K 60 FPS', '4K 120 FPS'] },
  { label: 'Text-Sharp 4:4:4 & Stylus Tilt', values: ['—', '—', '—', 'Included'] },
  { label: 'Live Latency & FPS HUD', values: ['Included', 'Included', 'Included', 'Included'] },
  {
    label: 'LAN Remote & 1-Click Virtual Display Presets',
    values: ['Included', 'Included', 'Included', 'Included'],
  },
  { label: 'Safe-Mode Display Topology Rollback', values: ['Included', 'Included', 'Included', 'Included'] },
  { label: 'E2EE 4G/5G Cloud Relay', values: ['—', 'Standard', 'High Priority', 'Top Priority'] },
  {
    label: 'Local Voice, Zero Telemetry & Personal Voice Slots',
    values: ['56 TTS + 1 slot', '56 TTS + 2 slots', '56 TTS + 5 slots', '56 TTS + Unlimited'],
  },
  {
    label: 'Media & File Attachments',
    values: ['Up to 5 MB', 'Up to 20 MB', 'Unlimited chunked', 'Unlimited chunked'],
  },
  {
    label: '13-Tool Local MCP & Actionable Transcript Cards',
    values: ['Included', 'Included', 'Included', 'Included'],
  },
  { label: 'Native UTF-8 IME Input Bridge', values: ['Included', 'Included', 'Included', 'Included'] },
  { label: 'Hardware-Bound Device Lock & 403 Revoke', values: ['—', '—', 'Included', 'Included'] },
  {
    label: 'Multi-PC KVM Mesh & RAM-Only Clipboard',
    values: ['—', '2 PCs (same OS)', 'Cross-OS 2+ PCs', 'Up to 10 PCs (4-edge)'],
  },
  { label: 'Ed25519 Offline-Grace Tickets', values: ['24h LAN', '24h Cached', '24h Cached', '24h Cached'] },
];

export default function PricingPage() {
  const router = useRouter();
  const [interval, setInterval] = useState<'month' | 'year'>('month');
  const [busyTier, setBusyTier] = useState<SubscriptionTier | null>(null);
  const [notice, setNotice] = useState<{ variant: 'info' | 'error'; title: string; desc: string } | null>(null);

  const handleSelectTier = async (tier: SubscriptionTier) => {
    if (tier === 'free') {
      router.push('/#downloads');
      return;
    }
    setBusyTier(tier);
    setNotice(null);
    try {
      const res = await fetch('/api/v1/billing/stripe/checkout', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ tier, interval }),
      });
      if (res.status === 401) {
        router.push(`/signup?tier=${tier}`);
        return;
      }
      const data = await res.json();
      if (!res.ok) {
        setNotice({ variant: 'error', title: 'Checkout error', desc: data.message ?? 'Could not start checkout.' });
      } else if (data.mode === 'stripe_live_or_test' && data.checkout_url) {
        window.location.assign(data.checkout_url);
      } else {
        router.push('/billing');
      }
    } catch {
      setNotice({ variant: 'error', title: 'Network error', desc: 'Unable to reach billing service.' });
    } finally {
      setBusyTier(null);
    }
  };

  return (
    <div className="mx-auto max-w-container px-4 py-12 sm:px-6 space-y-14">
      <header className="text-center max-w-2xl mx-auto">
        <p className="text-xs font-semibold uppercase tracking-wider text-accent">
          Candid, Flat-Rate Pricing
        </p>
        <h1 className="mt-2 text-3xl font-bold tracking-tight text-text sm:text-4xl">
          Free forever on local Wi-Fi. Transparent relay tiers when you roam.
        </h1>
        <p className="mt-3 text-sm text-text-muted">
          Local remote desktop and offline voice work without an account. Choose monthly or
          discounted annual billing and manage cancellation through the provider you paid.
        </p>

        <div className="mt-6 inline-flex rounded-pill border border-border bg-surface p-1">
          <button
            type="button"
            aria-pressed={interval === 'month'}
            onClick={() => setInterval('month')}
            className={cn(
              'rounded-pill px-4 py-1.5 text-xs font-semibold transition-colors',
              interval === 'month' ? 'bg-accent text-on-accent' : 'text-text-muted hover:text-text',
            )}
          >
            Monthly billing
          </button>
          <button
            type="button"
            aria-pressed={interval === 'year'}
            onClick={() => setInterval('year')}
            className={cn(
              'rounded-pill px-4 py-1.5 text-xs font-semibold transition-colors',
              interval === 'year' ? 'bg-accent text-on-accent' : 'text-text-muted hover:text-text',
            )}
          >
            Annual billing
          </button>
        </div>
      </header>

      {notice && (
        <div className="flex justify-center">
          <Toast
            variant={notice.variant}
            title={notice.title}
            description={notice.desc}
            onDismiss={() => setNotice(null)}
          />
        </div>
      )}

      <section className="grid gap-5 sm:grid-cols-2 lg:grid-cols-4">
        {TIER_ORDER.map((tierId) => {
          const spec = TIER_SPECS[tierId];
          return (
            <PricingTierCard
              key={tierId}
              variant={tierId}
              name={spec.name}
              priceLabel={interval === 'year' ? spec.annualMonthlyLabel : spec.priceLabel}
              periodLabel={
                tierId === 'free' ? 'forever' : interval === 'year' ? `/mo (${spec.annualTotalLabel})` : '/mo'
              }
              tagline={spec.tagline}
              features={spec.features}
              highlighted={tierId === 'pro'}
              loading={busyTier === tierId}
              ctaLabel={tierId === 'free' ? 'Start Free on LAN' : `Select ${spec.name}`}
              onSelect={() => handleSelectTier(tierId)}
            />
          );
        })}
      </section>

      {/* Anti-Subscription-Shenanigans Guarantee */}
      <section className="rounded-lg border border-border bg-surface p-5 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-start gap-3">
          <ShieldCheck className="mt-0.5 h-5 w-5 text-success shrink-0" aria-hidden="true" />
          <div>
            <h2 className="text-sm font-semibold text-text">
              Zero paywall traps on local LAN · 1-Click Cancel · 1-Click GDPR Wipe
            </h2>
            <p className="mt-1 text-xs leading-relaxed text-text-muted">
              Manage or cancel paid subscriptions directly in the Stripe Customer Portal or Google
              Play — no retention forms. Local Wi-Fi streaming, virtual displays, and offline voice
              stay free forever.
            </p>
          </div>
        </div>
        <div className="flex items-center gap-3 text-xs font-semibold whitespace-nowrap">
          <Link href="/terms" className="text-accent hover:underline">
            Terms of Service
          </Link>
          <span className="text-border">·</span>
          <Link href="/privacy" className="text-accent hover:underline">
            Privacy Policy
          </Link>
        </div>
      </section>

      <section>
        <h2 id="feature-comparison" className="text-xl font-bold text-text">Full Feature Comparison</h2>
        <div role="region" aria-labelledby="feature-comparison" tabIndex={0}
          className="mt-4 overflow-x-auto rounded-lg border border-border bg-surface-elevated shadow-card">
          <table className="w-full text-left text-sm">
            <thead>
              <tr className="border-b border-border bg-surface">
                <th className="px-4 py-3 font-semibold text-text">Capability</th>
                <th className="px-4 py-3 font-semibold text-text">Free ($0)</th>
                <th className="px-4 py-3 font-semibold text-accent">Pro ($4.99)</th>
                <th className="px-4 py-3 font-semibold text-text">Premium ($9.99)</th>
                <th className="px-4 py-3 font-semibold text-text">Ultra ($19.90)</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {comparisonRows.map((row) => (
                <tr key={row.label} className="hover:bg-surface/60">
                  <td className="px-4 py-3 font-medium text-text">{row.label}</td>
                  {row.values.map((val, idx) => (
                    <td key={idx} className="px-4 py-3 text-text-muted">
                      {val}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      <section id="faq" className="grid gap-4 sm:grid-cols-2">
        <div className="rounded-lg border border-border bg-surface p-5">
          <h3 className="text-sm font-semibold text-text">Does Free require a cloud account?</h3>
          <p className="mt-1.5 text-sm text-text-muted">
            No. Direct LAN QR pairing, virtual extended displays, and offline STT/TTS work
            completely offline without signing in. Creating an account unlocks multi-PC sync,
            billing, and E2EE 4G/5G cloud relay.
          </p>
        </div>
        <div className="rounded-lg border border-border bg-surface p-5">
          <h3 className="text-sm font-semibold text-text">What happens if my internet drops?</h3>
          <p className="mt-1.5 text-sm text-text-muted">
            Windows hosts cache a 24-hour Ed25519-signed offline-grace entitlement ticket so local
            LAN sessions and virtual extended displays keep working without interruption.
          </p>
        </div>
        <div className="rounded-lg border border-border bg-surface p-5">
          <h3 className="text-sm font-semibold text-text">Are voice samples stored in the cloud?</h3>
          <p className="mt-1.5 text-sm text-text-muted">
            No. Voice processing runs locally on your machine, and raw WAV recordings used to create
            a Personal Voice slot are deleted immediately after local speaker-vector extraction.
          </p>
        </div>
        <div className="rounded-lg border border-border bg-surface p-5">
          <h3 className="text-sm font-semibold text-text">How do I cancel or erase my data?</h3>
          <p className="mt-1.5 text-sm text-text-muted">
            Click &ldquo;Cancel to Free&rdquo; or open Stripe Customer Portal on{' '}
            <Link href="/billing" className="font-semibold text-accent hover:underline">
              /billing
            </Link>
            . For immediate GDPR erasure across all records, use 1-click deletion on{' '}
            <Link href="/account#gdpr" className="font-semibold text-accent hover:underline">
              /account
            </Link>
            .
          </p>
        </div>
      </section>
    </div>
  );
}
