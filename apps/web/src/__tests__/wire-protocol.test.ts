import { describe, expect, it } from 'vitest';
import {
  decodeRdFrame,
  deriveAes256GcmKeyFromX25519,
  encodeRdFrame,
  FrameType,
  generateEphemeralX25519,
  RD_HEADER_BYTES,
  RD_MAGIC_0,
  RD_MAGIC_1,
  unwrapE2eeRdFrame,
  wrapE2eeRdFrame,
} from '@/lib/wire-protocol';

describe('Clean-Room Wire Protocol (RD Binary Media Frame & E2EE)', () => {
  it('encodes and decodes 16-byte big-endian RD binary header accurately', () => {
    const payload = new Uint8Array([0xff, 0xd8, 0x01, 0x02, 0xff, 0xd9]);
    const tsMs = 1795932100123;
    const encoded = encodeRdFrame({
      frameType: FrameType.VIDEO_KEY,
      flags: 0x03,
      seq: 42,
      tsMs,
      payload,
    });

    expect(encoded.byteLength).toBe(RD_HEADER_BYTES + payload.byteLength);
    expect(encoded[0]).toBe(RD_MAGIC_0); // 'R'
    expect(encoded[1]).toBe(RD_MAGIC_1); // 'D'
    expect(encoded[2]).toBe(1);
    expect(encoded[3]).toBe(3);

    const decoded = decodeRdFrame(encoded);
    expect(decoded.frameType).toBe(FrameType.VIDEO_KEY);
    expect(decoded.flags).toBe(3);
    expect(decoded.seq).toBe(42);
    expect(decoded.tsMs).toBe(tsMs);
    expect(Array.from(decoded.payload)).toEqual(Array.from(payload));
  });

  it('performs X25519 key agreement and AES-256-GCM frame_type=4 wrap/unwrap round-trip', async () => {
    const client = await generateEphemeralX25519();
    const host = await generateEphemeralX25519();
    expect(client.supported).toBe(true);
    expect(host.supported).toBe(true);

    const sessionId = 'sess-wire-protocol-test';
    const clientAes = await deriveAes256GcmKeyFromX25519(client.privateKey!, host.publicKeyB64, sessionId);
    const hostAes = await deriveAes256GcmKeyFromX25519(host.privateKey!, client.publicKeyB64, sessionId);

    const innerPayload = new Uint8Array([0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0xc0, 0x1e]);
    const wrappedBytes = await wrapE2eeRdFrame(
      {
        frameType: FrameType.VIDEO_KEY,
        flags: 0,
        seq: 7,
        tsMs: 1795932100555,
        payload: innerPayload,
      },
      hostAes,
      100,
    );

    const outer = decodeRdFrame(wrappedBytes);
    expect(outer.frameType).toBe(FrameType.E2EE_WRAPPED);
    expect(outer.seq).toBe(100);

    const unwrapped = await unwrapE2eeRdFrame(outer, clientAes);
    expect(unwrapped.frameType).toBe(FrameType.VIDEO_KEY);
    expect(unwrapped.seq).toBe(7);
    expect(Array.from(unwrapped.payload)).toEqual(Array.from(innerPayload));

    const otherSessionKey = await deriveAes256GcmKeyFromX25519(client.privateKey!, host.publicKeyB64, 'sess-other');
    await expect(unwrapE2eeRdFrame(outer, otherSessionKey)).rejects.toThrow();
  });
});
