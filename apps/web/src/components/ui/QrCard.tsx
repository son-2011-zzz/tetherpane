'use client';

import React, { useState } from 'react';
import { Check, Copy, QrCode, RefreshCw } from 'lucide-react';
import { cn } from '@/lib/cn';
import { Button } from './Button';

export type QrCardVariant = 'standard' | 'expired-refresh';
export type QrCardState = 'ready' | 'loading' | 'expired' | 'error' | 'empty';

export interface QrCardProps {
  variant?: QrCardVariant;
  state?: QrCardState;
  pairingCode?: string;
  lanAddress?: string;
  expiresInSec?: number;
  errorMessage?: string;
  onRefresh?: () => void;
  className?: string;
}

/** Deterministic decorative matrix derived from pairingCode (clean-room SVG visual). */
function QrMatrix({ code }: { code: string }) {
  const size = 9;
  const cells: boolean[] = [];
  let hash = 2166136261;
  for (let i = 0; i < code.length; i++) {
    hash ^= code.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  for (let r = 0; r < size; r++) {
    for (let c = 0; c < size; c++) {
      const inCorner =
        (r < 3 && c < 3) || (r < 3 && c >= size - 3) || (r >= size - 3 && c < 3);
      if (inCorner) {
        const border =
          r === 0 || r === 2 || r === size - 1 || r === size - 3 || c === 0 || c === 2 || c === size - 1 || c === size - 3;
        cells.push(border || (r === 1 && c === 1) || (r === 1 && c === size - 2) || (r === size - 2 && c === 1));
      } else {
        const bit = ((hash >>> ((r * size + c) % 24)) ^ (r * 7 + c * 13)) & 1;
        cells.push(bit === 1);
      }
    }
  }

  return (
    <svg
      viewBox={`0 0 ${size} ${size}`}
      role="img"
      aria-label={`Pairing QR graphic for code ${code}`}
      className="h-40 w-40 rounded-md border border-border bg-bg p-2"
    >
      {cells.map((filled, idx) =>
        filled ? (
          <rect
            key={idx}
            x={idx % size}
            y={Math.floor(idx / size)}
            width={0.92}
            height={0.92}
            rx={0.12}
            className="fill-text"
          />
        ) : null,
      )}
    </svg>
  );
}

export function QrCard({
  variant = 'standard',
  state = 'ready',
  pairingCode = 'SD-842-K9Q',
  lanAddress = '192.168.1.24:48200',
  expiresInSec = 180,
  errorMessage = 'Could not generate a LAN pairing token.',
  onRefresh,
  className,
}: QrCardProps) {
  const [copied, setCopied] = useState(false);

  const effectiveState: QrCardState = variant === 'expired-refresh' ? 'expired' : state;

  const handleCopy = async () => {
    try {
      if (typeof navigator !== 'undefined' && navigator.clipboard) {
        await navigator.clipboard.writeText(pairingCode);
      }
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      setCopied(false);
    }
  };

  return (
    <div
      className={cn(
        'w-full max-w-[300px] rounded-lg border border-border bg-surface-elevated p-5 shadow-card',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <QrCode className="h-4 w-4 text-accent" aria-hidden="true" />
          <h3 className="text-sm font-semibold text-text">LAN QR Pairing</h3>
        </div>
        {effectiveState === 'ready' && (
          <span className="text-xs font-medium text-text-muted">
            Expires in {Math.floor(expiresInSec / 60)}m {expiresInSec % 60}s
          </span>
        )}
      </div>

      <div className="mt-4 flex flex-col items-center">
        {effectiveState === 'loading' && (
          <div
            aria-busy="true"
            aria-label="Generating pairing QR code"
            className="flex h-40 w-40 animate-pulse items-center justify-center rounded-md bg-surface-subtle text-xs text-text-muted"
          >
            Generating…
          </div>
        )}

        {effectiveState === 'empty' && (
          <div className="flex h-40 w-40 flex-col items-center justify-center rounded-md border border-dashed border-border-input bg-surface text-center p-3">
            <p className="text-xs text-text-muted">No active pairing invite</p>
            {onRefresh && (
              <Button size="sm" variant="primary" className="mt-2" onClick={onRefresh}>
                Generate QR
              </Button>
            )}
          </div>
        )}

        {effectiveState === 'error' && (
          <div
            role="alert"
            className="flex h-40 w-40 flex-col items-center justify-center rounded-md border border-danger/30 bg-danger-subtle p-3 text-center"
          >
            <p className="text-xs font-medium text-danger">{errorMessage}</p>
            {onRefresh && (
              <Button size="sm" variant="secondary" className="mt-2" onClick={onRefresh}>
                Retry
              </Button>
            )}
          </div>
        )}

        {effectiveState === 'expired' && (
          <div className="relative flex h-40 w-40 items-center justify-center rounded-md border border-border bg-surface-subtle p-3 text-center">
            <div className="flex flex-col items-center gap-2">
              <p className="text-xs font-semibold text-text">Invite expired</p>
              <Button size="sm" variant="primary" onClick={onRefresh}>
                <RefreshCw className="h-3.5 w-3.5 inline mr-1" aria-hidden="true" />
                Rotate QR
              </Button>
            </div>
          </div>
        )}

        {effectiveState === 'ready' && <QrMatrix code={pairingCode} />}
      </div>

      {effectiveState === 'ready' && (
        <div className="mt-4 space-y-2">
          <div className="flex items-center justify-between rounded-md bg-surface-subtle px-3 py-2">
            <code className="font-mono text-sm font-semibold tracking-wider text-text">
              {pairingCode}
            </code>
            <button
              type="button"
              onClick={handleCopy}
              aria-label={`Copy pairing code ${pairingCode}`}
              className="inline-flex items-center gap-1 rounded-sm px-2 py-1 text-xs font-semibold text-accent hover:bg-bg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
            >
              {copied ? <Check className="h-3.5 w-3.5" aria-hidden="true" /> : <Copy className="h-3.5 w-3.5" aria-hidden="true" />}
              <span aria-live="polite">{copied ? 'Copied' : 'Copy'}</span>
            </button>
          </div>
          <p className="text-center font-mono text-xs text-text-muted">{lanAddress}</p>
        </div>
      )}
    </div>
  );
}
