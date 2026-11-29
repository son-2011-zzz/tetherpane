import crypto from 'node:crypto';
import type { KvmMode, SubscriptionTier } from './tiers';

export interface EntitlementTicketPayload {
  id: string;
  user_id: string;
  host_id: string;
  hardware_fp_hash: string;
  tier: SubscriptionTier;
  max_pcs: number;
  max_res_w: number;
  max_res_h: number;
  max_fps: number;
  allow_relay: boolean;
  allow_444_stylus: boolean;
  allow_device_lock: boolean;
  kvm_mode: KvmMode;
  issued_at: string;
  expires_at: string;
}

export interface SignedEntitlementTicket extends EntitlementTicketPayload {
  signature_ed25519: string;
  public_key_pem: string;
  token?: string;
}

export interface RelayTicketPayload {
  session_id: string;
  user_id: string;
  host_id: string;
  device_id: string;
  role: 'host' | 'client';
  region: string;
  tier: SubscriptionTier;
  priority: 1 | 2 | 3;
  issued_at_unix: number;
  expires_at_unix: number;
}

interface KeyPairBundle {
  privateKey: crypto.KeyObject;
  publicKey: crypto.KeyObject;
  publicKeyPem: string;
}

const globalForKeys = globalThis as unknown as { __tetherpaneEd25519?: KeyPairBundle };

function decodeMaybeBase64Pem(raw: string): string {
  if (raw.includes('BEGIN PRIVATE KEY') || raw.includes('BEGIN PUBLIC KEY')) {
    return raw.replace(/\\n/g, '\n');
  }
  return Buffer.from(raw, 'base64').toString('utf8');
}

export function getEd25519KeyPair(): KeyPairBundle {
  if (globalForKeys.__tetherpaneEd25519) {
    return globalForKeys.__tetherpaneEd25519;
  }

  const envPriv = process.env.ENTITLEMENT_ED25519_PRIVATE_KEY;
  if (envPriv && envPriv.trim().length > 0) {
    const privateKey = crypto.createPrivateKey(decodeMaybeBase64Pem(envPriv.trim()));
    const publicKey = crypto.createPublicKey(privateKey);
    const publicKeyPem = publicKey.export({ type: 'spki', format: 'pem' }).toString();
    globalForKeys.__tetherpaneEd25519 = { privateKey, publicKey, publicKeyPem };
    return globalForKeys.__tetherpaneEd25519;
  }

  const { privateKey, publicKey } = crypto.generateKeyPairSync('ed25519');
  const publicKeyPem = publicKey.export({ type: 'spki', format: 'pem' }).toString();
  globalForKeys.__tetherpaneEd25519 = { privateKey, publicKey, publicKeyPem };
  return globalForKeys.__tetherpaneEd25519;
}

function canonicalize(value: unknown): string {
  if (value === null || typeof value !== 'object') {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return `[${value.map((v) => canonicalize(v)).join(',')}]`;
  }
  const entries = Object.entries(value as Record<string, unknown>).sort(([a], [b]) =>
    a.localeCompare(b),
  );
  return `{${entries.map(([k, v]) => `${JSON.stringify(k)}:${canonicalize(v)}`).join(',')}}`;
}

export function signEntitlementTicket(
  payload: EntitlementTicketPayload,
): SignedEntitlementTicket {
  const { privateKey, publicKeyPem } = getEd25519KeyPair();
  const message = Buffer.from(canonicalize(payload), 'utf8');
  const sig = crypto.sign(null, message, privateKey);
  const { id, issued_at, expires_at, kvm_mode, ...claims } = payload;
  return {
    ...payload,
    signature_ed25519: sig.toString('base64url'),
    public_key_pem: publicKeyPem,
    token: signCompactTicket({
      ...claims,
      ticket_id: id,
      issued_at_unix: Math.floor(Date.parse(issued_at) / 1000),
      expires_at_unix: Math.floor(Date.parse(expires_at) / 1000),
      kvm_mode: { none: 'none', same_os_2: 'same_os2', cross_os_2: 'cross_os2', multi_4edge: 'multi4_edge' }[kvm_mode],
    }),
  };
}

