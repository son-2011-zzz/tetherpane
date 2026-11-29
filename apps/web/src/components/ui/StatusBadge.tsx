'use client';

import React from 'react';
import { cn } from '@/lib/cn';

export type StatusBadgeVariant = 'online-lan' | 'online-relay' | 'offline' | 'plan-locked' | 'error';

export interface StatusBadgeProps {
  variant?: StatusBadgeVariant;
  label?: string;
  size?: 'sm' | 'md';
  loading?: boolean;
  className?: string;
}

const defaultLabels: Record<StatusBadgeVariant, string> = {
  'online-lan': 'LAN Online',
  'online-relay': 'Relay E2EE',
  offline: 'Offline',
  'plan-locked': 'Plan Locked',
  error: 'Error',
};

const variantClasses: Record<StatusBadgeVariant, string> = {
  'online-lan': 'bg-success-subtle text-success border-success/20',
  'online-relay': 'bg-accent-subtle text-accent border-accent/20',
  offline: 'bg-surface-subtle text-text-muted border-border',
  'plan-locked': 'bg-warning-subtle text-warning border-warning/20',
  error: 'bg-danger-subtle text-danger border-danger/20',
};

const dotClasses: Record<StatusBadgeVariant, string> = {
  'online-lan': 'bg-success',
  'online-relay': 'bg-accent',
  offline: 'bg-text-muted',
  'plan-locked': 'bg-warning',
  error: 'bg-danger',
};

export function StatusBadge({
  variant = 'offline',
  label,
  size = 'md',
  loading = false,
  className,
}: StatusBadgeProps) {
  if (loading) {
    return (
      <span
        role="status"
        aria-busy="true"
        aria-label="Loading status"
        className={cn(
          'inline-block animate-pulse rounded-pill bg-surface-subtle',
          size === 'sm' ? 'h-5 w-16' : 'h-6 w-20',
          className,
        )}
      />
    );
  }

  return (
    <span
      role="status"
      className={cn(
        'inline-flex items-center gap-1.5 rounded-pill border font-semibold whitespace-nowrap',
        size === 'sm' ? 'h-[22px] px-2 text-xs' : 'h-[26px] px-2.5 text-xs',
        variantClasses[variant],
        className,
      )}
    >
      <span className={cn('h-1.5 w-1.5 rounded-pill shrink-0', dotClasses[variant])} aria-hidden="true" />
      <span>{label ?? defaultLabels[variant]}</span>
    </span>
  );
}
