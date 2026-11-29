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
  RD_FLAG_CHROMA_444,
  unwrapE2eeRdFrame,
  wrapE2eeRdFrame,
  type ControlActionFrame,
  type DisplayDescriptor,
  type HelloControlFrame,
  type InputControlFrame,
  type InputEventPayload,
  type WelcomeControlFrame,
} from '@/lib/wire-protocol';

type ConnectionState = 'disconnected' | 'connecting' | 'connected' | 'loopback' | 'error';

export default function PreviewStreamPage() {
  const [hydrated, setHydrated] = useState(false);
  const [wsUrl, setWsUrl] = useState('ws://127.0.0.1:19420/local/v1/stream');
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
  const [fps, setFps] = useState<number | null>(null);
  const [textSharp, setTextSharp] = useState(false);
  const [hostChroma444, setHostChroma444] = useState(false);
  const [imeText, setImeText] = useState('');
  const [receivedText, setReceivedText] = useState('');
  const [inputStatus, setInputStatus] = useState('');
  const [displays, setDisplays] = useState<MonitorTile[]>([
    { id: '0', label: 'Primary Monitor', resolution: '1920×1080', refreshHz: 60 },
  ]);
  const [activeDisplayId, setActiveDisplayId] = useState('0');
  const [eventLog, setEventLog] = useState<string[]>([]);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const wsRef = useRef<WebSocket | null>(null);
  const streamGenerationRef = useRef(0);
  const inputSeqRef = useRef(0);
  const renderedFramesRef = useRef(0);
  const composingRef = useRef(false);
  const loopbackTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const loopbackSettingsRef = useRef({ textSharp, activeDisplayId, privacyOn, audioOn });

  useEffect(() => {
    setHydrated(true);
  }, []);

  useEffect(() => {
    loopbackSettingsRef.current = { textSharp, activeDisplayId, privacyOn, audioOn };
  }, [textSharp, activeDisplayId, privacyOn, audioOn]);

  const isLive = connState === 'connected' || connState === 'loopback';

  useEffect(() => {
    if (!isLive) return;
    let lastSample = performance.now();
    let lastCount = renderedFramesRef.current;
    const timer = setInterval(() => {
      const now = performance.now();
      const count = renderedFramesRef.current;
      setFps(Math.round(((count - lastCount) * 1000) / (now - lastSample)));
      lastSample = now;
      lastCount = count;
    }, 1000);
    return () => clearInterval(timer);
  }, [isLive]);

  const pushLog = useCallback((entry: string) => {
    setEventLog((prev) => [`[${new Date().toLocaleTimeString()}] ${entry}`, ...prev].slice(0, 14));
  }, []);

  const renderVideoPayload = useCallback(async (
    payload: Uint8Array,
    seq: number,
    isKey: boolean,
    generation: number,
  ) => {
    const canvas = canvasRef.current;
    if (!canvas || generation !== streamGenerationRef.current) return;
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
        if (generation !== streamGenerationRef.current) {
          bitmap.close();
          return;
        }
        if (canvas.width !== bitmap.width) canvas.width = bitmap.width;
        if (canvas.height !== bitmap.height) canvas.height = bitmap.height;
        ctx.drawImage(bitmap, 0, 0);
        bitmap.close();
        renderedFramesRef.current += 1;
        setFramesDecoded((n) => n + 1);
        return;
      } catch {
        // Fall through to diagnostic frame overlay
      }
    }

    // Fallback visualization for raw H.264 Annex-B NAL units or synthetic demo payloads
    if (generation !== streamGenerationRef.current) return;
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
    ctx.fillText(`TetherPane RD Frame #${seq} (${isKey ? 'video_key' : 'video_delta'})`, 44, 72);
    ctx.fillStyle = css.getPropertyValue('--color-on-canvas-muted').trim();
    ctx.font = '13px monospace';
    ctx.fillText(`Payload: ${payload.byteLength} bytes · Magic: RD (0x52 0x44)`, 44, 104);
    ctx.fillText(`Click or type inside this canvas to send clean-room wire input frames`, 44, 130);
    setFramesDecoded((n) => n + 1);
  }, []);

  const disconnect = useCallback(() => {
    streamGenerationRef.current += 1;
    if (loopbackTimerRef.current) {
      clearTimeout(loopbackTimerRef.current);
      loopbackTimerRef.current = null;
    }
    if (wsRef.current) {
      wsRef.current.close();
      wsRef.current = null;
    }
    renderedFramesRef.current = 0;
    inputSeqRef.current = 0;
    setFramesDecoded(0);
    setFps(null);
    setRttMs(null);
    setHostChroma444(false);
    setE2eeActive(false);
    setConnState('disconnected');
    setSessionId(null);
    setNegotiatedLabel('—');
    setReceivedText('');
    setInputStatus('');
    pushLog('Disconnected from stream');
  }, [pushLog]);

  useEffect(() => {
    return () => {
      streamGenerationRef.current += 1;
      if (loopbackTimerRef.current) clearTimeout(loopbackTimerRef.current);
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
      const ws = wsRef.current;
      const loopback = connState === 'loopback';
      if (!isLive || (!loopback && ws?.readyState !== WebSocket.OPEN)) return false;

      inputSeqRef.current += 1;
      const packet: InputControlFrame = { type: 'input', seq: inputSeqRef.current, event };
      const json = JSON.stringify(packet);
      if (loopback) {
        const bytes = new TextEncoder().encode(json);
        const received = JSON.parse(new TextDecoder().decode(bytes)) as InputControlFrame;
        if (received.event.kind === 'text') {
          setReceivedText(received.event.text);
          pushLog(`Loopback RX input #${received.seq}: text (${bytes.byteLength} UTF-8 frame bytes)`);
        }
      } else {
        ws?.send(json);
      }
      if (event.kind !== 'mouse_move' || inputSeqRef.current % 15 === 0) {
        pushLog(`TX input #${packet.seq}: ${event.kind}`);
      }
      return true;
    },
    [connState, isLive, pushLog],
  );

  const sendControlAction = useCallback(
    (action: ControlActionFrame['action'], extra: Record<string, unknown> = {}) => {
      const packet: ControlActionFrame = { type: 'control', action, ...extra };
      sendJsonFrame(packet);
      pushLog(`TX control: ${action}`);
    },
    [pushLog, sendJsonFrame],
  );

  const handleConnect = async (preferTextSharp: boolean) => {
    disconnect();
    const generation = streamGenerationRef.current;
    setErrorMsg(null);
    setConnState('connecting');

    const resDims =
      resolution === '4K'
        ? { w: 3840, h: 2160 }
        : resolution === '1440p'
          ? { w: 2560, h: 1440 }
          : { w: 1920, h: 1080 };

    try {
      const eph = await generateEphemeralX25519();
      if (generation !== streamGenerationRef.current) return;
      if (!eph.privateKey) throw new Error('The host preview requires browser support for WebCrypto X25519.');
      const privateKey = eph.privateKey;
      // Browsers use the host's ticket query option because WebSocket cannot set custom headers.
      const urlObj = new URL(wsUrl);
      if (peerTicket.trim()) urlObj.searchParams.set('ticket', peerTicket.trim());

      const ws = new WebSocket(urlObj.toString());
      ws.binaryType = 'arraybuffer';
      wsRef.current = ws;
      let hostKey: Promise<CryptoKey> | undefined;
      let pingTimer: ReturnType<typeof setInterval> | undefined;

      ws.onopen = () => {
        if (wsRef.current !== ws) return;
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
            chroma_444: preferTextSharp,
          },
        };
        ws.send(JSON.stringify(hello));
        pushLog('WS open → TX hello (X25519)');
      };

      const ping = () => {
        if (ws.readyState === WebSocket.OPEN) {
          ws.send(JSON.stringify({ type: 'ping', ts_ms: Date.now() }));
        }
      };

      ws.onmessage = async (ev) => {
        if (wsRef.current !== ws) return;
        if (typeof ev.data === 'string') {
          try {
            const msg = JSON.parse(ev.data) as { type?: string; ts_ms?: number; code?: string; message?: string };
            if (msg.type === 'welcome') {
              const w = msg as WelcomeControlFrame;
              if (hostKey) return;
              hostKey = deriveAes256GcmKeyFromX25519(privateKey, w.host_ephemeral_pub_b64, w.session_id);
              await hostKey;
              if (wsRef.current !== ws) return;
              setSessionId(w.session_id);
              setHostChroma444(Boolean(w.negotiated.chroma_444));
              setNegotiatedLabel(
                `${w.negotiated.codec.toUpperCase()} ${w.negotiated.w}×${w.negotiated.h} @ ${w.negotiated.fps} FPS`,
              );
              if (Array.isArray(w.displays) && w.displays.length > 0) {
                setDisplays(
                  w.displays.map((d: DisplayDescriptor, idx: number) => ({
                    id: String(d.id ?? idx),
                    label: d.name ?? d.label ?? `Display ${idx + 1}`,
                    resolution: `${d.w ?? d.width ?? 1920}×${d.h ?? d.height ?? 1080}`,
                    refreshHz: d.refresh_hz ?? 60,
                    isVirtual: Boolean(d.is_virtual),
                  })),
                );
              }
              setE2eeActive(true);
              pushLog(`RX welcome (${w.session_id}) · AES-256-GCM key derived`);
              setConnState('connected');
              ping();
              pingTimer = setInterval(ping, 1000);
            } else if (msg.type === 'pong' && typeof msg.ts_ms === 'number') {
              setRttMs(Math.max(0, Date.now() - msg.ts_ms));
            } else if (msg.type === 'error') {
              const message = msg.message ?? 'The host rejected the request.';
              pushLog(`RX host error: ${msg.code ?? 'unknown'}`);
              if (msg.code === 'input_rejected') setInputStatus(message);
              else setErrorMsg(message);
            }
          } catch {
            if (wsRef.current !== ws) return;
            setErrorMsg('Could not process the host handshake.');
            setConnState('error');
            ws.close();
          }
          return;
        }

        if (ev.data instanceof ArrayBuffer) {
          try {
            let frame = decodeRdFrame(new Uint8Array(ev.data));
            if (frame.frameType === FrameType.E2EE_WRAPPED) {
              if (!hostKey) {
                pushLog('RX E2EE frame before key derivation');
                return;
              }
              frame = await unwrapE2eeRdFrame(frame, await hostKey);
            }
            if (frame.frameType === FrameType.VIDEO_KEY || frame.frameType === FrameType.VIDEO_DELTA) {
              await renderVideoPayload(
                frame.payload,
                frame.seq,
                frame.frameType === FrameType.VIDEO_KEY,
                generation,
              );
            }
          } catch (err) {
            if (wsRef.current === ws) pushLog(`Binary RD decode error: ${(err as Error).message}`);
          }
        }
      };

      ws.onerror = () => {
        if (wsRef.current !== ws) return;
        setErrorMsg(
          'Could not open WebSocket to host. Start the Windows Rust host or use Local Loopback Demo.',
        );
        setConnState('error');
      };

      ws.onclose = () => {
        clearInterval(pingTimer);
        if (wsRef.current !== ws) return;
        streamGenerationRef.current += 1;
        wsRef.current = null;
        setE2eeActive(false);
        setHostChroma444(false);
        setFps(null);
        setRttMs(null);
        setSessionId(null);
        setNegotiatedLabel('—');
        setConnState((prev) => (prev === 'error' ? 'error' : 'disconnected'));
      };
    } catch (err) {
      if (generation !== streamGenerationRef.current) return;
      setErrorMsg((err as Error).message);
      setConnState('error');
    }
  };

  /** Runs a genuine RD binary + AES-256-GCM encode -> decode loopback in-browser for QA. */
  const handleStartLoopback = async () => {
    disconnect();
    const generation = streamGenerationRef.current;
    setErrorMsg(null);
    setConnState('connecting');
    let aesKey: CryptoKey;
    try {
      aesKey = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
    } catch {
      if (generation !== streamGenerationRef.current) return;
      setErrorMsg('The encrypted loopback requires WebCrypto in a secure browser context.');
      setConnState('error');
      return;
    }
    if (generation !== streamGenerationRef.current) return;
    setConnState('loopback');
    setSessionId('local-loopback');
    setNegotiatedLabel('960×540 · Local loopback');
    setDisplays([
      { id: '0', label: 'Primary Monitor 1', resolution: '2560×1440', refreshHz: 144 },
      { id: '1', label: 'Virtual Extended Display', resolution: '2560×1600', refreshHz: 60, isVirtual: true },
    ]);
    setE2eeActive(true);
    pushLog('Loopback started: encoding & decrypting real 16-byte RD + AES-256-GCM frames');

    const offscreen = document.createElement('canvas');
    offscreen.width = 960;
    offscreen.height = 540;
    const octx = offscreen.getContext('2d');
    let seq = 0;

    const tick = async () => {
      if (!octx || generation !== streamGenerationRef.current) return;
      const startedAt = performance.now();
      const settings = loopbackSettingsRef.current;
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
      octx.fillText(`TetherPane Loopback Desktop · Display ${settings.activeDisplayId}`, 52, 64);

      const pulseX = 120 + ((seq * 24) % 700);
      octx.fillStyle = css.getPropertyValue('--color-success').trim();
      octx.fillRect(pulseX, 150, 140, 80);
      octx.fillStyle = css.getPropertyValue('--color-on-canvas').trim();
      octx.font = '600 14px monospace';
      octx.fillText(`RD seq=${seq}`, pulseX + 18, 195);
      octx.fillStyle = css.getPropertyValue('--color-on-canvas-muted').trim();
      octx.fillText(`Privacy Curtain: ${settings.privacyOn ? 'ENABLED' : 'OFF'} · Audio: ${settings.audioOn ? 'ON' : 'MUTED'}`, 52, 468);

      const blob = await new Promise<Blob | null>((resolve) =>
        offscreen.toBlob(resolve, settings.textSharp ? 'image/png' : 'image/jpeg', 0.8),
      );
      if (!blob) throw new Error('Could not encode the loopback image.');
      const imageBytes = new Uint8Array(await blob.arrayBuffer());

      const wrappedBytes = await wrapE2eeRdFrame(
        {
          frameType: FrameType.VIDEO_KEY,
          flags: settings.textSharp ? RD_FLAG_CHROMA_444 : 0,
          seq,
          tsMs: Date.now(),
          payload: imageBytes,
        },
        aesKey,
        seq,
      );

      // Decode through the exact same receiver path
      const outer = decodeRdFrame(wrappedBytes);
      const inner = await unwrapE2eeRdFrame(outer, aesKey);
      await renderVideoPayload(inner.payload, inner.seq, true, generation);
      if (generation !== streamGenerationRef.current) return;
      setRttMs(Math.round(performance.now() - startedAt));
      loopbackTimerRef.current = setTimeout(runTick, 100);
    };

    const runTick = () => {
      void tick().catch(() => {
        if (generation !== streamGenerationRef.current) return;
        disconnect();
        setErrorMsg('The encrypted loopback could not render a frame.');
        setConnState('error');
      });
    };
    runTick();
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
      sendInputEvent({ kind: 'mouse_btn', button: btn, pressed: action === 'down', x, y });
    }
  };

  const sharpActive = connState === 'loopback' ? textSharp : hostChroma444;
  const streamMode = sharpActive
    ? connState === 'loopback' ? 'Text-Sharp 4:4:4 (RGB/PNG)' : 'Text-Sharp 4:4:4'
    : connState === 'connected' && textSharp ? 'Standard (4:4:4 unavailable)' : 'Standard';

  return (
    <div className="mx-auto max-w-container px-4 py-8 sm:px-6 space-y-6" data-hydrated={hydrated ? 'true' : 'false'}>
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
          {!isLive && connState !== 'connecting' ? (
            <>
              <Button
                variant="primary"
                size="sm"
                disabled={!hydrated}
                onClick={() => void handleConnect(textSharp)}
              >
                <PlugZap className="h-4 w-4 inline mr-1" aria-hidden="true" />
                Connect Host
              </Button>
              <Button variant="secondary" size="sm" disabled={!hydrated} onClick={handleStartLoopback}>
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
          <span className="font-mono">Media frames: {framesDecoded}</span>
        </div>

        <div className="relative flex min-h-[380px] items-center justify-center px-2 pb-24 pt-24 sm:pb-16 sm:pt-16">
          <div className="absolute inset-x-3 top-3 z-10 flex flex-wrap items-center justify-between gap-2">
            <div
              aria-label="Stream performance"
              className="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-pill bg-canvas-surface px-3 py-2 font-mono text-xs text-on-canvas shadow-card"
            >
              <span title={connState === 'loopback' ? 'Local encode, encrypt, decrypt, and render' : 'Host ping round-trip'}>
                {rttMs ?? '—'} ms {connState === 'loopback' ? 'local' : 'RTT'}
              </span>
              <span title="Successfully rendered image frames per second">{fps ?? '—'} FPS</span>
              <span role="status" className="text-on-canvas-muted">{streamMode}</span>
            </div>
            <button
              type="button"
              aria-pressed={textSharp}
              disabled={!hydrated || connState === 'connecting'}
              onClick={() => {
                const next = !textSharp;
                setTextSharp(next);
                if (connState === 'connected') void handleConnect(next);
              }}
              className={`min-h-10 rounded-pill border border-on-canvas-muted px-3 text-xs font-semibold shadow-card disabled:opacity-50 ${textSharp ? 'bg-accent text-on-accent' : 'bg-canvas-surface text-on-canvas'}`}
            >
              Text-Sharp 4:4:4
            </button>
          </div>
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
            onKeyDown={(e) => isLive && !e.nativeEvent.isComposing && sendInputEvent({ kind: 'key', code: e.code, pressed: true })}
            onKeyUp={(e) => isLive && !e.nativeEvent.isComposing && sendInputEvent({ kind: 'key', code: e.code, pressed: false })}
            className="max-h-[540px] w-full rounded-md bg-canvas object-contain focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
          />

          <div className="absolute inset-x-3 bottom-4 flex justify-center">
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
                  sendInputEvent({ kind: 'key', code, pressed: true });
                  sendInputEvent({ kind: 'key', code, pressed: false });
                }}
                className="rounded-sm border border-on-canvas/20 bg-canvas px-2.5 py-1 font-mono text-xs text-on-canvas hover:bg-accent hover:text-on-accent"
              >
                {code.replace('Left', '').replace('Key', '')}
              </button>
            ))}
          </div>
        )}
      </section>

      <form
        aria-label="UTF-8 text input"
        className="space-y-3 rounded-lg border border-border bg-surface p-4"
        onSubmit={(e) => {
          e.preventDefault();
          if (composingRef.current || !imeText) return;
          if (sendInputEvent({ kind: 'text', text: imeText })) {
            setImeText('');
            setInputStatus(connState === 'loopback' ? 'Loopback received the text.' : 'Text frame sent to the host.');
          }
        }}
      >
        <div>
          <label htmlFor="stream-ime" className="block text-sm font-semibold text-text">UTF-8 / IME text input</label>
          <p id="stream-ime-help" className="mt-1 text-xs text-text-muted">
            Compose text in Vietnamese, CJK, or any keyboard language, then send it as a single text frame. Emoji and line breaks are preserved.
          </p>
        </div>
        <textarea
          id="stream-ime"
          aria-describedby="stream-ime-help"
          rows={2}
          value={imeText}
          onChange={(e) => setImeText(e.currentTarget.value)}
          onCompositionStart={() => { composingRef.current = true; }}
          onCompositionEnd={() => { composingRef.current = false; }}
          onBlur={() => { composingRef.current = false; }}
          placeholder="Tiếng Việt · 你好 · 日本語 · 👋"
          className="w-full rounded-md border border-border-input bg-bg px-3 py-2 text-sm text-text"
        />
        <div className="flex flex-wrap items-center gap-3">
          <Button type="submit" size="sm" disabled={!isLive || !imeText}>Send text</Button>
          <p role="status" className="text-xs text-text-muted">
            {isLive ? inputStatus : 'Connect a host or start the local loopback to send text.'}
          </p>
        </div>
        {receivedText && (
          <div className="rounded-md bg-canvas-surface p-3 text-xs text-on-canvas">
            <p className="font-semibold">Loopback received</p>
            <output className="mt-1 block whitespace-pre-wrap break-words" htmlFor="stream-ime">{receivedText}</output>
          </div>
        )}
      </form>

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