export function verifyEntitlementTicket(
  ticket: SignedEntitlementTicket,
  overridePublicKeyPem?: string,
): { valid: boolean; reason?: string } {
  const now = Date.now();
  const expiresMs = Date.parse(ticket.expires_at);
  if (Number.isNaN(expiresMs) || expiresMs <= now) {
    return { valid: false, reason: 'ticket_expired' };
  }

  const { signature_ed25519, public_key_pem, token: _token, ...payload } = ticket;
  const pubPem = overridePublicKeyPem ?? public_key_pem ?? getEd25519KeyPair().publicKeyPem;
  try {
    const publicKey = crypto.createPublicKey(pubPem);
    const message = Buffer.from(canonicalize(payload), 'utf8');
    const sig = Buffer.from(signature_ed25519, 'base64url');
    const ok = crypto.verify(null, message, publicKey, sig);
    return ok ? { valid: true } : { valid: false, reason: 'invalid_signature' };
  } catch {
    return { valid: false, reason: 'malformed_key_or_signature' };
  }
}

function signCompactTicket(payload: object): string {
  const { privateKey } = getEd25519KeyPair();
  const bytes = Buffer.from(canonicalize(payload), 'utf8');
  const sig = crypto.sign(null, bytes, privateKey);
  return `${bytes.toString('base64url')}.${sig.toString('base64url')}`;
}

export function signRelayTicket(payload: RelayTicketPayload): string {
  return signCompactTicket(payload);
}

export function verifyRelayTicket(
  ticket: string,
  overridePublicKeyPem?: string,
): { valid: boolean; payload?: RelayTicketPayload; reason?: string } {
  const parts = ticket.split('.');
  if (parts.length !== 2) {
    return { valid: false, reason: 'malformed_ticket' };
  }
  const [payloadB64, sigB64] = parts;
  try {
    const publicKey = overridePublicKeyPem
      ? crypto.createPublicKey(overridePublicKeyPem)
      : getEd25519KeyPair().publicKey;
    const bytes = Buffer.from(payloadB64, 'base64url');
    const ok = crypto.verify(null, bytes, publicKey, Buffer.from(sigB64, 'base64url'));
    if (!ok) {
      return { valid: false, reason: 'invalid_signature' };
    }
    const payload = JSON.parse(bytes.toString('utf8')) as RelayTicketPayload;
    if (!Number.isInteger(payload.expires_at_unix) || payload.expires_at_unix <= Date.now() / 1000) {
      return { valid: false, reason: 'ticket_expired' };
    }
    return { valid: true, payload };
  } catch {
    return { valid: false, reason: 'parse_error' };
  }
}

export function computeInternalHmacSignature(rawBody: string, secret?: string): string {
  const key = secret ?? process.env.RELAY_INTERNAL_HMAC_SECRET ?? 'dev-relay-internal-hmac-secret';
  const digest = crypto.createHmac('sha256', key).update(rawBody, 'utf8').digest('hex');
  return `sha256=${digest}`;
}

export function verifyInternalHmacSignature(
  rawBody: string,
  headerValue: string | null,
  secret?: string,
): boolean {
  if (!headerValue) return false;
  const expected = computeInternalHmacSignature(rawBody, secret);
  const a = Buffer.from(headerValue, 'utf8');
  const b = Buffer.from(expected, 'utf8');
  if (a.length !== b.length) return false;
  return crypto.timingSafeEqual(a, b);
}

/**
 * Stripe webhook signature verification (`Stripe-Signature: t=<unix>,v1=<hex>`).
 * Pure node:crypto timing-safe verification with 5-minute replay window.
 */
export function buildStripeSignatureHeader(
  rawBody: string,
  secret: string,
  timestampSec = Math.floor(Date.now() / 1000),
): string {
  const signedPayload = `${timestampSec}.${rawBody}`;
  const sig = crypto.createHmac('sha256', secret).update(signedPayload, 'utf8').digest('hex');
  return `t=${timestampSec},v1=${sig}`;
}

