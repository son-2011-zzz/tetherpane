/**
 * Clean-room shared TetherPane Wire Protocol codec (Browser & Node.js compatible).
 * Matches the verbatim 16-byte big-endian RD media header and JSON control frames.
 */

export const RD_MAGIC_0 = 0x52; // 'R'
export const RD_MAGIC_1 = 0x44; // 'D'
export const RD_HEADER_BYTES = 16;
export const RD_FLAG_CHROMA_444 = 1 << 2;

// Opaque protocol v1 HKDF info bytes, identical to crates/protocol/src/crypto.rs.
const SESSION_HKDF_INFO_B64 = 'c3RhZ2VkZXNrLWUyZWUtdjEtYWVzMjU2Z2Nt';

export const FrameType = {
  VIDEO_KEY: 1,
  VIDEO_DELTA: 2,
  AUDIO: 3,
  E2EE_WRAPPED: 4,
} as const;

export type RdFrameType = (typeof FrameType)[keyof typeof FrameType];

export interface RdBinaryFrame {
  frameType: RdFrameType;
  flags: number;
  seq: number;
  tsMs: number;
  payload: Uint8Array;
}

export interface HelloControlFrame {
  type: 'hello';
  protocol_version: 1;
  client_ephemeral_pub_b64: string;
  device_id: string;
  capabilities: {
    codecs: Array<'h264' | 'mjpeg'>;
    max_w: number;
    max_h: number;
    max_fps: number;
    chroma_444?: boolean;
  };
}

export interface DisplayDescriptor {
  id: string;
  label?: string;
  name?: string;
  w?: number;
  h?: number;
  width?: number;
  height?: number;
  refresh_hz?: number;
  is_virtual?: boolean;
}

export interface WelcomeControlFrame {
  type: 'welcome';
  protocol_version: 1;
  host_ephemeral_pub_b64: string;
  session_id: string;
  negotiated: {
    codec: 'h264' | 'mjpeg';
    w: number;
    h: number;
    fps: number;
    chroma_444?: boolean;
  };
  displays: DisplayDescriptor[];
}

export type InputEventPayload =
  | { kind: 'mouse_move'; x: number; y: number }
  | { kind: 'mouse_btn'; button: 'left' | 'right' | 'middle'; pressed: boolean; x: number; y: number }
  | { kind: 'wheel'; dx: number; dy: number }
  | { kind: 'key'; code: string; pressed: boolean }
  | { kind: 'text'; text: string }
  | { kind: 'stylus'; x: number; y: number; pressure: number; tilt_x: number; tilt_y: number }
  | { kind: 'touch_drag'; phase: 'start' | 'move' | 'end'; x: number; y: number; fingers: number };

export interface InputControlFrame {
  type: 'input';
  seq: number;
  event: InputEventPayload;
}

export interface ControlActionFrame {
  type: 'control';
  action:
    | 'switch_monitor'
    | 'toggle_privacy'
    | 'toggle_audio'
    | 'request_idr'
    | 'virtual_display'
    | 'kvm_clipboard';
  [key: string]: unknown;
}

export interface PingPongFrame {
  type: 'ping' | 'pong';
  ts_ms: number;
}

export type WireJsonFrame =
  | HelloControlFrame
  | WelcomeControlFrame
  | InputControlFrame
  | ControlActionFrame
  | PingPongFrame;

export function encodeRdFrame(frame: RdBinaryFrame): Uint8Array {
  const out = new Uint8Array(RD_HEADER_BYTES + frame.payload.byteLength);
  const view = new DataView(out.buffer, out.byteOffset, out.byteLength);
  out[0] = RD_MAGIC_0;
  out[1] = RD_MAGIC_1;
  out[2] = frame.frameType;
  out[3] = frame.flags & 0xff;
  view.setUint32(4, frame.seq >>> 0, false);
  view.setBigUint64(8, BigInt(Math.max(0, Math.floor(frame.tsMs))), false);
  out.set(frame.payload, RD_HEADER_BYTES);
  return out;
}

