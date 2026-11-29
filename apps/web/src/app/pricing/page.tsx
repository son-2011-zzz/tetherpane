'use client';

import React, { useState } from 'react';
import { useRouter } from 'next/navigation';
import { PricingTierCard, Toast } from '@/components/ui';
import { TIER_ORDER, TIER_SPECS, type SubscriptionTier } from '@/lib/tiers';
import { cn } from '@/lib/cn';

const comparisonRows = [
  { label: 'Linked Windows Host PCs', values: ['1 PC', '2 PCs', '5 PCs', '10 PCs'] },
  { label: 'Max Resolution & FPS', values: ['1080p 30 FPS', '2K 60 FPS', '4K 60 FPS', '4K 120 FPS'] },
  { label: '4:4:4 Chroma & Stylus Tilt', values: ['—', '—', '—', 'Included'] },
  { label: 'LAN Remote & Virtual Display', values: ['Included', 'Included', 'Included', 'Included'] },
  { label: 'E2EE 4G/5G Cloud Relay', values: ['—', 'Standard', 'High Priority', 'Top Priority'] },
  { label: 'Hardware-Bound Device Lock', values: ['—', '—', 'Included', 'Included'] },
  { label: 'Multi-PC KVM Mesh', values: ['—', '2 PCs (same OS)', 'Cross-OS 2+ PCs', 'Up to 10 PCs (4-edge)'] },
  { label: 'Ed25519 Offline-Grace Tickets', values: ['24h LAN', '24h Cached', '24h Cached', '24h Cached'] },
];

export default function PricingPage() {
  const router = useRouter();
  const [interval, setInterval] = useState<'month' | 'year'>('month');
  const [busyTier, setBusyTier] = useState<SubscriptionTier | null>(null);
  const [notice, setNotice] = useState<{ variant: 'info' | 'error'; title: string; desc: string } | null>(null);

  const handleSelectTier = async (tier: SubscriptionTier) => {
    if (tier === 'free') {
      router.push('/signup');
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
        <h1 className="text-3xl font-bold tracking-tight text-text sm:text-4xl">
          Simple pricing for local &amp; remote workstations
        </h1>
        <p className="mt-3 text-sm text-text-muted">
          Pay monthly or save ~16% annually. Switch tiers or cancel in one click from Billing.
        </p>

        <div className="mt-6 inline-flex rounded-pill border border-border bg-surface p-1">
          <button
            type="button"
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
            onClick={() => setInterval('year')}
            className={cn(
              'rounded-pill px-4 py-1.5 text-xs font-semibold transition-colors',
              interval === 'year' ? 'bg-accent text-on-accent' : 'text-text-muted hover:text-text',
            )}
          >
            Annual (2 months free)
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
              periodLabel={interval === 'year' ? '/mo (billed yearly)' : '/mo'}
              tagline={spec.tagline}
              features={spec.features}
              highlighted={tierId === 'pro'}
              loading={busyTier === tierId}
              ctaLabel={tierId === 'free' ? 'Start Free' : `Select ${spec.name}`}
              onSelect={() => handleSelectTier(tierId)}
            />
          );
        })}
      </section>

      <section>
        <h2 className="text-xl font-bold text-text">Full Feature Comparison</h2>
        <div className="mt-4 overflow-x-auto rounded-lg border border-border bg-surface-elevated shadow-card">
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
            No. Direct LAN QR pairing and local streaming work completely offline without signing
            in. Creating an account unlocks multi-PC sync, billing, and E2EE cloud relay.
          </p>
        </div>
        <div className="rounded-lg border border-border bg-surface p-5">
          <h3 className="text-sm font-semibold text-text">What happens if my internet drops?</h3>
          <p className="mt-1.5 text-sm text-text-muted">
            Windows hosts cache a 24-hour Ed25519-signed offline-grace entitlement ticket so local
            LAN sessions and virtual extended displays keep working without interruption.
          </p>
        </div>
      </section>
    </div>
  );
}