export function verifyStripeWebhookSignature(
  rawBody: string,
  signatureHeader: string | null,
  secret: string,
  toleranceSec = 300,
): { valid: boolean; reason?: string } {
  if (!signatureHeader) {
    return { valid: false, reason: 'missing_signature_header' };
  }
  const fields = signatureHeader.split(',').map((part) => part.trim());
  let timestampStr: string | undefined;
  const v1Sigs: string[] = [];

  for (const field of fields) {
    const [k, v] = field.split('=');
    if (k === 't') timestampStr = v;
    if (k === 'v1' && v) v1Sigs.push(v);
  }

  if (!timestampStr || v1Sigs.length === 0) {
    return { valid: false, reason: 'malformed_signature_header' };
  }

  const ts = Number(timestampStr);
  if (!Number.isFinite(ts)) {
    return { valid: false, reason: 'invalid_timestamp' };
  }

  const nowSec = Math.floor(Date.now() / 1000);
  if (Math.abs(nowSec - ts) > toleranceSec) {
    return { valid: false, reason: 'timestamp_out_of_tolerance' };
  }

  const expectedHex = crypto
    .createHmac('sha256', secret)
    .update(`${ts}.${rawBody}`, 'utf8')
    .digest('hex');
  const expectedBuf = Buffer.from(expectedHex, 'hex');

  for (const candidate of v1Sigs) {
    if (!/^[0-9a-fA-F]+$/.test(candidate)) continue;
    const candBuf = Buffer.from(candidate, 'hex');
    if (candBuf.length === expectedBuf.length && crypto.timingSafeEqual(candBuf, expectedBuf)) {
      return { valid: true };
    }
  }
  return { valid: false, reason: 'signature_mismatch' };
}

export function hashPassword(password: string): string {
  const salt = crypto.randomBytes(16).toString('hex');
  const hash = crypto.scryptSync(password, salt, 64).toString('hex');
  return `${salt}:${hash}`;
}

export function verifyPassword(password: string, stored: string): boolean {
  const [salt, hashHex] = stored.split(':');
  if (!salt || !hashHex) return false;
  const derived = crypto.scryptSync(password, salt, 64);
  const storedBuf = Buffer.from(hashHex, 'hex');
  if (derived.length !== storedBuf.length) return false;
  return crypto.timingSafeEqual(derived, storedBuf);
}

function sessionSecret(): string | undefined {
  return process.env.SESSION_COOKIE_SECRET ||
    (process.env.NODE_ENV === 'production' ? undefined : 'dev-tetherpane-session-secret-change-in-prod');
}

export function signSessionCookieValue(userId: string): string {
  const secret = sessionSecret();
  if (!secret) throw new Error('SESSION_COOKIE_SECRET is required in production.');
  const payload = Buffer.from(
    JSON.stringify({ sub: userId, iat: Math.floor(Date.now() / 1000) }),
    'utf8',
  ).toString('base64url');
  const sig = crypto.createHmac('sha256', secret).update(payload, 'utf8').digest('base64url');
  return `${payload}.${sig}`;
}

export function verifySessionCookieValue(value: string | undefined | null): string | null {
  if (!value) return null;
  const [payload, sig] = value.split('.');
  if (!payload || !sig) return null;
  const secret = sessionSecret();
  if (!secret) return null;
  const expected = crypto.createHmac('sha256', secret).update(payload, 'utf8').digest('base64url');
  const a = Buffer.from(sig, 'utf8');
  const b = Buffer.from(expected, 'utf8');
  if (a.length !== b.length || !crypto.timingSafeEqual(a, b)) return null;
  try {
    const parsed = JSON.parse(Buffer.from(payload, 'base64url').toString('utf8')) as { sub?: string };
    return typeof parsed.sub === 'string' ? parsed.sub : null;
  } catch {
    return null;
  }
}