export function decodeRdFrame(bytes: Uint8Array): RdBinaryFrame {
  if (bytes.byteLength < RD_HEADER_BYTES) {
    throw new Error(`RD frame too short (${bytes.byteLength} bytes)`);
  }
  if (bytes[0] !== RD_MAGIC_0 || bytes[1] !== RD_MAGIC_1) {
    throw new Error(
      `Invalid RD magic: 0x${bytes[0].toString(16)} 0x${bytes[1].toString(16)}`,
    );
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const frameType = bytes[2] as RdFrameType;
  const flags = bytes[3];
  const seq = view.getUint32(4, false);
  const tsMs = Number(view.getBigUint64(8, false));
  const payload = bytes.subarray(RD_HEADER_BYTES);
  return { frameType, flags, seq, tsMs, payload };
}

export function bytesToBase64(bytes: Uint8Array): string {
  if (typeof Buffer !== 'undefined') {
    return Buffer.from(bytes).toString('base64');
  }
  let bin = '';
  for (let i = 0; i < bytes.length; i++) {
    bin += String.fromCharCode(bytes[i]);
  }
  return btoa(bin);
}

export function base64ToBytes(b64: string): Uint8Array {
  if (typeof Buffer !== 'undefined') {
    return new Uint8Array(Buffer.from(b64, 'base64'));
  }
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

/**
 * Generates an ephemeral X25519 keypair via WebCrypto when supported,
 * or returns a 32-byte dev fallback nonce so unencrypted LAN preview works everywhere.
 */
export async function generateEphemeralX25519(): Promise<{
  publicKeyB64: string;
  privateKey: CryptoKey | null;
  supported: boolean;
}> {
  const subtle = globalThis.crypto?.subtle;
  if (subtle) {
    try {
      const pair = (await subtle.generateKey({ name: 'X25519' }, true, [
        'deriveBits',
      ])) as CryptoKeyPair;
      const rawPub = new Uint8Array(await subtle.exportKey('raw', pair.publicKey));
      return {
        publicKeyB64: bytesToBase64(rawPub),
        privateKey: pair.privateKey,
        supported: true,
      };
    } catch {
      // Fallback for runtimes without WebCrypto X25519
    }
  }
  const fallbackPub = new Uint8Array(32);
  globalThis.crypto.getRandomValues(fallbackPub);
  return {
    publicKeyB64: bytesToBase64(fallbackPub),
    privateKey: null,
    supported: false,
  };
}

function toStrictBytes(bytes: Uint8Array): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(new ArrayBuffer(bytes.byteLength));
  out.set(bytes);
  return out;
}

/**
 * Derives the protocol v1 AES-256-GCM key via HKDF-SHA-256, salted with the welcome session ID.
 */
export async function deriveAes256GcmKeyFromX25519(
  privateKey: CryptoKey,
  peerPublicKeyB64: string,
  sessionId: string,
): Promise<CryptoKey> {
  const subtle = globalThis.crypto.subtle;
  const peerRaw = toStrictBytes(base64ToBytes(peerPublicKeyB64));
  const peerKey = await subtle.importKey('raw', peerRaw, { name: 'X25519' }, false, []);
  const sharedBits = await subtle.deriveBits({ name: 'X25519', public: peerKey }, privateKey, 256);
  const keyMaterial = await subtle.importKey('raw', sharedBits, 'HKDF', false, ['deriveKey']);
  return subtle.deriveKey(
    {
      name: 'HKDF',
      hash: 'SHA-256',
      salt: new TextEncoder().encode(sessionId),
      info: toStrictBytes(base64ToBytes(SESSION_HKDF_INFO_B64)),
    },
    keyMaterial,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt'],
  );
}

export async function wrapE2eeRdFrame(
  innerFrame: RdBinaryFrame,
  aesKey: CryptoKey,
  outerSeq: number,
): Promise<Uint8Array> {
  const innerBytes = toStrictBytes(encodeRdFrame(innerFrame));
  const nonce = new Uint8Array(new ArrayBuffer(12));
  globalThis.crypto.getRandomValues(nonce);
  const ciphertext = new Uint8Array(
    await globalThis.crypto.subtle.encrypt({ name: 'AES-GCM', iv: nonce }, aesKey, innerBytes),
  );
  const outerPayload = new Uint8Array(12 + ciphertext.byteLength);
  outerPayload.set(nonce, 0);
  outerPayload.set(ciphertext, 12);

  return encodeRdFrame({
    frameType: FrameType.E2EE_WRAPPED,
    flags: 0,
    seq: outerSeq,
    tsMs: innerFrame.tsMs,
    payload: outerPayload,
  });
}

export async function unwrapE2eeRdFrame(
  outerFrame: RdBinaryFrame,
  aesKey: CryptoKey,
): Promise<RdBinaryFrame> {
  if (outerFrame.frameType !== FrameType.E2EE_WRAPPED) {
    return outerFrame;
  }
  if (outerFrame.payload.byteLength < 12 + 16) {
    throw new Error('E2EE payload too short for 12-byte nonce + 16-byte GCM tag');
  }
  const nonce = toStrictBytes(outerFrame.payload.subarray(0, 12));
  const ciphertext = toStrictBytes(outerFrame.payload.subarray(12));
  const plainBuf = await globalThis.crypto.subtle.decrypt(
    { name: 'AES-GCM', iv: nonce },
    aesKey,
    ciphertext,
  );
  return decodeRdFrame(new Uint8Array(plainBuf));
}
