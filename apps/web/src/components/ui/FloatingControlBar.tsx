'use client';

import React from 'react';
import {
  ChevronDown,
  ChevronUp,
  Eye,
  EyeOff,
  Keyboard,
  Monitor,
  RefreshCw,
  SlidersHorizontal,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { cn } from '@/lib/cn';

export type FloatingControlBarVariant = 'collapsed-pill' | 'expanded-bar';

export interface FloatingControlBarProps {
  variant?: FloatingControlBarVariant;
  pinnedKeyboardOpen?: boolean;
  privacyCurtainOn?: boolean;
  audioOn?: boolean;
  disabled?: boolean;
  reconnecting?: boolean;
  onToggleExpand?: () => void;
  onToggleKeyboard?: () => void;
  onTogglePrivacy?: () => void;
  onToggleAudio?: () => void;
  onSwitchMonitor?: () => void;
  onRequestIdr?: () => void;
  onOpenQuality?: () => void;
  className?: string;
}

export function FloatingControlBar({
  variant = 'expanded-bar',
  pinnedKeyboardOpen = false,
  privacyCurtainOn = false,
  audioOn = true,
  disabled = false,
  reconnecting = false,
  onToggleExpand,
  onToggleKeyboard,
  onTogglePrivacy,
  onToggleAudio,
  onSwitchMonitor,
  onRequestIdr,
  onOpenQuality,
  className,
}: FloatingControlBarProps) {
  const isCollapsed = variant === 'collapsed-pill';

  const btnBase =
    'inline-flex h-10 items-center justify-center gap-1.5 rounded-pill px-3 text-xs font-semibold transition-colors duration-fast ease-brand focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent disabled:opacity-45 disabled:cursor-not-allowed';

  return (
    <div
      role="toolbar"
      aria-label="Remote stream controls"
      className={cn(
        'inline-flex flex-wrap items-center gap-1.5 rounded-pill bg-canvas-surface px-2.5 py-1.5 text-on-canvas shadow-floating border border-on-canvas/15',
        className,
      )}
    >
      <button
        type="button"
        aria-expanded={!isCollapsed}
        onClick={onToggleExpand}
        className={cn(btnBase, 'hover:bg-on-canvas/10 text-on-canvas')}
      >
        {isCollapsed ? (
          <ChevronUp className="h-4 w-4" aria-hidden="true" />
        ) : (
          <ChevronDown className="h-4 w-4" aria-hidden="true" />
        )}
        <span>{reconnecting ? 'Reconnecting…' : 'Controls'}</span>
      </button>

      {!isCollapsed && (
        <>
          <button
            type="button"
            disabled={disabled}
            aria-pressed={pinnedKeyboardOpen}
            onClick={onToggleKeyboard}
            className={cn(
              btnBase,
              pinnedKeyboardOpen
                ? 'bg-accent text-on-accent'
                : 'text-on-canvas hover:bg-on-canvas/10',
            )}
          >
            <Keyboard className="h-4 w-4" aria-hidden="true" />
            <span>Keyboard</span>
          </button>

          <button
            type="button"
            disabled={disabled}
            aria-pressed={privacyCurtainOn}
            onClick={onTogglePrivacy}
            className={cn(
              btnBase,
              privacyCurtainOn
                ? 'bg-accent text-on-accent'
                : 'text-on-canvas hover:bg-on-canvas/10',
            )}
          >
            {privacyCurtainOn ? (
              <EyeOff className="h-4 w-4" aria-hidden="true" />
            ) : (
              <Eye className="h-4 w-4" aria-hidden="true" />
            )}
            <span>Privacy</span>
          </button>

          <button
            type="button"
            disabled={disabled}
            aria-pressed={audioOn}
            onClick={onToggleAudio}
            className={cn(
              btnBase,
              audioOn ? 'text-on-canvas hover:bg-on-canvas/10' : 'bg-danger text-on-danger',
            )}
          >
            {audioOn ? (
              <Volume2 className="h-4 w-4" aria-hidden="true" />
            ) : (
              <VolumeX className="h-4 w-4" aria-hidden="true" />
            )}
            <span>Audio</span>
          </button>

          <button
            type="button"
            disabled={disabled}
            onClick={onSwitchMonitor}
            className={cn(btnBase, 'text-on-canvas hover:bg-on-canvas/10')}
          >
            <Monitor className="h-4 w-4" aria-hidden="true" />
            <span>Monitor</span>
          </button>

          <button
            type="button"
            disabled={disabled}
            onClick={onRequestIdr}
            className={cn(btnBase, 'text-on-canvas hover:bg-on-canvas/10')}
          >
            <RefreshCw className="h-4 w-4" aria-hidden="true" />
            <span>IDR</span>
          </button>

          {onOpenQuality && (
            <button
              type="button"
              disabled={disabled}
              onClick={onOpenQuality}
              className={cn(btnBase, 'text-on-canvas hover:bg-on-canvas/10')}
            >
              <SlidersHorizontal className="h-4 w-4" aria-hidden="true" />
              <span>Quality</span>
            </button>
          )}
        </>
      )}
    </div>
  );
}
