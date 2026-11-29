'use client';

import React, { useCallback, useEffect, useState } from 'react';
import Link from 'next/link';
import { CreditCard, ExternalLink, Receipt } from 'lucide-react';
import { Button, PricingTierCard, StatusBadge, Toast } from '@/components/ui';
import type { InvoiceRecord, SubscriptionRecord } from '@/lib/store';
import { TIER_ORDER, TIER_SPECS, type SubscriptionTier } from '@/lib/tiers';

interface BillingData {
  profile: { email: string; display_name: string };
  subscription: SubscriptionRecord;
  invoices: InvoiceRecord[];
}

export default function BillingPage() {
  const [data, setData] = useState<BillingData | null>(null);
  const [loading, setLoading] = useState(true);
  const [unauth, setUnauth] = useState(false);
  const [busyTier, setBusyTier] = useState<SubscriptionTier | null>(null);
  const [portalLoading, setPortalLoading] = useState(false);
  const [toast, setToast] = useState<{
    variant: 'info' | 'success' | 'error';
    title: string;
    description?: string;
  } | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const res = await fetch('/api/v1/account/overview', { cache: 'no-store' });
      if (res.status === 401) {
        setUnauth(true);
        return;
      }
      if (res.ok) {
        setData(await res.json());
        setUnauth(false);
      }
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const handleSwitchTier = async (tier: SubscriptionTier) => {
    setBusyTier(tier);
    try {
      const res = await fetch('/api/v1/billing/stripe/checkout', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ tier, interval: 'month' }),
      });
      const json = await res.json();
      if (!res.ok) {
        setToast({ variant: 'error', title: 'Plan switch failed', description: json.message });
        return;
      }
      if (json.mode === 'stripe_live_or_test' && json.checkout_url) {
        window.location.href = json.checkout_url;
        return;
      }
      setToast({
        variant: 'success',
        title: `Switched to ${TIER_SPECS[tier].name}`,
        description: 'Subscription state updated and stale entitlement tickets rotated.',
      });
      await load();
    } finally {
      setBusyTier(null);
    }
  };

  const handleOpenPortal = async () => {
    setPortalLoading(true);
    try {
      const res = await fetch('/api/v1/billing/stripe/portal', { method: 'POST' });
      const json = await res.json();
      if (res.ok && json.mode === 'stripe' && json.portal_url) {
        window.location.href = json.portal_url;
        return;
      }
      setToast({
        variant: 'info',
        title: 'Stripe Customer Portal (Sandbox)',
        description: 'Connect STRIPE_SECRET_KEY to launch live Stripe Billing Portal.',
      });
    } finally {
      setPortalLoading(false);
    }
  };

  if (loading) {
    return (
      <div className="mx-auto max-w-container px-4 py-10 sm:px-6 space-y-6">
        <div className="h-8 w-48 animate-pulse rounded bg-surface-subtle" />
        <div className="h-32 animate-pulse rounded-lg bg-surface-subtle" />
      </div>
    );
  }

  if (unauth || !data) {
    return (
      <div className="mx-auto max-w-container px-4 py-16 sm:px-6 text-center">
        <h1 className="text-2xl font-bold text-text">Sign in to manage billing</h1>
        <p className="mt-2 text-sm text-text-muted">
          Access your Stripe subscription, plan upgrades, and downloadable invoices.
        </p>
        <div className="mt-6">
          <Link
            href="/login"
            className="inline-flex h-10 items-center justify-center rounded-md bg-accent px-5 text-sm font-semibold text-on-accent hover:bg-accent-hover"
          >
            Go to Sign In
          </Link>
        </div>
      </div>
    );
  }

  const currentSpec = TIER_SPECS[data.subscription.tier];

  return (
    <div className="mx-auto max-w-container px-4 py-10 sm:px-6 space-y-10">
      <header className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between border-b border-border pb-6">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-text">Billing &amp; Subscription</h1>
          <p className="mt-1 text-sm text-text-muted">
            Upgrade, downgrade, or cancel in one click. Powered by Stripe Checkout &amp; Customer Portal.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button variant="secondary" size="sm" loading={portalLoading} onClick={handleOpenPortal}>
            <ExternalLink className="h-3.5 w-3.5 inline mr-1" aria-hidden="true" />
            Stripe Customer Portal
          </Button>
          <Link
            href="/account"
            className="inline-flex h-8 items-center justify-center rounded-md border border-border-input bg-surface-elevated px-3 text-xs font-semibold text-text hover:bg-surface-subtle"
          >
            Account Settings
          </Link>
        </div>
      </header>

      {toast && (
        <div className="fixed bottom-5 right-5 z-50">
          <Toast
            variant={toast.variant}
            title={toast.title}
            description={toast.description}
            onDismiss={() => setToast(null)}
          />
        </div>
      )}

      {/* Current Subscription Summary */}
      <section className="rounded-lg border border-border bg-surface-elevated p-6 shadow-card">
        <div className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-start gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-md bg-accent-subtle text-accent">
              <CreditCard className="h-5 w-5" aria-hidden="true" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h2 className="text-base font-semibold text-text">
                  TetherPane {currentSpec.name}
                </h2>
                <StatusBadge
                  variant={data.subscription.status === 'active' ? 'online-lan' : 'error'}
                  label={data.subscription.status}
                  size="sm"
                />
              </div>
              <p className="mt-1 text-sm text-text-muted">
                {currentSpec.priceLabel === '$0'
                  ? '$0 / month · Free local LAN tier'
                  : `${currentSpec.priceLabel} / month via ${data.subscription.provider}`}
                {data.subscription.current_period_end && (
                  <> · Renews {new Date(data.subscription.current_period_end).toLocaleDateString()}</>
                )}
              </p>
            </div>
          </div>

          {data.subscription.tier !== 'free' && (
            <Button
              size="sm"
              variant="ghost"
              loading={busyTier === 'free'}
              onClick={() => handleSwitchTier('free')}
            >
              Cancel to Free
            </Button>
          )}
        </div>
      </section>

      {/* Plan Switcher */}
      <section className="space-y-4">
        <h2 className="text-lg font-semibold text-text">Switch Plan</h2>
        <div className="grid gap-5 sm:grid-cols-2 lg:grid-cols-4">
          {TIER_ORDER.map((tierId) => {
            const spec = TIER_SPECS[tierId];
            const isCurrent = data.subscription.tier === tierId;
            return (
              <PricingTierCard
                key={tierId}
                variant={tierId}
                name={spec.name}
                priceLabel={spec.priceLabel}
                tagline={spec.tagline}
                features={spec.features}
                highlighted={tierId === 'premium'}
                currentPlan={isCurrent}
                loading={busyTier === tierId}
                ctaLabel={isCurrent ? 'Active plan' : `Switch to ${spec.name}`}
                onSelect={() => handleSwitchTier(tierId)}
              />
            );
          })}
        </div>
      </section>

      {/* Invoice History */}
      <section className="space-y-4">
        <div className="flex items-center gap-2">
          <Receipt className="h-5 w-5 text-accent" aria-hidden="true" />
          <h2 id="invoice-history" className="text-lg font-semibold text-text">Invoice History</h2>
        </div>

        {data.invoices.length === 0 ? (
          <div className="rounded-lg border border-dashed border-border-input bg-surface p-6 text-center text-sm text-text-muted">
            No invoices yet. Invoices appear here after your first paid billing cycle.
          </div>
        ) : (
          <div role="region" aria-labelledby="invoice-history" tabIndex={0}
            className="overflow-x-auto rounded-lg border border-border bg-surface-elevated shadow-card">
            <table className="w-full text-left text-sm">
              <thead>
                <tr className="border-b border-border bg-surface">
                  <th className="px-4 py-3 font-semibold text-text">Invoice</th>
                  <th className="px-4 py-3 font-semibold text-text">Description</th>
                  <th className="px-4 py-3 font-semibold text-text">Date</th>
                  <th className="px-4 py-3 font-semibold text-text">Amount</th>
                  <th className="px-4 py-3 font-semibold text-text">Status</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border">
                {data.invoices.map((inv) => (
                  <tr key={inv.id}>
                    <td className="px-4 py-3 font-mono text-xs text-text-muted">{inv.id}</td>
                    <td className="px-4 py-3 text-text">{inv.description}</td>
                    <td className="px-4 py-3 text-text-muted">
                      {new Date(inv.created_at).toLocaleDateString()}
                    </td>
                    <td className="px-4 py-3 font-mono font-semibold text-text">
                      ${(inv.amount_cents / 100).toFixed(2)} {inv.currency.toUpperCase()}
                    </td>
                    <td className="px-4 py-3">
                      <StatusBadge
                        variant={inv.status === 'paid' ? 'online-lan' : 'offline'}
                        label={inv.status}
                        size="sm"
                      />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}
