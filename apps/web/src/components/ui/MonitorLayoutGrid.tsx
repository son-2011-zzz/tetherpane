'use client';

import React from 'react';
import { Monitor, PlusSquare } from 'lucide-react';
import { cn } from '@/lib/cn';

export type MonitorLayoutVariant = 'physical-only' | 'with-virtual' | 'kvm-4-edge';

export interface MonitorTile {
  id: string;
  label: string;
  resolution: string;
  refreshHz: number;
  isVirtual?: boolean;
  edge?: 'center' | 'top' | 'right' | 'bottom' | 'left';
}

export interface MonitorLayoutGridProps {
  variant?: MonitorLayoutVariant;
  monitors: MonitorTile[];
  activeId?: string;
  loading?: boolean;
  error?: string | null;
  onSelect?: (id: string) => void;
  className?: string;
}

export function MonitorLayoutGrid({
  variant = 'physical-only',
  monitors,
  activeId,
  loading = false,
  error = null,
  onSelect,
  className,
}: MonitorLayoutGridProps) {
  if (loading) {
    return (
      <div
        aria-busy="true"
        aria-label="Loading monitor layout"
        className={cn(
          'grid grid-cols-2 gap-3 rounded-lg border border-border bg-surface p-4 animate-pulse',
          className,
        )}
      >
        <div className="h-24 rounded-md bg-surface-subtle" />
        <div className="h-24 rounded-md bg-surface-subtle" />
      </div>
    );
  }

  if (error) {
    return (
      <div
        role="alert"
        className={cn(
          'rounded-lg border border-danger/30 bg-danger-subtle p-4 text-sm text-danger',
          className,
        )}
      >
        {error}
      </div>
    );
  }

  if (monitors.length === 0) {
    return (
      <div
        className={cn(
          'rounded-lg border border-dashed border-border-input bg-surface p-6 text-center text-sm text-text-muted',
          className,
        )}
      >
        No displays detected on host yet.
      </div>
    );
  }

  return (
    <div
      role="group"
      aria-label="Monitor and KVM display layout"
      className={cn('rounded-lg border border-border bg-surface p-4', className)}
    >
      <div className="mb-3 flex items-center justify-between text-xs font-semibold text-text-muted">
        <span>
          {variant === 'kvm-4-edge'
            ? 'Multi-PC KVM 4-Edge Arrangement'
            : variant === 'with-virtual'
              ? 'Physical + Virtual Extended Display'
              : 'Physical Monitors'}
        </span>
        <span>{monitors.length} active</span>
      </div>

      <div
        className={cn(
          'grid gap-3',
          variant === 'kvm-4-edge' ? 'grid-cols-1 sm:grid-cols-3' : 'grid-cols-1 sm:grid-cols-2',
        )}
      >
        {monitors.map((mon) => {
          const isActive = mon.id === activeId;
          return (
            <button
              key={mon.id}
              type="button"
              aria-pressed={isActive}
              onClick={() => onSelect?.(mon.id)}
              className={cn(
                'flex flex-col items-start justify-between rounded-md border p-3.5 text-left transition-all duration-fast ease-brand',
                'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent',
                mon.isVirtual && 'border-dashed',
                isActive
                  ? 'border-accent bg-accent-subtle shadow-card'
                  : 'border-border bg-surface-elevated hover:border-border-input',
              )}
            >
              <div className="flex w-full items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1.5 text-sm font-semibold text-text">
                  {mon.isVirtual ? (
                    <PlusSquare className="h-4 w-4 text-accent" aria-hidden="true" />
                  ) : (
                    <Monitor className="h-4 w-4 text-text-muted" aria-hidden="true" />
                  )}
                  {mon.label}
                </span>
                {mon.edge && (
                  <span className="rounded-pill bg-surface-subtle px-2 py-0.5 font-mono text-[11px] uppercase text-text-muted">
                    {mon.edge}
                  </span>
                )}
              </div>
              <div className="mt-3 flex items-center gap-2 text-xs text-text-muted">
                <span className="font-mono">{mon.resolution}</span>
                <span>·</span>
                <span>{mon.refreshHz} Hz</span>
                {mon.isVirtual && (
                  <>
                    <span>·</span>
                    <span className="font-semibold text-accent">HiDPI Virtual</span>
                  </>
                )}
              </div>
            </button>
          );
        })}
      </div>
    </div>
  );
}
