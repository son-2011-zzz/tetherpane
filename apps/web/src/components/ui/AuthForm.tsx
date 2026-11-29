'use client';

import React, { useId, useState } from 'react';
import { cn } from '@/lib/cn';
import { Button } from './Button';

export type AuthFormVariant = 'email-signin' | 'email-signup' | 'oauth' | 'password-reset';

export interface AuthFormSubmitPayload {
  email: string;
  password: string;
  displayName?: string;
}

export interface AuthFormProps {
  variant: AuthFormVariant;
  submitting?: boolean;
  error?: string | null;
  successMessage?: string | null;
  onSubmit?: (payload: AuthFormSubmitPayload) => void | Promise<void>;
  onGoogleAuth?: () => void | Promise<void>;
  onForgotPassword?: () => void;
  className?: string;
}

export function AuthForm({
  variant,
  submitting = false,
  error = null,
  successMessage = null,
  onSubmit,
  onGoogleAuth,
  onForgotPassword,
  className,
}: AuthFormProps) {
  const idPrefix = useId();
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [fieldError, setFieldError] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setFieldError(null);

    const trimmedEmail = email.trim();
    if (!trimmedEmail || !trimmedEmail.includes('@')) {
      setFieldError('Enter a valid email address.');
      return;
    }
    if (variant !== 'password-reset' && variant !== 'oauth' && password.length < 8) {
      setFieldError('Password must be at least 8 characters.');
      return;
    }
    await onSubmit?.({
      email: trimmedEmail,
      password,
      displayName: displayName.trim() || undefined,
    });
  };

  const title =
    variant === 'email-signup'
      ? 'Create your TetherPane workspace'
      : variant === 'password-reset'
        ? 'Reset your password'
        : variant === 'oauth'
          ? 'Continue with Google'
          : 'Sign in to TetherPane';

  const activeError = fieldError || error;

  return (
    <div
      className={cn(
        'w-full max-w-[420px] rounded-lg border border-border bg-surface-elevated p-6 shadow-card',
        className,
      )}
    >
      <h2 className="text-lg font-semibold text-text">{title}</h2>
      <p className="mt-1 text-sm text-text-muted">
        {variant === 'password-reset'
          ? 'We will send a single-use recovery link to your email address.'
          : 'Manage linked Windows hosts, Device Lock keys, and cloud relay subscriptions.'}
      </p>

      {activeError && (
        <div
          role="alert"
          className="mt-4 rounded-md border border-danger/30 bg-danger-subtle px-3.5 py-2.5 text-sm font-medium text-danger"
        >
          {activeError}
        </div>
      )}

      {successMessage && (
        <div
          role="status"
          className="mt-4 rounded-md border border-success/30 bg-success-subtle px-3.5 py-2.5 text-sm font-medium text-success"
        >
          {successMessage}
        </div>
      )}

      {onGoogleAuth && variant !== 'password-reset' && (
        <div className="mt-5">
          <Button
            variant="secondary"
            fullWidth
            loading={submitting && variant === 'oauth'}
            onClick={onGoogleAuth}
          >
            Continue with Google
          </Button>
          {variant !== 'oauth' && (
            <div className="my-4 flex items-center gap-3 text-xs text-text-muted">
              <span className="h-px flex-1 bg-border" />
              <span>or use email</span>
              <span className="h-px flex-1 bg-border" />
            </div>
          )}
        </div>
      )}

      {variant !== 'oauth' && (
        <form onSubmit={handleSubmit} noValidate className="mt-4 space-y-4">
          {variant === 'email-signup' && (
            <div>
              <label
                htmlFor={`${idPrefix}-name`}
                className="block text-sm font-medium text-text"
              >
                Display name
              </label>
              <input
                id={`${idPrefix}-name`}
                type="text"
                autoComplete="name"
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
                placeholder="Alex Rivera"
                className="mt-1.5 h-10 w-full rounded-md border border-border-input bg-bg px-3 text-sm text-text placeholder:text-text-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
              />
            </div>
          )}

          <div>
            <label
              htmlFor={`${idPrefix}-email`}
              className="block text-sm font-medium text-text"
            >
              Email address
            </label>
            <input
              id={`${idPrefix}-email`}
              type="email"
              required
              autoComplete="email"
              aria-invalid={Boolean(activeError)}
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              placeholder="you@studio.example"
              className="mt-1.5 h-10 w-full rounded-md border border-border-input bg-bg px-3 text-sm text-text placeholder:text-text-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
            />
          </div>

          {variant !== 'password-reset' && (
            <div>
              <div className="flex items-center justify-between">
                <label
                  htmlFor={`${idPrefix}-password`}
                  className="block text-sm font-medium text-text"
                >
                  Password
                </label>
                {variant === 'email-signin' && onForgotPassword && (
                  <button
                    type="button"
                    onClick={onForgotPassword}
                    className="text-xs font-semibold text-accent hover:underline"
                  >
                    Forgot password?
                  </button>
                )}
              </div>
              <input
                id={`${idPrefix}-password`}
                type="password"
                required
                minLength={8}
                autoComplete={variant === 'email-signup' ? 'new-password' : 'current-password'}
                aria-invalid={Boolean(activeError)}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder="Minimum 8 characters"
                className="mt-1.5 h-10 w-full rounded-md border border-border-input bg-bg px-3 text-sm text-text placeholder:text-text-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
              />
            </div>
          )}

          <Button type="submit" variant="primary" fullWidth loading={submitting}>
            {variant === 'email-signup'
              ? 'Create account'
              : variant === 'password-reset'
                ? 'Send reset link'
                : 'Sign in'}
          </Button>
        </form>
      )}
    </div>
  );
}
