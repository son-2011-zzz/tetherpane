'use client';

import React from 'react';
import { Lock, X } from 'lucide-react';
import { cn } from '@/lib/cn';
import { Button } from './Button';

export type TierGateVariant = 'pro' | 'premium' | 'ultra';

export interface TierGateBannerProps {
  variant: TierGateVariant;
  title: string;
  description: string;
  ctaLabel?: string;
  onUpgrade?: () => void;
  onDismiss?: () => void;
  dismissed?: boolean;
  loading?: boolean;
  error?: string | null;
  size?: 'compact' | 'full';
  className?: string;
}

const tierLabels: Record<TierGateVariant, string> = {
  pro: 'Pro ($4.99/mo)',
  premium: 'Premium ($9.99/mo)',
  ultra: 'Ultra ($19.90/mo)',
};

export function TierGateBanner({
  variant,
  title,
  description,
  ctaLabel,
  onUpgrade,
  onDismiss,
  dismissed = false,
  loading = false,
  error = null,
  size = 'full',
  className,
}: TierGateBannerProps) {
  if (dismissed) return null;

  const isUltra = variant === 'ultra';

  return (
    <section
      role="region"
      aria-label={`${title} requires ${tierLabels[variant]}`}
      className={cn(
        'rounded-lg border border-border shadow-card transition-all duration-base ease-brand',
        isUltra ? 'bg-accent-subtle' : 'bg-warning-subtle',
        size === 'compact' ? 'p-3.5' : 'p-4 sm:p-5',
        className,
      )}
    >
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-start gap-3">
          <div
            className={cn(
              'mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-md',
              isUltra ? 'bg-accent text-on-accent' : 'bg-warning text-on-accent',
            )}
            aria-hidden="true"
          >
            <Lock className="h-4 w-4" />
          </div>
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-sm font-semibold text-text">{title}</h3>
              <span
                className={cn(
                  'rounded-pill px-2 py-0.5 text-xs font-semibold',
                  isUltra ? 'bg-bg text-accent' : 'bg-bg text-warning',
                )}
              >
                Requires {tierLabels[variant]}
              </span>
            </div>
            <p className="mt-1 text-sm text-text-muted">{description}</p>
            {error && (
              <p role="alert" className="mt-1.5 text-xs font-medium text-danger">
                {error}
              </p>
            )}
          </div>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          {onUpgrade && (
            <Button variant="primary" size="sm" loading={loading} onClick={onUpgrade}>
              {ctaLabel ?? `Upgrade to ${variant.charAt(0).toUpperCase()}${variant.slice(1)}`}
            </Button>
          )}
          {onDismiss && (
            <button
              type="button"
              onClick={onDismiss}
              aria-label="Dismiss upgrade notice"
              className="inline-flex h-8 w-8 items-center justify-center rounded-md text-text-muted hover:bg-bg/60 hover:text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          )}
        </div>
      </div>
    </section>
  );
}
