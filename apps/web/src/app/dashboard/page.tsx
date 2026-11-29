'use client';

import React, { useCallback, useEffect, useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { KeyRound, Monitor, Plus, RefreshCw, Shield, Smartphone } from 'lucide-react';
import {
  Button,
  ConfirmModal,
  DeviceRow,
  StatusBadge,
  TierGateBanner,
  Toast,
} from '@/components/ui';
import type { ClientDeviceRecord, HostRecord, SubscriptionRecord } from '@/lib/store';
import { TIER_SPECS } from '@/lib/tiers';

interface OverviewResponse {
  profile: {
    id: string;
    email: string;
    display_name: string;
    auth_provider: string;
  };
  subscription: SubscriptionRecord;
  caps: {
    max_pcs: number;
    used_pcs: number;
    max_res_w: number;
    max_res_h: number;
    max_fps: number;
    allow_relay: boolean;
    allow_device_lock: boolean;
    allow_444_stylus: boolean;
    kvm_mode: string;
  };
  hosts: HostRecord[];
  devices: ClientDeviceRecord[];
  active_relay_sessions: number;
}

export default function DashboardPage() {
  const router = useRouter();
  const [data, setData] = useState<OverviewResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [unauthenticated, setUnauthenticated] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<{
    variant: 'info' | 'success' | 'warning' | 'error';
    title: string;
    description?: string;
  } | null>(null);

  const [newHostName, setNewHostName] = useState('');
  const [registeringHost, setRegisteringHost] = useState(false);
  const [revokingDevice, setRevokingDevice] = useState<ClientDeviceRecord | null>(null);
  const [revokingBusy, setRevokingBusy] = useState(false);
  const [revokeError, setRevokeError] = useState<string | null>(null);

  const loadOverview = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const res = await fetch('/api/v1/account/overview', { cache: 'no-store' });
      if (res.status === 401) {
        setUnauthenticated(true);
        setData(null);
        return;
      }
      const json = await res.json();
      if (!res.ok) {
        setError(json.message ?? 'Could not load dashboard.');
        return;
      }
      setUnauthenticated(false);
      setData(json);
    } catch {
      setError('Failed to connect to the control plane API.');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    loadOverview();
  }, [loadOverview]);

  const handleDemoSignIn = async () => {
    const res = await fetch('/api/v1/auth/session', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        mode: 'oauth',
        email: 'alex@tetherpane.com',
        display_name: 'Alex Rivera',
        auth_provider: 'google',
      }),
    });
    if (res.ok) {
      await loadOverview();
    }
  };

  const handleRegisterHost = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newHostName.trim();
    if (!trimmed) return;
    setRegisteringHost(true);
    try {
      const fp = `hwfp_${Date.now().toString(16)}_${Math.random().toString(16).slice(2, 8)}`;
      const res = await fetch('/api/v1/hosts/register', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          name: trimmed,
          hardware_fp_hash: fp,
          os_platform: 'windows',
          app_version: '0.1.0',
          monitors_count: 2,
          vdd_installed: true,
        }),
      });
      const json = await res.json();
      if (!res.ok) {
        setToast({
          variant: 'error',
          title: 'PC limit reached',
          description: json.message ?? 'Could not link Windows host.',
        });
      } else {
        setNewHostName('');
        setToast({
          variant: 'success',
          title: 'Windows PC linked',
          description: `Issued 24h Ed25519 entitlement ticket for ${json.host.name}.`,
        });
        await loadOverview();
      }
    } finally {
      setRegisteringHost(false);
    }
  };

  const handleUnlinkHost = async (host: HostRecord) => {
    const res = await fetch(`/api/v1/hosts/${host.id}`, { method: 'DELETE' });
    if (res.ok) {
      setToast({ variant: 'info', title: 'Host unlinked', description: `${host.name} removed.` });
      await loadOverview();
    }
  };

  const handleToggleLock = async (device: ClientDeviceRecord) => {
    const res = await fetch(`/api/v1/devices/${device.id}/lock`, {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ enabled: !device.device_lock_enforced }),
    });
    const json = await res.json();
    if (!res.ok) {
      setToast({
        variant: 'warning',
        title: 'Device Lock gated',
        description: json.message ?? 'Upgrade to Premium or Ultra to enable Device Lock.',
      });
      return;
    }
    setToast({
      variant: 'success',
      title: json.device.device_lock_enforced ? 'Device Lock enabled' : 'Device Lock disabled',
      description: `${device.device_name} updated.`,
    });
    await loadOverview();
  };

  const handleConfirmRevoke = async () => {
    if (!revokingDevice) return;
    setRevokingBusy(true);
    setRevokeError(null);
    try {
      const res = await fetch(`/api/v1/devices/${revokingDevice.id}/revoke`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ reason: 'user_dashboard_revoke' }),
      });
      const json = await res.json();
      if (!res.ok) {
        setRevokeError(json.message ?? 'Failed to revoke device.');
        return;
      }
      setToast({
        variant: 'success',
        title: 'Device revoked (HTTP 403 active)',
        description: `${revokingDevice.device_name} revoked; ${json.terminated_sessions} relay tunnel(s) dropped.`,
      });
      setRevokingDevice(null);
      await loadOverview();
    } catch {
      setRevokeError('Network error while revoking device.');
    } finally {
      setRevokingBusy(false);
    }
  };

  if (loading) {
    return (
      <div className="mx-auto max-w-container px-4 py-10 sm:px-6 space-y-6">
        <div className="h-8 w-56 animate-pulse rounded bg-surface-subtle" />
        <div className="grid gap-4 sm:grid-cols-3">
          <div className="h-28 animate-pulse rounded-lg bg-surface-subtle" />
          <div className="h-28 animate-pulse rounded-lg bg-surface-subtle" />
          <div className="h-28 animate-pulse rounded-lg bg-surface-subtle" />
        </div>
        <DeviceRow variant="host-pc" name="" subtitle="" loading />
        <DeviceRow variant="mobile-client" name="" subtitle="" loading />
      </div>
    );
  }

  if (unauthenticated) {
    return (
      <div className="mx-auto max-w-container px-4 py-16 sm:px-6">
        <div className="mx-auto max-w-md rounded-lg border border-border bg-surface-elevated p-6 text-center shadow-card">
          <Shield className="mx-auto h-10 w-10 text-accent" aria-hidden="true" />
          <h1 className="mt-4 text-xl font-bold text-text">Sign in to manage hosts &amp; devices</h1>
          <p className="mt-2 text-sm text-text-muted">
            View your linked Windows PCs, enforce hardware-bound Device Lock, and revoke lost
            Android viewers instantly.
          </p>
          <div className="mt-6 flex flex-col gap-2">
            <Link
              href="/login"
              className="inline-flex h-10 items-center justify-center rounded-md bg-accent px-4 text-sm font-semibold text-on-accent hover:bg-accent-hover"
            >
              Sign in with Email or Google
            </Link>
            <Button variant="secondary" onClick={handleDemoSignIn}>
              Enter with Seeded Demo Account
            </Button>
          </div>
        </div>
      </div>
    );
  }

  if (error || !data) {
    return (
      <div className="mx-auto max-w-container px-4 py-12 sm:px-6">
        <div role="alert" className="rounded-lg border border-danger/30 bg-danger-subtle p-5 text-sm text-danger">
          {error ?? 'Dashboard data unavailable.'}
          <div className="mt-3">
            <Button size="sm" variant="secondary" onClick={loadOverview}>
              Retry
            </Button>
          </div>
        </div>
      </div>
    );
  }

  const tierSpec = TIER_SPECS[data.subscription.tier];
  const atPcCap = data.caps.used_pcs >= data.caps.max_pcs;

  return (
    <div className="mx-auto max-w-container px-4 py-10 sm:px-6 space-y-8">
      <header className="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between border-b border-border pb-6">
        <div>
          <div className="flex flex-wrap items-center gap-2">
            <h1 className="text-2xl font-bold tracking-tight text-text">Account Dashboard</h1>
            <StatusBadge
              variant={data.caps.allow_relay ? 'online-relay' : 'online-lan'}
              label={`${tierSpec.name} Plan`}
            />
          </div>
          <p className="mt-1 text-sm text-text-muted">
            Signed in as <span className="font-medium text-text">{data.profile.display_name}</span> ({data.profile.email})
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="secondary" onClick={loadOverview}>
            <RefreshCw className="h-3.5 w-3.5 inline mr-1" aria-hidden="true" />
            Refresh
          </Button>
          <Link
            href="/billing"
            className="inline-flex h-8 items-center justify-center rounded-md bg-accent px-3 text-xs font-semibold text-on-accent hover:bg-accent-hover"
          >
            Manage Plan
          </Link>
          <Link
            href="/preview-stream"
            className="inline-flex h-8 items-center justify-center rounded-md border border-border-input bg-surface-elevated px-3 text-xs font-semibold text-text hover:bg-surface-subtle"
          >
            Open Live Stream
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

      {/* Summary cards */}
      <section className="grid gap-4 sm:grid-cols-3">
        <div className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
          <p className="text-xs font-semibold uppercase tracking-wider text-text-muted">
            Linked Windows PCs
          </p>
          <p className="mt-2 text-2xl font-bold text-text">
            {data.caps.used_pcs} <span className="text-base font-normal text-text-muted">/ {data.caps.max_pcs}</span>
          </p>
          <p className="mt-1 text-xs text-text-muted">
            Tier cap: Free 1 · Pro 2 · Premium 5 · Ultra 10
          </p>
        </div>

        <div className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
          <p className="text-xs font-semibold uppercase tracking-wider text-text-muted">
            Stream Ceiling &amp; Relay
          </p>
          <p className="mt-2 text-2xl font-bold text-text">
            {data.caps.max_res_w}×{data.caps.max_res_h} · {data.caps.max_fps} FPS
          </p>
          <p className="mt-1 text-xs text-text-muted">
            {data.caps.allow_relay
              ? `E2EE 4G/5G Relay active (${data.active_relay_sessions} open)`
              : 'LAN only (upgrade to Pro for 4G/5G Relay)'}
          </p>
        </div>

        <div className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
          <p className="text-xs font-semibold uppercase tracking-wider text-text-muted">
            Hardware Device Lock
          </p>
          <p className="mt-2 text-2xl font-bold text-text">
            {data.caps.allow_device_lock ? 'Unlocked' : 'Premium+'}
          </p>
          <p className="mt-1 text-xs text-text-muted">
            {data.devices.filter((d) => d.status === 'active').length} active paired client device(s)
          </p>
        </div>
      </section>

      {/* Linked Windows PCs */}
      <section className="space-y-4">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-center gap-2">
            <Monitor className="h-5 w-5 text-accent" aria-hidden="true" />
            <h2 className="text-lg font-semibold text-text">Linked Windows Host PCs</h2>
          </div>

          <form onSubmit={handleRegisterHost} className="flex flex-wrap items-center gap-2">
            <label htmlFor="new-host-name" className="sr-only">
              Windows PC Name
            </label>
            <input
              id="new-host-name"
              type="text"
              value={newHostName}
              onChange={(e) => setNewHostName(e.target.value)}
              placeholder="e.g. Render-Rig-02"
              className="h-9 rounded-md border border-border-input bg-bg px-3 text-sm text-text placeholder:text-text-muted"
            />
            <Button type="submit" size="sm" variant="primary" loading={registeringHost}>
              <Plus className="h-3.5 w-3.5 inline mr-1" aria-hidden="true" />
              Link Windows PC
            </Button>
          </form>
        </div>

        {atPcCap && (
          <TierGateBanner
            variant={data.subscription.tier === 'free' ? 'pro' : data.subscription.tier === 'pro' ? 'premium' : 'ultra'}
            title={`You reached the ${data.caps.max_pcs}-PC limit on ${tierSpec.name}`}
            description="Upgrade your plan to link additional Windows workstations, or unlink an existing PC below."
            onUpgrade={() => router.push('/billing')}
          />
        )}

        {data.hosts.length === 0 ? (
          <div className="rounded-lg border border-dashed border-border-input bg-surface p-8 text-center text-sm text-text-muted">
            No Windows PCs linked yet. Open TetherPane on your PC and scan its QR code, or link a test host above.
          </div>
        ) : (
          <div className="space-y-3">
            {data.hosts.map((host) => (
              <DeviceRow
                key={host.id}
                variant="host-pc"
                name={host.name}
                subtitle={`Windows · ${host.monitors_count} monitor(s) · Virtual Display ${host.vdd_installed ? 'Ready' : 'Off'} · v${host.app_version}`}
                fingerprint={host.hardware_fp_hash}
                statusVariant={host.relay_online ? 'online-relay' : 'online-lan'}
                onRevoke={() => handleUnlinkHost(host)}
              />
            ))}
          </div>
        )}
      </section>

      {/* Paired Android Devices & Device Lock */}
      <section className="space-y-4">
        <div className="flex items-center gap-2">
          <Smartphone className="h-5 w-5 text-accent" aria-hidden="true" />
          <h2 className="text-lg font-semibold text-text">Paired Client Devices &amp; Device Lock</h2>
        </div>

        {!data.caps.allow_device_lock && (
          <TierGateBanner
            variant="premium"
            title="Hardware-bound Device Lock requires Premium or Ultra"
            description="Lock paired Android devices to their Ed25519 hardware keys so stolen credentials alone cannot open a relay tunnel."
            onUpgrade={() => router.push('/billing')}
          />
        )}

        {data.devices.length === 0 ? (
          <div className="rounded-lg border border-dashed border-border-input bg-surface p-8 text-center text-sm text-text-muted">
            No paired mobile devices yet. Scan the LAN QR code on your Windows host to pair your Android phone or tablet.
          </div>
        ) : (
          <div className="space-y-3">
            {data.devices.map((device) => (
              <DeviceRow
                key={device.id}
                variant={
                  device.status === 'revoked'
                    ? 'revoked'
                    : device.device_lock_enforced
                      ? 'locked-device'
                      : 'mobile-client'
                }
                name={device.device_name}
                subtitle={`${device.platform === 'android' ? 'Android' : 'Web Preview'} · ${device.status === 'revoked' ? 'Revoked — HTTP 403 enforced' : 'Active paired viewer'}`}
                fingerprint={device.public_key_fp}
                deviceLockEnabled={device.device_lock_enforced}
                canToggleLock={data.caps.allow_device_lock}
                onToggleLock={() => handleToggleLock(device)}
                onRevoke={() => {
                  setRevokeError(null);
                  setRevokingDevice(device);
                }}
              />
            ))}
          </div>
        )}
      </section>

      {/* Quick link to Account / GDPR */}
      <section className="rounded-lg border border-border bg-surface p-5 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-start gap-3">
          <KeyRound className="mt-0.5 h-5 w-5 text-text-muted" aria-hidden="true" />
          <div>
            <h3 className="text-sm font-semibold text-text">Account Security &amp; GDPR Deletion</h3>
            <p className="text-xs text-text-muted">
              Update display name, sign out of active sessions, or permanently delete all account and device records.
            </p>
          </div>
        </div>
        <Link
          href="/account"
          className="inline-flex h-9 items-center justify-center rounded-md border border-border-input bg-surface-elevated px-3.5 text-xs font-semibold text-text hover:bg-surface-subtle"
        >
          Open Account Settings
        </Link>
      </section>

      <ConfirmModal
        variant="revoke-device"
        open={Boolean(revokingDevice)}
        title={`Revoke ${revokingDevice?.device_name ?? 'device'}?`}
        description="This immediately blocks the device with HTTP 403, dispatches a signed kill signal to active cloud relay sessions, and requires a fresh QR scan to pair again."
        confirmLabel="Revoke immediately"
        confirming={revokingBusy}
        error={revokeError}
        onConfirm={handleConfirmRevoke}
        onClose={() => setRevokingDevice(null)}
      />
    </div>
  );
}
