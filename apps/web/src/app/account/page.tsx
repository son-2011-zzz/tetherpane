'use client';

import React, { useCallback, useEffect, useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { LogOut, Trash2, User } from 'lucide-react';
import { Button, ConfirmModal, Toast } from '@/components/ui';

interface AccountProfile {
  id: string;
  email: string;
  display_name: string;
  auth_provider: string;
  created_at: string;
}

export default function AccountPage() {
  const router = useRouter();
  const [profile, setProfile] = useState<AccountProfile | null>(null);
  const [displayName, setDisplayName] = useState('');
  const [loading, setLoading] = useState(true);
  const [unauth, setUnauth] = useState(false);
  const [saving, setSaving] = useState(false);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);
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
        const json = await res.json();
        setProfile(json.profile);
        setDisplayName(json.profile.display_name);
        setUnauth(false);
      }
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const handleSaveProfile = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      const res = await fetch('/api/v1/account/overview', {
        method: 'PATCH',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ display_name: displayName.trim() }),
      });
      const json = await res.json();
      if (!res.ok) {
        setToast({ variant: 'error', title: 'Update failed', description: json.message });
      } else {
        setProfile(json.profile);
        setToast({ variant: 'success', title: 'Profile updated' });
      }
    } finally {
      setSaving(false);
    }
  };

  const handleSignOut = async () => {
    await fetch('/api/v1/auth/logout', { method: 'POST' });
    router.push('/login');
    router.refresh();
  };

  const handlePermanentDelete = async () => {
    if (!profile) return;
    setDeleting(true);
    setDeleteError(null);
    try {
      const res = await fetch('/api/v1/account/delete', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ confirm_email: profile.email }),
      });
      const json = await res.json();
      if (!res.ok) {
        setDeleteError(json.message ?? 'Deletion failed.');
        return;
      }
      setDeleteOpen(false);
      router.push('/?deleted=1');
      router.refresh();
    } catch {
      setDeleteError('Unable to reach server to delete account.');
    } finally {
      setDeleting(false);
    }
  };

  if (loading) {
    return (
      <div className="mx-auto max-w-container px-4 py-10 sm:px-6 space-y-6">
        <div className="h-8 w-52 animate-pulse rounded bg-surface-subtle" />
        <div className="h-44 animate-pulse rounded-lg bg-surface-subtle" />
      </div>
    );
  }

  if (unauth || !profile) {
    return (
      <div className="mx-auto max-w-container px-4 py-16 sm:px-6 text-center">
        <h1 className="text-2xl font-bold text-text">Sign in to view account settings</h1>
        <div className="mt-5">
          <Link
            href="/login"
            className="inline-flex h-10 items-center justify-center rounded-md bg-accent px-5 text-sm font-semibold text-on-accent hover:bg-accent-hover"
          >
            Sign in
          </Link>
        </div>
      </div>
    );
  }

  return (
    <div className="mx-auto max-w-container px-4 py-10 sm:px-6 space-y-8">
      <header className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between border-b border-border pb-6">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-text">Account &amp; Privacy Settings</h1>
          <p className="mt-1 text-sm text-text-muted">
            Manage your TetherPane identity, sessions, and GDPR right-to-erasure controls.
          </p>
        </div>
        <Button variant="secondary" size="sm" onClick={handleSignOut}>
          <LogOut className="h-3.5 w-3.5 inline mr-1" aria-hidden="true" />
          Sign out
        </Button>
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

      {/* Profile section */}
      <section className="max-w-xl rounded-lg border border-border bg-surface-elevated p-6 shadow-card">
        <div className="flex items-center gap-2">
          <User className="h-5 w-5 text-accent" aria-hidden="true" />
          <h2 className="text-base font-semibold text-text">Profile Details</h2>
        </div>

        <form onSubmit={handleSaveProfile} className="mt-4 space-y-4">
          <div>
            <label htmlFor="account-email" className="block text-sm font-medium text-text">
              Email address
            </label>
            <input
              id="account-email"
              type="email"
              disabled
              value={profile.email}
              className="mt-1.5 h-10 w-full rounded-md border border-border bg-surface px-3 text-sm text-text-muted"
            />
          </div>

          <div>
            <label htmlFor="account-display-name" className="block text-sm font-medium text-text">
              Display name
            </label>
            <input
              id="account-display-name"
              type="text"
              required
              value={displayName}
              onChange={(e) => setDisplayName(e.target.value)}
              className="mt-1.5 h-10 w-full rounded-md border border-border-input bg-bg px-3 text-sm text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
            />
          </div>

          <Button type="submit" variant="primary" size="sm" loading={saving}>
            Save changes
          </Button>
        </form>
      </section>

      {/* GDPR Permanent Account Deletion */}
      <section
        id="gdpr"
        className="max-w-xl rounded-lg border border-danger/40 bg-danger-subtle p-6"
      >
        <div className="flex items-start gap-3">
          <Trash2 className="mt-0.5 h-5 w-5 text-danger shrink-0" aria-hidden="true" />
          <div>
            <h2 className="text-base font-semibold text-danger">
              Danger Zone — Permanent GDPR Account Deletion
            </h2>
            <p className="mt-1.5 text-sm text-text">
              Deleting your account immediately cancels any active Stripe subscription, terminates
              live cloud relay tunnels via signed kill webhook, revokes all Ed25519 entitlement
              tickets, and permanently cascades deletion across all linked PCs, paired devices,
              KVM layouts, and audit logs.
            </p>
            <div className="mt-4">
              <Button variant="danger" size="sm" onClick={() => setDeleteOpen(true)}>
                Permanently Delete Account
              </Button>
            </div>
          </div>
        </div>
      </section>

      <ConfirmModal
        variant="delete-account"
        open={deleteOpen}
        title="Permanently delete your TetherPane account?"
        description="This action cannot be undone. Every linked Windows PC, paired Android device, subscription record, and active relay session will be wiped immediately."
        requiredMatchText={profile.email}
        requiredMatchPlaceholder={profile.email}
        confirmLabel="Delete everything permanently"
        confirming={deleting}
        error={deleteError}
        onConfirm={handlePermanentDelete}
        onClose={() => setDeleteOpen(false)}
      />
    </div>
  );
}
