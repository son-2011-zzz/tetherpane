'use client';

import React from 'react';
import { AlertCircle, CheckCircle2, Info, TriangleAlert, X } from 'lucide-react';
import { cn } from '@/lib/cn';

export type ToastVariant = 'info' | 'success' | 'warning' | 'error';

export interface ToastProps {
  variant?: ToastVariant;
  title: string;
  description?: string;
  onDismiss?: () => void;
  className?: string;
}

const variantClasses: Record<ToastVariant, string> = {
  info: 'border-border bg-surface-elevated text-text',
  success: 'border-success/40 bg-success-subtle text-success',
  warning: 'border-warning/40 bg-warning-subtle text-warning',
  error: 'border-danger/40 bg-danger-subtle text-danger',
};

export function Toast({
  variant = 'info',
  title,
  description,
  onDismiss,
  className,
}: ToastProps) {
  const isAssertive = variant === 'error' || variant === 'warning';
  const Icon =
    variant === 'success'
      ? CheckCircle2
      : variant === 'warning'
        ? TriangleAlert
        : variant === 'error'
          ? AlertCircle
          : Info;

  return (
    <div
      role={isAssertive ? 'alert' : 'status'}
      aria-live={isAssertive ? 'assertive' : 'polite'}
      className={cn(
        'flex w-full max-w-[380px] items-start gap-3 rounded-md border p-3.5 shadow-pop',
        variantClasses[variant],
        className,
      )}
    >
      <Icon className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
      <div className="min-w-0 flex-1">
        <p className="text-sm font-semibold">{title}</p>
        {description && <p className="mt-0.5 text-xs opacity-90">{description}</p>}
      </div>
      {onDismiss && (
        <button
          type="button"
          onClick={onDismiss}
          aria-label="Dismiss notification"
          className="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-sm hover:bg-bg/40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
        >
          <X className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      )}
    </div>
  );
}
