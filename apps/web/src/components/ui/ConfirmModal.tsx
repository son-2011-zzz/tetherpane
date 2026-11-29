'use client';

import React, { useEffect, useId, useState } from 'react';
import { AlertTriangle, X } from 'lucide-react';
import { cn } from '@/lib/cn';
import { Button } from './Button';

export type ConfirmModalVariant = 'revoke-device' | 'delete-account' | 'uac-install';

export interface ConfirmModalProps {
  variant: ConfirmModalVariant;
  open: boolean;
  title: string;
  description: string;
  confirmLabel?: string;
  cancelLabel?: string;
  requiredMatchText?: string;
  requiredMatchPlaceholder?: string;
  confirming?: boolean;
  error?: string | null;
  onConfirm: () => void | Promise<void>;
  onClose: () => void;
  className?: string;
}

export function ConfirmModal({
  variant,
  open,
  title,
  description,
  confirmLabel,
  cancelLabel = 'Cancel',
  requiredMatchText,
  requiredMatchPlaceholder,
  confirming = false,
  error = null,
  onConfirm,
  onClose,
  className,
}: ConfirmModalProps) {
  const titleId = useId();
  const descId = useId();
  const inputId = useId();
  const [typed, setTyped] = useState('');

  useEffect(() => {
    if (!open) {
      setTyped('');
      return;
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !confirming) {
        onClose();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, confirming, onClose]);

  if (!open) return null;

  const isDestructive = variant === 'revoke-device' || variant === 'delete-account';
  const matchSatisfied = !requiredMatchText || typed.trim().toLowerCase() === requiredMatchText.toLowerCase();

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-canvas/60 p-4"
      role="presentation"
      onClick={() => {
        if (!confirming) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={descId}
        onClick={(e) => e.stopPropagation()}
        className={cn(
          'w-full max-w-[460px] rounded-lg border border-border bg-surface-elevated p-6 shadow-pop',
          className,
        )}
      >
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-start gap-3">
            <div
              className={cn(
                'flex h-10 w-10 shrink-0 items-center justify-center rounded-md',
                isDestructive
                  ? 'bg-danger-subtle text-danger'
                  : 'bg-accent-subtle text-accent',
              )}
              aria-hidden="true"
            >
              <AlertTriangle className="h-5 w-5" />
            </div>
            <div>
              <h2 id={titleId} className="text-base font-semibold text-text">
                {title}
              </h2>
              <p id={descId} className="mt-1 text-sm text-text-muted">
                {description}
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={confirming}
            onClick={onClose}
            aria-label="Close dialog"
            className="inline-flex h-8 w-8 items-center justify-center rounded-md text-text-muted hover:bg-surface-subtle hover:text-text"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        {requiredMatchText && (
          <div className="mt-4">
            <label htmlFor={inputId} className="block text-xs font-semibold text-text">
              Type <span className="font-mono text-danger">{requiredMatchText}</span> to confirm
            </label>
            <input
              id={inputId}
              type="text"
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
              placeholder={requiredMatchPlaceholder ?? requiredMatchText}
              className="mt-1.5 h-10 w-full rounded-md border border-border-input bg-bg px-3 text-sm text-text focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
            />
          </div>
        )}

        {error && (
          <p
            role="alert"
            className="mt-4 rounded-md border border-danger/30 bg-danger-subtle px-3 py-2 text-xs font-medium text-danger"
          >
            {error}
          </p>
        )}

        <div className="mt-6 flex items-center justify-end gap-2">
          <Button variant="secondary" size="sm" disabled={confirming} onClick={onClose}>
            {cancelLabel}
          </Button>
          <Button
            variant={isDestructive ? 'danger' : 'primary'}
            size="sm"
            loading={confirming}
            disabled={!matchSatisfied}
            onClick={onConfirm}
          >
            {confirmLabel ?? (isDestructive ? 'Confirm' : 'Continue')}
          </Button>
        </div>
      </div>
    </div>
  );
}
