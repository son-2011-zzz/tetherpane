'use client';

import React from 'react';
import { Check } from 'lucide-react';
import { cn } from '@/lib/cn';
import { Button } from './Button';

export type PricingTierVariant = 'free' | 'pro' | 'premium' | 'ultra';

export interface PricingTierCardProps {
  variant: PricingTierVariant;
  name: string;
  priceLabel: string;
  periodLabel?: string;
  tagline: string;
  features: string[];
  highlighted?: boolean;
  currentPlan?: boolean;
  loading?: boolean;
  ctaLabel?: string;
  onSelect?: () => void;
  className?: string;
}

export function PricingTierCard({
  name,
  priceLabel,
  periodLabel = '/mo',
  tagline,
  features,
  highlighted = false,
  currentPlan = false,
  loading = false,
  ctaLabel,
  onSelect,
  className,
}: PricingTierCardProps) {
  return (
    <article
      className={cn(
        'flex flex-col justify-between rounded-lg bg-surface-elevated p-6 transition-shadow duration-base ease-brand',
        highlighted
          ? 'border-2 border-accent shadow-pop'
          : 'border border-border shadow-card',
        className,
      )}
    >
      <div>
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-lg font-semibold text-text">{name}</h3>
          {currentPlan ? (
            <span className="rounded-pill bg-success-subtle px-2.5 py-0.5 text-xs font-semibold text-success">
              Current plan
            </span>
          ) : highlighted ? (
            <span className="rounded-pill bg-accent-subtle px-2.5 py-0.5 text-xs font-semibold text-accent">
              Most popular
            </span>
          ) : null}
        </div>

        <p className="mt-1.5 text-sm text-text-muted">{tagline}</p>

        <div className="mt-5 flex items-baseline gap-1">
          <span className="text-3xl font-bold tracking-tight text-text">{priceLabel}</span>
          {priceLabel !== '$0' && <span className="text-sm text-text-muted">{periodLabel}</span>}
        </div>

        <ul className="mt-6 space-y-2.5 text-sm text-text">
          {features.map((feat) => (
            <li key={feat} className="flex items-start gap-2.5">
              <Check className="mt-0.5 h-4 w-4 shrink-0 text-success" aria-hidden="true" />
              <span>{feat}</span>
            </li>
          ))}
        </ul>
      </div>

      <div className="mt-6 pt-4 border-t border-border">
        <Button
          variant={highlighted ? 'primary' : 'secondary'}
          fullWidth
          disabled={currentPlan}
          loading={loading}
          onClick={onSelect}
        >
          {currentPlan ? 'Active plan' : ctaLabel ?? `Choose ${name}`}
        </Button>
      </div>
    </article>
  );
}
