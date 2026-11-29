import { verify } from 'node:crypto';
import { beforeEach, describe, expect, it } from 'vitest';
import { NextRequest } from 'next/server';
import { POST as authSessionPost } from '@/app/api/v1/auth/session/route';
import { GET as overviewGet } from '@/app/api/v1/account/overview/route';
import { POST as accountDeletePost } from '@/app/api/v1/account/delete/route';
import { POST as registerHostPost } from '@/app/api/v1/hosts/register/route';
import { POST as refreshEntitlementPost } from '@/app/api/v1/hosts/[hostId]/entitlement/route';
import { POST as registerDevicePost } from '@/app/api/v1/devices/register/route';
import { PATCH as lockDevicePatch } from '@/app/api/v1/devices/[deviceId]/lock/route';
import {
  GET as checkDeviceRevokeGet,
  POST as revokeDevicePost,
} from '@/app/api/v1/devices/[deviceId]/revoke/route';
import { POST as createRelaySessionPost } from '@/app/api/v1/relay/sessions/route';
import { POST as stripeWebhookPost } from '@/app/api/v1/webhooks/stripe/route';
import {
  buildStripeSignatureHeader,
  verifyEntitlementTicket,
  verifyInternalHmacSignature,
  verifyRelayTicket,
  type SignedEntitlementTicket,
} from '@/lib/crypto';
import { clearRateLimitsForTests } from '@/lib/rate-limit';
import { getKillHistory, resetKillHistoryForTests } from '@/lib/relay-kill';
import { getStore, MemoryTetherPaneStore } from '@/lib/store';
import type { SubscriptionTier } from '@/lib/tiers';

function makeJsonReq(
  url: string,
  method: string,
  body?: unknown,
  headers: Record<string, string> = {},
): NextRequest {
  return new NextRequest(url, {
    method,
    headers: {
      'content-type': 'application/json',
      ...headers,
    },
    body: body !== undefined ? JSON.stringify(body) : undefined,
  });
}

async function createAuthedUser(email: string, tier: SubscriptionTier) {
  const res = await authSessionPost(
    makeJsonReq('http://localhost/api/v1/auth/session', 'POST', {
      mode: 'signup',
      email,
      password: 'TestPassword123!',
      display_name: 'QA User',
      auth_provider: 'email',
    }),
  );
  expect(res.status).toBe(201);
  const json = await res.json();
  const userId = json.user.id as string;
  const token = json.access_token as string;
  if (tier !== 'free') {
    await getStore().updateSubscription(userId, {
      tier,
      provider: 'stripe',
      provider_sub_id: `sub_sandbox_${tier}`,
      status: 'active',
    });
  }
  return { userId, authHeaders: { authorization: `Bearer ${token}` } };
}

