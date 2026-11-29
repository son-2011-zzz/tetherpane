'use client';

import React from 'react';
import { Lock } from 'lucide-react';
import { cn } from '@/lib/cn';

export type QualitySliderVariant = 'resolution-fps' | 'bitrate' | 'chroma-444';

export interface QualitySliderGroupProps {
  variant?: QualitySliderVariant;
  resolution?: '1080p' | '1440p' | '4K';
  fps?: 30 | 60 | 120;
  bitrateMbps?: number;
  chroma444?: boolean;
  planGatedLabel?: string | null;
  disabled?: boolean;
  onResolutionChange?: (value: '1080p' | '1440p' | '4K') => void;
  onFpsChange?: (value: 30 | 60 | 120) => void;
  onBitrateChange?: (mbps: number) => void;
  onChromaChange?: (enabled: boolean) => void;
  className?: string;
}

export function QualitySliderGroup({
  variant = 'resolution-fps',
  resolution = '1080p',
  fps = 60,
  bitrateMbps = 18,
  chroma444 = false,
  planGatedLabel = null,
  disabled = false,
  onResolutionChange,
  onFpsChange,
  onBitrateChange,
  onChromaChange,
  className,
}: QualitySliderGroupProps) {
  const locked = Boolean(planGatedLabel);
  const isDisabled = disabled || locked;

  return (
    <div
      className={cn(
        'rounded-md border border-border bg-surface p-4 space-y-3',
        className,
      )}
    >
      <div className="flex items-center justify-between gap-2">
        <span className="text-sm font-semibold text-text">
          {variant === 'bitrate'
            ? 'Target Video Bitrate'
            : variant === 'chroma-444'
              ? '4:4:4 Chroma Color & Stylus Pressure'
              : 'Resolution & Frame Rate'}
        </span>
        {planGatedLabel && (
          <span className="inline-flex items-center gap-1 rounded-pill bg-warning-subtle px-2 py-0.5 text-xs font-semibold text-warning">
            <Lock className="h-3 w-3" aria-hidden="true" />
            {planGatedLabel}
          </span>
        )}
      </div>

      {variant === 'resolution-fps' && (
        <div className="space-y-3">
          <div role="radiogroup" aria-label="Target resolution" className="grid grid-cols-3 gap-2">
            {(['1080p', '1440p', '4K'] as const).map((res) => (
              <button
                key={res}
                type="button"
                role="radio"
                aria-checked={resolution === res}
                disabled={isDisabled}
                onClick={() => onResolutionChange?.(res)}
                className={cn(
                  'h-9 rounded-md border text-xs font-semibold transition-colors duration-fast',
                  resolution === res
                    ? 'border-accent bg-accent text-on-accent'
                    : 'border-border-input bg-surface-elevated text-text hover:bg-surface-subtle',
                )}
              >
                {res}
              </button>
            ))}
          </div>

          <div role="radiogroup" aria-label="Target frame rate" className="grid grid-cols-3 gap-2">
            {([30, 60, 120] as const).map((rate) => (
              <button
                key={rate}
                type="button"
                role="radio"
                aria-checked={fps === rate}
                disabled={isDisabled}
                onClick={() => onFpsChange?.(rate)}
                className={cn(
                  'h-9 rounded-md border text-xs font-semibold transition-colors duration-fast',
                  fps === rate
                    ? 'border-accent bg-accent text-on-accent'
                    : 'border-border-input bg-surface-elevated text-text hover:bg-surface-subtle',
                )}
              >
                {rate} FPS
              </button>
            ))}
          </div>
        </div>
      )}

      {variant === 'bitrate' && (
        <div className="space-y-1.5">
          <div className="flex items-center justify-between text-xs text-text-muted">
            <label htmlFor="quality-bitrate-slider">Stream bandwidth ceiling</label>
            <span className="font-mono font-semibold text-text">{bitrateMbps} Mbps</span>
          </div>
          <input
            id="quality-bitrate-slider"
            type="range"
            min={4}
            max={60}
            step={2}
            value={bitrateMbps}
            disabled={isDisabled}
            aria-valuetext={`${bitrateMbps} megabits per second`}
            onChange={(e) => onBitrateChange?.(Number(e.target.value))}
            className="w-full accent-[var(--color-accent)]"
          />
        </div>
      )}

      {variant === 'chroma-444' && (
        <div className="flex items-center justify-between gap-3">
          <p className="text-xs text-text-muted">
            Crisp sub-pixel text rendering for IDE, CAD, and color-critical workflows.
          </p>
          <button
            type="button"
            role="switch"
            aria-label="Text-Sharp 4:4:4 chroma"
            aria-checked={chroma444}
            disabled={isDisabled}
            onClick={() => onChromaChange?.(!chroma444)}
            className={cn(
              'relative inline-flex h-6 w-11 shrink-0 items-center rounded-pill border transition-colors duration-fast',
              chroma444
                ? 'border-accent bg-accent'
                : 'border-border-input bg-surface-subtle',
            )}
          >
            <span
              className={cn(
                'inline-block h-4 w-4 rounded-pill bg-bg shadow-card transition-transform duration-fast',
                chroma444 ? 'translate-x-5' : 'translate-x-1',
              )}
            />
          </button>
        </div>
      )}
    </div>
  );
}
