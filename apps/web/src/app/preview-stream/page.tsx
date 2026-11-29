'use client';

import React, { useCallback, useEffect, useRef, useState } from 'react';
import { Play, PlugZap, Radio, ShieldCheck, Square, Terminal } from 'lucide-react';
import {
  Button,
  FloatingControlBar,
  MonitorLayoutGrid,
  QualitySliderGroup,
  StatusBadge,
  type MonitorTile,
} from '@/components/ui';
import {
  decodeRdFrame,
  deriveAes256GcmKeyFromX25519,
  encodeRdFrame,
  FrameType,
  generateEphemeralX25519,
  unwrapE2eeRdFrame,
  wrapE2eeRdFrame,
  type ControlActionFrame,
  type DisplayDescriptor,
  type HelloControlFrame,
  type InputEventPayload,
  type WelcomeControlFrame,
} from '@/lib/wire-protocol';

type ConnectionState = 'disconnected' | 'connecting' | 'connected' | 'loopback' | 'error';

export default function PreviewStreamPage() {
  const [wsUrl, setWsUrl] = useState('ws://127.0.0.1:48200/local/v1/stream');
  const [peerTicket, setPeerTicket] = useState('dev-local-peer-ticket');
  const [connState, setConnState] = useState<ConnectionState>('disconnected');
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [e2eeActive, setE2eeActive] = useState(false);

  const [barExpanded, setBarExpanded] = useState(true);
  const [pinnedKbOpen, setPinnedKbOpen] = useState(false);
  const [privacyOn, setPrivacyOn] = useState(false);
  const [audioOn, setAudioOn] = useState(true);
  const [qualityOpen, setQualityOpen] = useState(false);

  const [resolution, setResolution] = useState<'1080p' | '1440p' | '4K'>('1080p');
  const [fpsCap, setFpsCap] = useState<30 | 60 | 120>(30);
  const [bitrateMbps, setBitrateMbps] = useState(16);

  const [sessionId, setSessionId] = useState<string | null>(null);
  const [negotiatedLabel, setNegotiatedLabel] = useState('—');
  const [framesDecoded, setFramesDecoded] = useState(0);
  const [rttMs, setRttMs] = useState<number | null>(null);
  const [displays, setDisplays] = useState<MonitorTile[]>([
    { id: '0', label: 'Primary Monitor', resolution: '1920×1080', refreshHz: 60 },
  ]);
  const [activeDisplayId, setActiveDisplayId] = useState('0');
  const [eventLog, setEventLog] = useState<string[]>([]);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const wsRef = useRef<WebSocket | null>(null);
  const aesKeyRef = useRef<CryptoKey | null>(null);
  const inputSeqRef = useRef(0);
  const loopbackTimerRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const pingTimerRef = useRef<ReturnType<typeof setInterval> | null>(null);

  const pushLog = useCallback((entry: string) => {
    setEventLog((prev) => [`[${new Date().toLocaleTimeString()}] ${entry}`, ...prev].slice(0, 14));
  }, []);

  const renderVideoPayload = useCallback(async (payload: Uint8Array, seq: number, isKey: boolean) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    // Detect JPEG (FF D8) or PNG (89 50 4E 47) payload from MJPEG/image host encoder
    const isJpeg = payload.length > 2 && payload[0] === 0xff && payload[1] === 0xd8;
    const isPng =
      payload.length > 4 &&
      payload[0] === 0x89 &&
      payload[1] === 0x50 &&
      payload[2] === 0x4e &&
      payload[3] === 0x47;

    if (isJpeg || isPng) {
      try {
        const copy = new Uint8Array(payload.byteLength);
        copy.set(payload);
        const blob = new Blob([copy.buffer], { type: isJpeg ? 'image/jpeg' : 'image/png' });
        const bitmap = await createImageBitmap(blob);
        canvas.width = bitmap.width;
        canvas.height = bitmap.height;
        ctx.drawImage(bitmap, 0, 0);
        bitmap.close();
        setFramesDecoded((n) => n + 1);
        return;
      } catch {
        // Fall through to diagnostic frame overlay
      }
    }

    // Fallback visualization for raw H.264 Annex-B NAL units or synthetic demo payloads
    const css = getComputedStyle(document.documentElement);
    const w = canvas.width || 960;
    const h = canvas.height || 540;
    ctx.fillStyle = css.getPropertyValue('--color-canvas').trim();
    ctx.fillRect(0, 0, w, h);
    ctx.strokeStyle = css.getPropertyValue('--color-accent').trim();
    ctx.lineWidth = 2;
    ctx.strokeRect(20, 20, w - 40, h - 40);
    ctx.fillStyle = css.getPropertyValue('--color-on-canvas').trim();
    ctx.font = '600 18px Inter, system-ui, sans-serif';
    ctx.fillText(`StageDesk RD Frame #${seq} (${isKey ? 'video_key' : 'video_delta'})`, 44, 72);
    ctx.fillStyle = css.getPropertyValue('--color-on-canvas-muted').trim();
    ctx.font = '13px monospace';
    ctx.fillText(`Payload: ${payload.byteLength} bytes · Magic: RD (0x52 0x44)`, 44, 104);
    ctx.fillText(`Click or type inside this canvas to send clean-room wire input frames`, 44, 130);
    setFramesDecoded((n) => n + 1);
  }, []);

  const disconnect = useCallback(() => {
    if (loopbackTimerRef.current) {
      clearInterval(loopbackTimerRef.current);
      loopbackTimerRef.current = null;
    }
    if (pingTimerRef.current) {
      clearInterval(pingTimerRef.current);
      pingTimerRef.current = null;
    }
    if (wsRef.current) {
      wsRef.current.close();
      wsRef.current = null;
    }
    aesKeyRef.current = null;
    setE2eeActive(false);
    setConnState('disconnected');
    setSessionId(null);
    pushLog('Disconnected from stream');
  }, [pushLog]);

  useEffect(() => {
    return () => {
      if (loopbackTimerRef.current) clearInterval(loopbackTimerRef.current);
      if (pingTimerRef.current) clearInterval(pingTimerRef.current);
      wsRef.current?.close();
    };
  }, []);

  const sendJsonFrame = useCallback(
    (frame: object) => {
      const ws = wsRef.current;
      if (ws && ws.readyState === WebSocket.OPEN) {
        ws.send(JSON.stringify(frame));
      }
    },
    [],
  );

  const sendInputEvent = useCallback(
    (event: InputEventPayload) => {
      inputSeqRef.current += 1;
      const packet = { type: 'input', seq: inputSeqRef.current, event };
      sendJsonFrame(packet);
      if (event.kind !== 'mouse_move' || inputSeqRef.current % 15 === 0) {
        pushLog(`TX input #${packet.seq}: ${event.kind}`);
      }
    },
    [pushLog, sendJsonFrame],
  );

  const sendControlAction = useCallback(
    (action: ControlActionFrame['action'], extra: Record<string, unknown> = {}) => {
      const packet: ControlActionFrame = { type: 'control', action, ...extra };
      sendJsonFrame(packet);
      pushLog(`TX control: ${action}`);
    },
    [pushLog, sendJsonFrame],
  );

  const handleConnect = async () => {
    disconnect();
    setErrorMsg(null);
    setConnState('connecting');

    const eph = await generateEphemeralX25519();
    const resDims =
      resolution === '4K'
        ? { w: 3840, h: 2160 }
        : resolution === '1440p'
          ? { w: 2560, h: 1440 }
          : { w: 1920, h: 1080 };

    // Browsers cannot attach custom X-Peer-Ticket headers directly to WebSocket(),
    // so we append ?peer_ticket=... for browser preview while native Android sends X-Peer-Ticket.
    const urlObj = new URL(wsUrl);
    if (peerTicket.trim()) {
      urlObj.searchParams.set('peer_ticket', peerTicket.trim());
    }

    try {
      const ws = new WebSocket(urlObj.toString());
      ws.binaryType = 'arraybuffer';
      wsRef.current = ws;

      ws.onopen = () => {
        const hello: HelloControlFrame = {
          type: 'hello',
          protocol_version: 1,
          client_ephemeral_pub_b64: eph.publicKeyB64,
          device_id: 'web-preview-client',
          capabilities: {
            codecs: ['mjpeg', 'h264'],
            max_w: resDims.w,
            max_h: resDims.h,
            max_fps: fpsCap,
          },
        };
        ws.send(JSON.stringify(hello));
        pushLog(`WS open -> TX hello (X25519 ${eph.supported ? 'active' : 'dev-fallback'})`);

        pingTimerRef.current = setInterval(() => {
          if (ws.readyState === WebSocket.OPEN) {
            ws.send(JSON.stringify({ type: 'ping', ts_ms: Date.now() }));
          }
        }, 4000);
      };

      ws.onmessage = async (ev) => {
        if (typeof ev.data === 'string') {
          try {
            const msg = JSON.parse(ev.data) as { type?: string; ts_ms?: number };
            if (msg.type === 'welcome') {
              const w = msg as WelcomeControlFrame;
              setSessionId(w.session_id);
              setNegotiatedLabel(
                `${w.negotiated.codec.toUpperCase()} ${w.negotiated.w}×${w.negotiated.h} @ ${w.negotiated.fps} FPS`,
              );
              if (Array.isArray(w.displays) && w.displays.length > 0) {
                setDisplays(
                  w.displays.map((d: DisplayDescriptor, idx: number) => ({
                    id: String(d.id ?? idx),
                    label: d.label ?? `Display ${idx + 1}`,
                    resolution: `${d.w ?? d.width ?? 1920}×${d.h ?? d.height ?? 1080}`,
                    refreshHz: d.refresh_hz ?? 60,
                    isVirtual: Boolean(d.is_virtual),
                  })),
                );
              }
              if (eph.privateKey && w.host_ephemeral_pub_b64) {
                try {
                  aesKeyRef.current = await deriveAes256GcmKeyFromX25519(
                    eph.privateKey,
                    w.host_ephemeral_pub_b64,
                  );
                  setE2eeActive(true);
                  pushLog(`RX welcome (${w.session_id}) · AES-256-GCM derived`);
                } catch {
                  setE2eeActive(false);
                  pushLog(`RX welcome (${w.session_id}) · unencrypted dev fallback`);
                }
              } else {
                pushLog(`RX welcome (${w.session_id}) · unencrypted dev fallback`);
              }
              setConnState('connected');
            } else if (msg.type === 'pong' && typeof msg.ts_ms === 'number') {
              setRttMs(Math.max(1, Date.now() - msg.ts_ms));
            }
          } catch {
            pushLog('RX malformed JSON control frame');
          }
          return;
        }

        if (ev.data instanceof ArrayBuffer) {
          try {
            let frame = decodeRdFrame(new Uint8Array(ev.data));
            if (frame.frameType === FrameType.E2EE_WRAPPED) {
              if (!aesKeyRef.current) {
                pushLog('RX E2EE frame before key derivation');
                return;
              }
              frame = await unwrapE2eeRdFrame(frame, aesKeyRef.current);
            }
            if (frame.frameType === FrameType.VIDEO_KEY || frame.frameType === FrameType.VIDEO_DELTA) {
              await renderVideoPayload(
                frame.payload,
                frame.seq,
                frame.frameType === FrameType.VIDEO_KEY,
              );
            }
          } catch (err) {
            pushLog(`Binary RD decode error: ${(err as Error).message}`);
          }
        }
      };

      ws.onerror = () => {
        setErrorMsg(
          'Could not open WebSocket to host. Start the Windows Rust host or use Local Loopback Demo.',
        );
        setConnState('error');
      };

      ws.onclose = () => {
        setConnState((prev) => (prev === 'error' ? 'error' : 'disconnected'));
      };
    } catch (err) {
      setErrorMsg((err as Error).message);
      setConnState('error');
    }
  };

  /** Runs a genuine RD binary + AES-256-GCM encode -> decode loopback in-browser for QA. */
  const handleStartLoopback = async () => {
    disconnect();
    setErrorMsg(null);
    setConnState('loopback');
    setSessionId('loopback-local-slice');
    setNegotiatedLabel('MJPEG 960×540 @ 10 FPS (Loopback E2EE)');
    setDisplays([
      { id: '0', label: 'Primary Monitor 1', resolution: '2560×1440', refreshHz: 144 },
      { id: '1', label: 'Virtual Extended Display', resolution: '2560×1600', refreshHz: 60, isVirtual: true },
    ]);

    const rawKey = new Uint8Array(32);
    crypto.getRandomValues(rawKey);
    const aesKey = await crypto.subtle.importKey('raw', rawKey, { name: 'AES-GCM' }, false, [
      'encrypt',
      'decrypt',
    ]);
    aesKeyRef.current = aesKey;
    setE2eeActive(true);
    pushLog('Loopback started: encoding & decrypting real 16-byte RD + AES-256-GCM frames');

    const offscreen = document.createElement('canvas');
    offscreen.width = 960;
    offscreen.height = 540;
    const octx = offscreen.getContext('2d');
    let seq = 0;

    const tick = async () => {
      if (!octx) return;
      seq += 1;
      const css = getComputedStyle(document.documentElement);
      octx.fillStyle = css.getPropertyValue('--color-canvas').trim();
      octx.fillRect(0, 0, 960, 540);
      octx.fillStyle = css.getPropertyValue('--color-canvas-surface').trim();
      octx.fillRect(36, 36, 888, 468);
      octx.fillStyle = css.getPropertyValue('--color-accent').trim();
      octx.fillRect(36, 36, 888, 44);
      octx.fillStyle = css.getPropertyValue('--color-on-canvas').trim();
      octx.font = '600 16px Inter, system-ui, sans-serif';
      octx.fillText('StageDesk Clean-Room Loopback Desktop · Display ' + activeDisplayId, 52, 64);

      const pulseX = 120 + ((seq * 24) % 700);
      octx.fillStyle = css.getPropertyValue('--color-success').trim();
      octx.fillRect(pulseX, 150, 140, 80);
      octx.fillStyle = css.getPropertyValue('--color-on-canvas').trim();
      octx.font = '600 14px monospace';
      octx.fillText(`RD seq=${seq}`, pulseX + 18, 195);
      octx.fillStyle = css.getPropertyValue('--color-on-canvas-muted').trim();
      octx.fillText(`Privacy Curtain: ${privacyOn ? 'ENABLED' : 'OFF'} · Audio: ${audioOn ? 'ON' : 'MUTED'}`, 52, 468);

      const blob = await new Promise<Blob | null>((resolve) =>
        offscreen.toBlob(resolve, 'image/jpeg', 0.8),
      );
      if (!blob) return;
      const jpegBytes = new Uint8Array(await blob.arrayBuffer());

      const wrappedBytes = await wrapE2eeRdFrame(
        {
          frameType: FrameType.VIDEO_KEY,
          flags: 0,
          seq,
          tsMs: Date.now(),
          payload: jpegBytes,
        },
        aesKey,
        seq,
      );

      // Decode through the exact same receiver path
      const outer = decodeRdFrame(wrappedBytes);
      const inner = await unwrapE2eeRdFrame(outer, aesKey);
      await renderVideoPayload(inner.payload, inner.seq, true);
      setRttMs(2);
    };

    await tick();
    loopbackTimerRef.current = setInterval(tick, 180);
  };

  const handleCanvasPointer = (
    e: React.PointerEvent<HTMLCanvasElement>,
    action: 'move' | 'down' | 'up',
  ) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const x = Math.round(((e.clientX - rect.left) / rect.width) * 10000) / 10000;
    const y = Math.round(((e.clientY - rect.top) / rect.height) * 10000) / 10000;

    if (e.pointerType === 'pen') {
      sendInputEvent({
        kind: 'stylus',
        x,
        y,
        pressure: e.pressure,
        tilt_x: e.tiltX,
        tilt_y: e.tiltY,
      });
      return;
    }

    if (action === 'move') {
      sendInputEvent({ kind: 'mouse_move', x, y });
    } else {
      const btn = e.button === 2 ? 'right' : e.button === 1 ? 'middle' : 'left';
      sendInputEvent({ kind: 'mouse_btn', button: btn, down: action === 'down', x, y });
    }
  };

  const isLive = connState === 'connected' || connState === 'loopback';

  return (
    <div className="mx-auto max-w-container px-4 py-8 sm:px-6 space-y-6">
      <header className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between border-b border-border pb-5">
        <div>
          <div className="flex flex-wrap items-center gap-2">
            <h1 className="text-2xl font-bold tracking-tight text-text">
              Live Stream Preview Viewer
            </h1>
            <StatusBadge
              variant={
                connState === 'connected'
                  ? 'online-lan'
                  : connState === 'loopback'
                    ? 'online-relay'
                    : connState === 'error'
                      ? 'error'
                      : 'offline'
              }
              label={
                connState === 'connected'
                  ? 'Host Connected'
                  : connState === 'loopback'
                    ? 'E2EE Loopback'
                    : connState === 'connecting'
                      ? 'Handshaking…'
                      : connState === 'error'
                        ? 'Connection Error'
                        : 'Disconnected'
              }
            />
            {e2eeActive && (
              <span className="inline-flex items-center gap-1 rounded-pill bg-success-subtle px-2.5 py-0.5 text-xs font-semibold text-success">
                <ShieldCheck className="h-3.5 w-3.5" aria-hidden="true" />
                AES-256-GCM
              </span>
            )}
          </div>
          <p className="mt-1 text-sm text-text-muted">
            Speaks <code className="font-mono text-xs">WS /local/v1/stream</code> with 16-byte{' '}
            <code className="font-mono text-xs">RD</code> binary media frames and JSON{' '}
            <code className="font-mono text-xs">hello/welcome/input/control</code> handshakes.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {!isLive ? (
            <>
              <Button variant="primary" size="sm" onClick={handleConnect}>
                <PlugZap className="h-4 w-4 inline mr-1" aria-hidden="true" />
                Connect Host
              </Button>
              <Button variant="secondary" size="sm" onClick={handleStartLoopback}>
                <Play className="h-4 w-4 inline mr-1" aria-hidden="true" />
                Local E2EE Loopback
              </Button>
            </>
          ) : (
            <Button variant="danger" size="sm" onClick={disconnect}>
              <Square className="h-4 w-4 inline mr-1" aria-hidden="true" />
              Disconnect
            </Button>
          )}
        </div>
      </header>

      {/* Connection Bar */}
      <section className="grid gap-3 rounded-lg border border-border bg-surface p-4 sm:grid-cols-12">
        <div className="sm:col-span-7">
          <label htmlFor="stream-ws-url" className="block text-xs font-semibold text-text">
            Host WebSocket URL (<code className="font-mono">/local/v1/stream</code>)
          </label>
          <input
            id="stream-ws-url"
            type="text"
            value={wsUrl}
            onChange={(e) => setWsUrl(e.target.value)}
            className="mt-1 h-9 w-full rounded-md border border-border-input bg-bg px-3 font-mono text-xs text-text"
          />
        </div>
        <div className="sm:col-span-5">
          <label htmlFor="stream-peer-ticket" className="block text-xs font-semibold text-text">
            Peer Ticket (<code className="font-mono">X-Peer-Ticket</code>)
          </label>
          <input
            id="stream-peer-ticket"
            type="text"
            value={peerTicket}
            onChange={(e) => setPeerTicket(e.target.value)}
            className="mt-1 h-9 w-full rounded-md border border-border-input bg-bg px-3 font-mono text-xs text-text"
          />
        </div>
      </section>

      {errorMsg && (
        <div
          role="alert"
          className="rounded-md border border-danger/30 bg-danger-subtle px-4 py-3 text-sm text-danger"
        >
          {errorMsg}
        </div>
      )}

      {/* Main Viewport + Floating Control Bar */}
      <section className="relative overflow-hidden rounded-lg border border-border bg-canvas shadow-floating">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-on-canvas/10 bg-canvas-surface px-4 py-2 text-xs text-on-canvas-muted">
          <div className="flex items-center gap-3 font-mono">
            <Radio className="h-3.5 w-3.5 text-accent" aria-hidden="true" />
            <span>Session: {sessionId ?? 'none'}</span>
            <span>·</span>
            <span>{negotiatedLabel}</span>
          </div>
          <div className="flex items-center gap-3 font-mono">
            <span>Frames: {framesDecoded}</span>
            <span>·</span>
            <span>RTT: {rttMs !== null ? `${rttMs} ms` : '—'}</span>
          </div>
        </div>

        <div className="relative flex min-h-[380px] items-center justify-center p-2">
          <canvas
            ref={canvasRef}
            width={960}
            height={540}
            tabIndex={0}
            aria-label="Remote Windows desktop stream surface"
            onContextMenu={(e) => e.preventDefault()}
            onPointerMove={(e) => isLive && handleCanvasPointer(e, 'move')}
            onPointerDown={(e) => isLive && handleCanvasPointer(e, 'down')}
            onPointerUp={(e) => isLive && handleCanvasPointer(e, 'up')}
            onWheel={(e) =>
              isLive && sendInputEvent({ kind: 'wheel', dx: e.deltaX, dy: e.deltaY })
            }
            onKeyDown={(e) => isLive && sendInputEvent({ kind: 'key', code: e.code, down: true })}
            onKeyUp={(e) => isLive && sendInputEvent({ kind: 'key', code: e.code, down: false })}
            className="max-h-[540px] w-full rounded-md bg-canvas object-contain focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
          />

          <div className="absolute bottom-4 left-1/2 -translate-x-1/2">
            <FloatingControlBar
              variant={barExpanded ? 'expanded-bar' : 'collapsed-pill'}
              disabled={!isLive}
              pinnedKeyboardOpen={pinnedKbOpen}
              privacyCurtainOn={privacyOn}
              audioOn={audioOn}
              onToggleExpand={() => setBarExpanded((v) => !v)}
              onToggleKeyboard={() => setPinnedKbOpen((v) => !v)}
              onTogglePrivacy={() => {
                const next = !privacyOn;
                setPrivacyOn(next);
                sendControlAction('toggle_privacy', { enabled: next });
              }}
              onToggleAudio={() => {
                const next = !audioOn;
                setAudioOn(next);
                sendControlAction('toggle_audio', { enabled: next });
              }}
              onSwitchMonitor={() => {
                const nextIdx = (displays.findIndex((d) => d.id === activeDisplayId) + 1) % displays.length;
                const nextId = displays[nextIdx]?.id ?? '0';
                setActiveDisplayId(nextId);
                sendControlAction('switch_monitor', { display_id: nextId });
              }}
              onRequestIdr={() => sendControlAction('request_idr')}
              onOpenQuality={() => setQualityOpen((v) => !v)}
            />
          </div>
        </div>

        {/* Pinned Keyboard Shortcut Bar (F02: no viewport jump) */}
        {pinnedKbOpen && (
          <div className="flex flex-wrap items-center gap-2 border-t border-on-canvas/15 bg-canvas-surface px-4 py-2.5">
            {['Escape', 'Tab', 'ControlLeft', 'AltLeft', 'MetaLeft', 'KeyC', 'KeyV'].map((code) => (
              <button
                key={code}
                type="button"
                onClick={() => {
                  sendInputEvent({ kind: 'key', code, down: true });
                  sendInputEvent({ kind: 'key', code, down: false });
                }}
                className="rounded-sm border border-on-canvas/20 bg-canvas px-2.5 py-1 font-mono text-xs text-on-canvas hover:bg-accent hover:text-on-accent"
              >
                {code.replace('Left', '').replace('Key', '')}
              </button>
            ))}
          </div>
        )}
      </section>

      {/* Quality & Monitor Switcher Drawer */}
      <section className="grid gap-5 lg:grid-cols-2">
        <div className="space-y-4">
          <MonitorLayoutGrid
            variant="with-virtual"
            monitors={displays}
            activeId={activeDisplayId}
            onSelect={(id) => {
              setActiveDisplayId(id);
              sendControlAction('switch_monitor', { display_id: id });
            }}
          />

          {qualityOpen && (
            <div className="space-y-3">
              <QualitySliderGroup
                variant="resolution-fps"
                resolution={resolution}
                fps={fpsCap}
                onResolutionChange={setResolution}
                onFpsChange={setFpsCap}
              />
              <QualitySliderGroup
                variant="bitrate"
                bitrateMbps={bitrateMbps}
                onBitrateChange={setBitrateMbps}
              />
            </div>
          )}
        </div>

        {/* Wire Protocol Frame Log */}
        <div className="rounded-lg border border-border bg-surface p-4">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2 text-xs font-semibold text-text">
              <Terminal className="h-4 w-4 text-accent" aria-hidden="true" />
              <span>Wire Protocol Trace</span>
            </div>
            <button
              type="button"
              onClick={() => setEventLog([])}
              className="text-xs font-medium text-text-muted hover:text-text"
            >
              Clear
            </button>
          </div>
          <div className="mt-3 h-44 overflow-y-auto rounded-md bg-canvas p-3 font-mono text-xs text-on-canvas space-y-1">
            {eventLog.length === 0 ? (
              <p className="text-on-canvas-muted">
                Ready. Click &quot;Connect Host&quot; or &quot;Local E2EE Loopback&quot; to stream.
              </p>
            ) : (
              eventLog.map((line, i) => <div key={i}>{line}</div>)
            )}
          </div>
        </div>
      </section>
    </div>
  );
}