describe('TetherPane Control Plane API', () => {
  beforeEach(() => {
    const store = getStore();
    if (!(store instanceof MemoryTetherPaneStore)) throw new Error('Expected the local test store');
    store.resetForTests();
    clearRateLimitsForTests();
    resetKillHistoryForTests();
  });

  describe('1. Tier PC-cap enforcement (1/2/5/10)', () => {
    const cases: Array<{ tier: SubscriptionTier; cap: number }> = [
      { tier: 'free', cap: 1 },
      { tier: 'pro', cap: 2 },
      { tier: 'premium', cap: 5 },
      { tier: 'ultra', cap: 10 },
    ];

    for (const { tier, cap } of cases) {
      it(`enforces ${cap}-PC limit on ${tier} tier`, async () => {
        const { authHeaders } = await createAuthedUser(`cap-${tier}@tetherpane.com`, tier);

        for (let i = 1; i <= cap; i++) {
          const res = await registerHostPost(
            makeJsonReq(
              'http://localhost/api/v1/hosts/register',
              'POST',
              {
                name: `Host-${tier}-${i}`,
                hardware_fp_hash: `hwfp_${tier}_${i}`,
                os_platform: 'windows',
                app_version: '0.1.0',
              },
              authHeaders,
            ),
          );
          expect(res.status).toBe(201);
        }

        // Re-registering an existing hardware fingerprint must succeed (idempotent update)
        const updateRes = await registerHostPost(
          makeJsonReq(
            'http://localhost/api/v1/hosts/register',
            'POST',
            {
              name: `Host-${tier}-1-Renamed`,
              hardware_fp_hash: `hwfp_${tier}_1`,
              os_platform: 'windows',
              app_version: '0.1.1',
            },
            authHeaders,
          ),
        );
        expect(updateRes.status).toBe(201);

        // Exceeding the tier cap with a new hardware fingerprint must return 403
        const overCapRes = await registerHostPost(
          makeJsonReq(
            'http://localhost/api/v1/hosts/register',
            'POST',
            {
              name: `Host-${tier}-Overflow`,
              hardware_fp_hash: `hwfp_${tier}_overflow`,
              os_platform: 'windows',
              app_version: '0.1.0',
            },
            authHeaders,
          ),
        );
        expect(overCapRes.status).toBe(403);
        const errBody = await overCapRes.json();
        expect(errBody.error).toBe('tier_pc_limit_reached');
      });
    }
  });

  describe('2. Device Lock enforcement & HTTP 403 revocation', () => {
    it('gates Device Lock to Premium+, enforces fingerprint match, and returns HTTP 403 after revocation', async () => {
      // Pro user cannot enable Device Lock
      const pro = await createAuthedUser('pro-lock@tetherpane.com', 'pro');
      const proDevRes = await registerDevicePost(
        makeJsonReq(
          'http://localhost/api/v1/devices/register',
          'POST',
          {
            device_name: 'Pixel 9 Pro',
            platform: 'android',
            public_key_fp: 'ed25519_pro_device_01',
          },
          pro.authHeaders,
        ),
      );
      const proDev = (await proDevRes.json()).device;

      const blockedLock = await lockDevicePatch(
        makeJsonReq(
          `http://localhost/api/v1/devices/${proDev.id}/lock`,
          'PATCH',
          { enabled: true },
          pro.authHeaders,
        ),
        { params: Promise.resolve({ deviceId: proDev.id }) },
      );
      expect(blockedLock.status).toBe(403);

      // Premium user can enable Device Lock and enforce fingerprint checks
      const prem = await createAuthedUser('prem-lock@tetherpane.com', 'premium');
      const hostRes = await registerHostPost(
        makeJsonReq(
          'http://localhost/api/v1/hosts/register',
          'POST',
          {
            name: 'Premium-Workstation',
            hardware_fp_hash: 'hwfp_prem_01',
            os_platform: 'windows',
            app_version: '0.1.0',
          },
          prem.authHeaders,
        ),
      );
      const host = (await hostRes.json()).host;

      const devRes = await registerDevicePost(
        makeJsonReq(
          'http://localhost/api/v1/devices/register',
          'POST',
          {
            device_name: 'Galaxy Tab S9',
            platform: 'android',
            public_key_fp: 'ed25519_prem_device_fp',
          },
          prem.authHeaders,
        ),
      );
      const dev = (await devRes.json()).device;

      const lockRes = await lockDevicePatch(
        makeJsonReq(
          `http://localhost/api/v1/devices/${dev.id}/lock`,
          'PATCH',
          { enabled: true },
          prem.authHeaders,
        ),
        { params: Promise.resolve({ deviceId: dev.id }) },
      );
      expect(lockRes.status).toBe(200);
      expect((await lockRes.json()).device.device_lock_enforced).toBe(true);

      // Mismatched device fingerprint is rejected by Device Lock with 403
      const badFpRelay = await createRelaySessionPost(
        makeJsonReq(
          'http://localhost/api/v1/relay/sessions',
          'POST',
          {
            host_id: host.id,
            client_device_id: dev.id,
            preferred_region: 'sin',
            client_public_key_fp: 'ed25519_wrong_fp',
          },
          prem.authHeaders,
        ),
      );
      expect(badFpRelay.status).toBe(403);

      // Matching fingerprint succeeds and opens an active relay session
      const goodRelay = await createRelaySessionPost(
        makeJsonReq(
          'http://localhost/api/v1/relay/sessions',
          'POST',
          {
            host_id: host.id,
            client_device_id: dev.id,
            preferred_region: 'sin',
            client_public_key_fp: 'ed25519_prem_device_fp',
          },
          prem.authHeaders,
        ),
      );
      expect(goodRelay.status).toBe(201);
      const relayJson = await goodRelay.json();

      // Revoke the device -> terminates active session & sends HMAC-signed kill signal
      const revokeRes = await revokeDevicePost(
        makeJsonReq(
          `http://localhost/api/v1/devices/${dev.id}/revoke`,
          'POST',
          { reason: 'lost_device' },
          prem.authHeaders,
        ),
        { params: Promise.resolve({ deviceId: dev.id }) },
      );
      expect(revokeRes.status).toBe(200);
      const revokeJson = await revokeRes.json();
      expect(revokeJson.revoked).toBe(true);
      expect(revokeJson.terminated_sessions).toBe(1);

      const kills = getKillHistory();
      expect(kills.length).toBe(1);
      expect(kills[0].payload.session_ids).toContain(relayJson.session_id);
      expect(
        verifyInternalHmacSignature(JSON.stringify(kills[0].payload), kills[0].signature),
      ).toBe(true);

      // Subsequent device check and relay allocation both return HTTP 403
      const statusCheck = await checkDeviceRevokeGet(
        new NextRequest(`http://localhost/api/v1/devices/${dev.id}/revoke`, {
          method: 'GET',
          headers: prem.authHeaders,
        }),
        { params: Promise.resolve({ deviceId: dev.id }) },
      );
      expect(statusCheck.status).toBe(403);

      const postRevokeRelay = await createRelaySessionPost(
        makeJsonReq(
          'http://localhost/api/v1/relay/sessions',
          'POST',
          {
            host_id: host.id,
            client_device_id: dev.id,
            preferred_region: 'sin',
            client_public_key_fp: 'ed25519_prem_device_fp',
          },
          prem.authHeaders,
        ),
      );
      expect(postRevokeRelay.status).toBe(403);
    });
  });

  describe('3. Ed25519 EntitlementTicket & RelayTicket signing + verification', () => {
    it('signs and verifies offline-grace EntitlementTicket and X-Relay-Ticket and rejects tampering', async () => {
      const { authHeaders } = await createAuthedUser('crypto-ultra@tetherpane.com', 'ultra');

      const hostRes = await registerHostPost(
        makeJsonReq(
          'http://localhost/api/v1/hosts/register',
          'POST',
          {
            name: 'Ultra-Studio-PC',
            hardware_fp_hash: 'hwfp_ultra_999',
            os_platform: 'windows',
            app_version: '0.1.0',
          },
          authHeaders,
        ),
      );
      expect(hostRes.status).toBe(201);
      const hostBody = await hostRes.json();
      const ticket = hostBody.entitlement_ticket as SignedEntitlementTicket;

      expect(ticket.tier).toBe('ultra');
      expect(ticket.allow_444_stylus).toBe(true);
      expect(ticket.max_fps).toBe(120);
      expect(verifyEntitlementTicket(ticket).valid).toBe(true);
      expect(ticket.token).toBeDefined();
      const [payloadB64, signatureB64] = (ticket.token ?? '').split('.');
      const payloadBytes = Buffer.from(payloadB64, 'base64url');
      expect(verify(null, payloadBytes, ticket.public_key_pem, Buffer.from(signatureB64, 'base64url'))).toBe(true);
      expect(JSON.parse(payloadBytes.toString('utf8'))).toMatchObject({
        ticket_id: ticket.id,
        hardware_fp_hash: ticket.hardware_fp_hash,
        issued_at_unix: Math.floor(Date.parse(ticket.issued_at) / 1000),
        expires_at_unix: Math.floor(Date.parse(ticket.expires_at) / 1000),
      });

      // Tampering with ticket tier must fail Ed25519 verification
      const tampered: SignedEntitlementTicket = { ...ticket, max_pcs: 999 };
      expect(verifyEntitlementTicket(tampered).valid).toBe(false);

      // Refresh entitlement endpoint verifies hardware fingerprint match
      const wrongFp = await refreshEntitlementPost(
        makeJsonReq(
          `http://localhost/api/v1/hosts/${hostBody.host.id}/entitlement`,
          'POST',
          { hardware_fp_hash: 'hwfp_wrong' },
          authHeaders,
        ),
        { params: Promise.resolve({ hostId: hostBody.host.id }) },
      );
      expect(wrongFp.status).toBe(403);

      const refreshed = await refreshEntitlementPost(
        makeJsonReq(
          `http://localhost/api/v1/hosts/${hostBody.host.id}/entitlement`,
          'POST',
          { hardware_fp_hash: 'hwfp_ultra_999' },
          authHeaders,
        ),
        { params: Promise.resolve({ hostId: hostBody.host.id }) },
      );
      expect(refreshed.status).toBe(200);
      expect(verifyEntitlementTicket((await refreshed.json()).entitlement_ticket).valid).toBe(true);

      // RelayTicket signing & verification
      const devRes = await registerDevicePost(
        makeJsonReq(
          'http://localhost/api/v1/devices/register',
          'POST',
          {
            device_name: 'Ultra Tablet',
            platform: 'android',
            public_key_fp: 'ed25519_ultra_tab',
          },
          authHeaders,
        ),
      );
      const dev = (await devRes.json()).device;

      const relayRes = await createRelaySessionPost(
        makeJsonReq(
          'http://localhost/api/v1/relay/sessions',
          'POST',
          {
            host_id: hostBody.host.id,
            client_device_id: dev.id,
            preferred_region: 'sin',
          },
          authHeaders,
        ),
      );
      expect(relayRes.status).toBe(201);
      const relayData = await relayRes.json();
      expect(relayData.ticket_header).toBe('X-Relay-Ticket');

      const verifiedRelay = verifyRelayTicket(relayData.relay_ticket, relayData.public_key_pem);
      expect(verifiedRelay.valid).toBe(true);
      expect(verifiedRelay.payload).toMatchObject({
        priority: 3, session_id: relayData.session_id, role: 'client', device_id: dev.id,
      });
      expect(verifyRelayTicket(relayData.host_relay_ticket, relayData.public_key_pem).payload).toMatchObject({
        priority: 3, session_id: relayData.session_id, role: 'host', device_id: hostBody.host.id,
      });

      // Tampered relay ticket fails verification
      const tamperedRelay = `${relayData.relay_ticket.slice(0, -4)}AAAA`;
      expect(verifyRelayTicket(tamperedRelay, relayData.public_key_pem).valid).toBe(false);
    });
  });

  describe('4. Stripe webhook signature verification & idempotency deduplication', () => {
    it('rejects invalid Stripe-Signature and deduplicates identical Stripe event IDs', async () => {
      const secret = 'whsec_test_tetherpane_secret';
      process.env.STRIPE_WEBHOOK_SECRET = secret;
      const { userId, authHeaders } = await createAuthedUser('stripe-qa@tetherpane.com', 'free');

      const eventPayload = JSON.stringify({
        id: 'evt_tetherpane_idemp_001',
        type: 'checkout.session.completed',
        data: {
          object: {
            customer: 'cus_stripe_123',
            subscription: 'sub_stripe_123',
            metadata: { user_id: userId, tier: 'premium' },
          },
        },
      });

      // Invalid signature rejected with 400
      const badSigRes = await stripeWebhookPost(
        new NextRequest('http://localhost/api/v1/webhooks/stripe', {
          method: 'POST',
          headers: {
            'content-type': 'application/json',
            'stripe-signature': 't=1700000000,v1=deadbeef',
          },
          body: eventPayload,
        }),
      );
      expect(badSigRes.status).toBe(400);

      // Valid signature processed once
      const validSig = buildStripeSignatureHeader(eventPayload, secret);
      const firstRes = await stripeWebhookPost(
        new NextRequest('http://localhost/api/v1/webhooks/stripe', {
          method: 'POST',
          headers: {
            'content-type': 'application/json',
            'stripe-signature': validSig,
          },
          body: eventPayload,
        }),
      );
      expect(firstRes.status).toBe(200);
      const firstJson = await firstRes.json();
      expect(firstJson.duplicate).toBe(false);

      // Verify user upgraded to premium with 1 invoice
      const overviewAfter1 = await (
        await overviewGet(
          new NextRequest('http://localhost/api/v1/account/overview', { headers: authHeaders }),
        )
      ).json();
      expect(overviewAfter1.subscription.tier).toBe('premium');
      expect(overviewAfter1.invoices.length).toBe(1);

      // Replaying the exact same event ID is deduplicated and does not add another invoice
      const replayRes = await stripeWebhookPost(
        new NextRequest('http://localhost/api/v1/webhooks/stripe', {
          method: 'POST',
          headers: {
            'content-type': 'application/json',
            'stripe-signature': validSig,
          },
          body: eventPayload,
        }),
      );
      expect(replayRes.status).toBe(200);
      expect((await replayRes.json()).duplicate).toBe(true);

      const overviewAfter2 = await (
        await overviewGet(
          new NextRequest('http://localhost/api/v1/account/overview', { headers: authHeaders }),
        )
      ).json();
      expect(overviewAfter2.invoices.length).toBe(1);
    });
  });

  describe('5. GDPR account deletion cascade', () => {
    it('scopes account overview hosts and devices to the signed-in user', async () => {
      const owner = await createAuthedUser('isolation-owner@example.test', 'free');
      const viewer = await createAuthedUser('isolation-viewer@example.test', 'free');
      const host = await registerHostPost(makeJsonReq('http://localhost/api/v1/hosts/register', 'POST', {
        name: 'Owner workstation', hardware_fp_hash: 'owner-host-hardware',
      }, owner.authHeaders));
      const { host: { id } } = await host.json();
      expect(host.status).toBe(201);
      const device = await registerDevicePost(makeJsonReq('http://localhost/api/v1/devices/register', 'POST', {
        device_name: 'Owner tablet', public_key_fp: 'owner-tablet-key', host_id: id,
      }, owner.authHeaders));
      expect(device.status).toBe(201);
      const overview = await overviewGet(new NextRequest('http://localhost/api/v1/account/overview', {
        headers: viewer.authHeaders,
      }));
      expect(overview.status).toBe(200);
      expect(await overview.json()).toMatchObject({ hosts: [], devices: [] });
    });

    it('cascades deletion across hosts, devices, and relay sessions and kills active tunnels', async () => {
      const email = 'gdpr-erase@tetherpane.com';
      const { userId, authHeaders } = await createAuthedUser(email, 'pro');

      const host = (
        await (
          await registerHostPost(
            makeJsonReq(
              'http://localhost/api/v1/hosts/register',
              'POST',
              {
                name: 'GDPR-Host-PC',
                hardware_fp_hash: 'hwfp_gdpr_01',
                os_platform: 'windows',
                app_version: '0.1.0',
              },
              authHeaders,
            ),
          )
        ).json()
      ).host;

      const device = (
        await (
          await registerDevicePost(
            makeJsonReq(
              'http://localhost/api/v1/devices/register',
              'POST',
              {
                device_name: 'GDPR-Android',
                platform: 'android',
                public_key_fp: 'ed25519_gdpr_01',
              },
              authHeaders,
            ),
          )
        ).json()
      ).device;

      const relay = await (
        await createRelaySessionPost(
          makeJsonReq(
            'http://localhost/api/v1/relay/sessions',
            'POST',
            { host_id: host.id, client_device_id: device.id, preferred_region: 'fra' },
            authHeaders,
          ),
        )
      ).json();

      // Wrong email confirmation is rejected
      const wrongConfirm = await accountDeletePost(
        makeJsonReq(
          'http://localhost/api/v1/account/delete',
          'POST',
          { confirm_email: 'other@tetherpane.com' },
          authHeaders,
        ),
      );
      expect(wrongConfirm.status).toBe(400);

      // Exact confirmation cascades deletion and dispatches kill signal
      const deleteRes = await accountDeletePost(
        makeJsonReq(
          'http://localhost/api/v1/account/delete',
          'POST',
          { confirm_email: email },
          authHeaders,
        ),
      );
      expect(deleteRes.status).toBe(200);
      const delJson = await deleteRes.json();
      expect(delJson.deleted).toBe(true);
      expect(delJson.terminated_sessions).toBe(1);
      expect(delJson.wiped_counts.hosts).toBe(1);
      expect(delJson.wiped_counts.devices).toBe(1);
      expect(delJson.wiped_counts.relay_sessions).toBe(1);

      // Relay kill webhook dispatched for the terminated session
      const kills = getKillHistory();
      expect(kills.some((k) => k.payload.session_ids.includes(relay.session_id))).toBe(true);

      // Account and child records are completely gone
      expect(await getStore().getProfileById(userId)).toBeNull();
      const postDeleteOverview = await overviewGet(
        new NextRequest('http://localhost/api/v1/account/overview', { headers: authHeaders }),
      );
      expect(postDeleteOverview.status).toBe(401);
    });
  });
});
