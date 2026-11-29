'use client';

import React, { useState } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { AuthForm, type AuthFormSubmitPayload } from '@/components/ui';

export default function SignupPage() {
  const router = useRouter();
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async (payload: AuthFormSubmitPayload) => {
    setSubmitting(true);
    setError(null);
    try {
      const res = await fetch('/api/v1/auth/session', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          mode: 'signup',
          email: payload.email,
          password: payload.password,
          display_name: payload.displayName,
          auth_provider: 'email',
        }),
      });
      const data = await res.json();
      if (!res.ok) {
        setError(data.message ?? 'Could not create account.');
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
        setError('Google OAuth sign-up failed.');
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

  return (
    <div className="mx-auto flex max-w-container flex-col items-center px-4 py-14 sm:px-6">
      <AuthForm
        variant="email-signup"
        submitting={submitting}
        error={error}
        onSubmit={handleSubmit}
        onGoogleAuth={process.env.NODE_ENV === 'development' ? handleGoogleOAuth : undefined}
      />

      <p className="mt-5 text-sm text-text-muted">
        Already have an account?{' '}
        <Link href="/login" className="font-semibold text-accent hover:underline">
          Sign in
        </Link>
      </p>
    </div>
  );
}
