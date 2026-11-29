'use client';

import React, { useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { AuthForm, Button, type AuthFormSubmitPayload } from '@/components/ui';

const showDemo = process.env.NODE_ENV === 'development';

export default function LoginPage() {
  const router = useRouter();
  const [mode, setMode] = useState<'email-signin' | 'password-reset'>('email-signin');
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);

  const handleSubmit = async (payload: AuthFormSubmitPayload) => {
    setSubmitting(true);
    setError(null);
    setSuccessMsg(null);
    try {
      if (mode === 'password-reset') {
        const res = await fetch('/api/v1/auth/reset-password', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ email: payload.email }),
        });
        const data = await res.json();
        if (!res.ok) {
          setError(data.message ?? 'Could not request password reset.');
        } else {
          setSuccessMsg(data.message);
        }
        return;
      }

      const res = await fetch('/api/v1/auth/session', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          mode: 'signin',
          email: payload.email,
          password: payload.password,
          auth_provider: 'email',
        }),
      });
      const data = await res.json();
      if (!res.ok) {
        setError(data.message ?? 'Sign in failed.');
        return;
      }
      router.push('/dashboard');
      router.refresh();
    } catch {
      setError('Unable to reach authentication service.');
    } finally {
      setSubmitting(false);
    }
  };

  const handleGoogleOAuth = async () => {
    setSubmitting(true);
    setError(null);
    try {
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
      if (!res.ok) {
        setError('Google OAuth sign-in failed.');
        return;
      }
      router.push('/dashboard');
      router.refresh();
    } catch {
      setError('Unable to start Google OAuth flow.');
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="mx-auto flex max-w-container flex-col items-center px-4 py-14 sm:px-6">
      <AuthForm
        variant={mode}
        submitting={submitting}
        error={error}
        successMessage={successMsg}
        onSubmit={handleSubmit}
        onGoogleAuth={showDemo && mode === 'email-signin' ? handleGoogleOAuth : undefined}
        onForgotPassword={() => {
          setError(null);
          setSuccessMsg(null);
          setMode('password-reset');
        }}
      />

      <div className="mt-5 flex flex-col items-center gap-2 text-sm text-text-muted">
        {mode === 'password-reset' ? (
          <button
            type="button"
            onClick={() => {
              setMode('email-signin');
              setError(null);
              setSuccessMsg(null);
            }}
            className="font-semibold text-accent hover:underline"
          >
            Back to sign in
          </button>
        ) : (
          <p>
            Need an account?{' '}
            <Link href="/signup" className="font-semibold text-accent hover:underline">
              Create one free
            </Link>
          </p>
        )}

        {showDemo && <div className="mt-3 rounded-md border border-border bg-surface px-4 py-3 text-center text-xs text-text-muted max-w-[420px]">
          <p className="font-semibold text-text">Local Seeded Demo Account</p>
          <p className="mt-1 font-mono">alex@tetherpane.com / TetherPaneDemo2026!</p>
          <Button
            size="sm"
            variant="ghost"
            className="mt-2"
            loading={submitting}
            onClick={handleGoogleOAuth}
          >
            One-click sign in as Demo User
          </Button>
        </div>}
      </div>
    </div>
  );
}
