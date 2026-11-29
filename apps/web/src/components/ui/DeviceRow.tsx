'use client';

import React from 'react';
import { Lock, Monitor, ShieldAlert, Smartphone, Trash2 } from 'lucide-react';
import { cn } from '@/lib/cn';
import { Button } from './Button';
import { StatusBadge, StatusBadgeVariant } from './StatusBadge';

export type DeviceRowVariant = 'mobile-client' | 'host-pc' | 'locked-device' | 'revoked';

export interface DeviceRowProps {
  variant: DeviceRowVariant;
  name: string;
  subtitle: string;
  fingerprint?: string;
  statusVariant?: StatusBadgeVariant;
  statusLabel?: string;
  deviceLockEnabled?: boolean;
  canToggleLock?: boolean;
  selected?: boolean;
  loading?: boolean;
  error?: string | null;
  onToggleLock?: () => void;
  onRevoke?: () => void;
  onSelect?: () => void;
  className?: string;
}

export function DeviceRow({
  variant,
  name,
  subtitle,
  fingerprint,
  statusVariant,
  statusLabel,
  deviceLockEnabled = false,
  canToggleLock = true,
  selected = false,
  loading = false,
  error = null,
  onToggleLock,
  onRevoke,
  onSelect,
  className,
}: DeviceRowProps) {
  const isHost = variant === 'host-pc';
  const isRevoked = variant === 'revoked';
  const isLocked = variant === 'locked-device' || deviceLockEnabled;

  if (loading) {
    return (
      <div
        aria-busy="true"
        aria-label="Loading device row"
        className={cn(
          'flex items-center justify-between gap-4 rounded-md border border-border bg-surface-elevated p-4 animate-pulse',
          className,
        )}
      >
        <div className="flex items-center gap-3">
          <div className="h-10 w-10 rounded-md bg-surface-subtle" />
          <div className="space-y-2">
            <div className="h-4 w-36 rounded bg-surface-subtle" />
            <div className="h-3 w-48 rounded bg-surface-subtle" />
          </div>
        </div>
        <div className="h-8 w-24 rounded-md bg-surface-subtle" />
      </div>
    );
  }

  const resolvedStatus: StatusBadgeVariant =
    statusVariant ?? (isRevoked ? 'error' : isHost ? 'online-relay' : 'online-lan');
  const resolvedStatusLabel = statusLabel ?? (isRevoked ? 'Revoked (403)' : undefined);

  return (
    <div
      onClick={onSelect}
      className={cn(
        'rounded-md border p-4 transition-colors duration-fast ease-brand',
        selected
          ? 'border-accent bg-accent-subtle/40'
          : 'border-border bg-surface-elevated hover:bg-surface',
        isRevoked && 'opacity-75',
        onSelect && 'cursor-pointer',
        className,
      )}
    >
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex items-start gap-3 min-w-0">
          <div
            className={cn(
              'flex h-10 w-10 shrink-0 items-center justify-center rounded-md border',
              isRevoked
                ? 'border-danger/30 bg-danger-subtle text-danger'
                : 'border-border bg-surface text-text',
            )}
            aria-hidden="true"
          >
            {isRevoked ? (
              <ShieldAlert className="h-5 w-5" />
            ) : isHost ? (
              <Monitor className="h-5 w-5" />
            ) : (
              <Smartphone className="h-5 w-5" />
            )}
          </div>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <p className="truncate text-sm font-semibold text-text">{name}</p>
              <StatusBadge variant={resolvedStatus} label={resolvedStatusLabel} size="sm" />
              {isLocked && !isRevoked && (
                <span className="inline-flex items-center gap-1 rounded-pill bg-accent-subtle px-2 py-0.5 text-xs font-semibold text-accent">
                  <Lock className="h-3 w-3" aria-hidden="true" />
                  Device Lock
                </span>
              )}
            </div>
            <p className="mt-0.5 text-xs text-text-muted">{subtitle}</p>
            {fingerprint && (
              <p className="mt-1 font-mono text-xs text-text-muted truncate">
                FP: {fingerprint}
              </p>
            )}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2 shrink-0">
          {!isHost && onToggleLock && (
            <Button
              size="sm"
              variant={isLocked ? 'primary' : 'secondary'}
              disabled={isRevoked || !canToggleLock}
              aria-label={`${isLocked ? 'Disable' : 'Enable'} Device Lock for ${name}`}
              onClick={(e) => {
                e.stopPropagation();
                onToggleLock();
              }}
            >
              {isLocked ? 'Locked' : 'Lock Device'}
            </Button>
          )}
          {onRevoke && (
            <Button
              size="sm"
              variant="danger"
              disabled={isRevoked}
              aria-label={`Revoke ${name}`}
              onClick={(e) => {
                e.stopPropagation();
                onRevoke();
              }}
            >
              <Trash2 className="h-3.5 w-3.5 inline mr-1" aria-hidden="true" />
              {isRevoked ? 'Revoked' : 'Revoke'}
            </Button>
          )}
        </div>
      </div>

      {error && (
        <p role="alert" className="mt-2 text-xs font-medium text-danger">
          {error}
        </p>
      )}
    </div>
  );
}
