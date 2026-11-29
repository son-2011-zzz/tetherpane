import { readFile } from 'node:fs/promises';
import { PGlite } from '@electric-sql/pglite';
import { pgcrypto } from '@electric-sql/pglite/contrib/pgcrypto';
import { eq } from 'drizzle-orm';
import { drizzle, type PgliteDatabase } from 'drizzle-orm/pglite';
import { NextRequest } from 'next/server';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { POST as authSessionPost } from '@/app/api/v1/auth/session/route';
import { POST as stripeWebhookPost } from '@/app/api/v1/webhooks/stripe/route';
import { POST as playWebhookPost } from '@/app/api/v1/webhooks/google-play/route';
import * as schema from '@/db/schema';
import { buildStripeSignatureHeader, verifyEntitlementTicket } from '@/lib/crypto';
import { clearRateLimitsForTests } from '@/lib/rate-limit';
import { createPostgresStore } from '@/lib/postgres-store';
import type { DeviceRegistration, HostRegistration, TetherPaneStore } from '@/lib/store-contract';
import type { SubscriptionTier } from '@/lib/tiers';

let client: PGlite;
let db: PgliteDatabase<typeof schema>;
let store: TetherPaneStore;

vi.mock('@/lib/store', async (importOriginal) => ({
  ...await importOriginal<typeof import('@/lib/store')>(),
  getStore: () => store,
}));

const password = 'TestPassword123!';
const webhookSecret = 'whsec_test_only';
const playToken = 'pubsub_test_only';

beforeAll(async () => {
  client = await PGlite.create({ extensions: { pgcrypto } });
  // Supabase supplies auth.uid() before applying the replica DDL.
  await client.exec(`
    CREATE SCHEMA auth;
    CREATE FUNCTION auth.uid() RETURNS uuid LANGUAGE sql STABLE
      AS $$ SELECT nullif(current_setting('request.jwt.claim.sub', true), '')::uuid $$;
  `);
  await client.exec(await readFile(new URL('../../../../replica/schema.sql', import.meta.url), 'utf8'));
  await client.exec(await readFile(new URL('../db/migrations/0001_web_store.sql', import.meta.url), 'utf8'));
  db = drizzle(client, { schema });
  // Use the same SQL adapter the production postgres-js factory uses.
  store = createPostgresStore(db);
}, 30_000);

afterEach(() => vi.unstubAllEnvs());
afterAll(async () => { await client?.close(); });

async function account(name: string, tier: SubscriptionTier = 'free') {
  const { user } = await store.upsertUserSession({
    email: `${name}@example.test`, auth_provider: 'email', createOnly: true, initial_tier: tier,
  });
  return user;
}

function hostInput(key: string, overrides?: Partial<HostRegistration>): HostRegistration {
  return {
    name: `Windows ${key}`, os_platform: 'windows', hardware_fp_hash: `hwfp_${key}`,
    app_version: '0.1.0', ...overrides,
  };
}

function deviceInput(hostId: string, key: string): DeviceRegistration {
  return {
    host_id: hostId, device_name: 'Android tablet', platform: 'android', public_key_fp: `key_${key}`,
  };
}

function post(path: string, body: unknown, headers?: Record<string, string>) {
  return new NextRequest(`http://localhost/api/v1/${path}`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', ...headers },
    body: JSON.stringify(body),
  });
}

function stripeEvent(id: string, type: string, object: Record<string, unknown>) {
  const body = { id, type, data: { object } };
  return stripeWebhookPost(post('webhooks/stripe', body, {
    'stripe-signature': buildStripeSignatureHeader(JSON.stringify(body), webhookSecret),
  }));
}

describe('PostgreSQL control plane', () => {
  it('persists case-insensitive email signup and credentials across store instances', async () => {
    clearRateLimitsForTests();
    const signedUp = await authSessionPost(post('auth/session', {
      mode: 'signup', email: 'SQL-Auth@example.test', password, display_name: 'SQL Account',
    }));
    expect(signedUp.status).toBe(201);
    const registered = await signedUp.json();
    expect(registered.user).toMatchObject({ email: 'sql-auth@example.test', display_name: 'SQL Account' });
    expect(registered.user).not.toHaveProperty('password_hash');
    expect(registered.subscription.tier).toBe('free');
    expect(signedUp.headers.get('set-cookie')).toBeTruthy();

    const duplicate = await authSessionPost(post('auth/session', {
      mode: 'signup', email: 'sql-auth@EXAMPLE.test', password,
    }));
    expect(duplicate.status).toBe(409);
    expect((await duplicate.json()).error).toBe('email_exists');

    store = createPostgresStore(drizzle(client));
    const [persisted] = await db.select().from(schema.profileCredentials)
      .where(eq(schema.profileCredentials.userId, registered.user.id));
    expect(persisted.passwordHash).toBeTruthy();
    expect(persisted.passwordHash).not.toBe(password);
    const signedIn = await authSessionPost(post('auth/session', {
      mode: 'signin', email: 'SQL-AUTH@example.test', password,
    }));
    expect(signedIn.status).toBe(200);
    expect((await signedIn.json()).user).toEqual(registered.user);
    const badPassword = await authSessionPost(post('auth/session', {
      mode: 'signin', email: 'sql-auth@example.test', password: 'WrongPassword!',
    }));
    expect(badPassword.status).toBe(401);
    await expect(store.updateProfileDisplayName(registered.user.id, 'Renamed Account'))
      .resolves.toMatchObject({ display_name: 'Renamed Account' });

    await client.exec(`
      CREATE ROLE browser_test;
      GRANT USAGE ON SCHEMA auth, public TO browser_test;
      GRANT SELECT ON profiles, profile_credentials TO browser_test;
    `);
    await client.transaction(async (tx) => {
      await tx.query("SELECT set_config('request.jwt.claim.sub', $1, true)", [registered.user.id]);
      await tx.exec('SET LOCAL ROLE browser_test');
      expect((await tx.query('SELECT id FROM profiles')).rows).toEqual([{ id: registered.user.id }]);
      expect((await tx.query('SELECT user_id FROM profile_credentials')).rows).toEqual([]);
    });
  });

  it('persists Stripe and Google Play lifecycle events with provider-scoped deduplication', async () => {
    vi.stubEnv('STRIPE_WEBHOOK_SECRET', webhookSecret);
    vi.stubEnv('GOOGLE_PLAY_PUBSUB_VERIFICATION_TOKEN', playToken);
    const stripe = await account('sql-stripe');
    const play = await account('sql-play');
    await store.updateSubscription(play.id, {
      provider: 'google_play', provider_sub_id: 'play-token-test-only', tier: 'pro',
    });
    const purchase = {
      subscription: 'sub_sql', customer: 'cus_sql', metadata: { user_id: stripe.id, tier: 'premium' },
    };
    const checkoutResults = await Promise.all([
      stripeEvent('event-shared', 'checkout.session.completed', purchase),
      stripeEvent('event-shared', 'checkout.session.completed', purchase),
    ]);
    expect(checkoutResults.map((res) => res.status)).toEqual([200, 200]);
    const deliveries = await Promise.all(checkoutResults.map((res) => res.json()));
    expect(deliveries.map((delivery) => delivery.duplicate).sort()).toEqual([false, true]);
    expect(await store.findSubscriptionByProviderSub('stripe', 'sub_sql')).toMatchObject({
      tier: 'premium', provider_customer_id: 'cus_sql', price_cents: 999, status: 'active',
    });
    expect((await store.getAccountOverview(stripe.id)).invoices).toEqual([
      expect.objectContaining({ amount_cents: 999, status: 'paid' }),
    ]);

    const failed = await stripeEvent('stripe-past-due', 'invoice.payment_failed', { subscription: 'sub_sql' });
    expect(failed.status).toBe(200);
    expect(await store.getOrCreateSubscription(stripe.id)).toMatchObject({ status: 'past_due' });
    const canceled = await stripeEvent('stripe-canceled', 'customer.subscription.deleted', { id: 'sub_sql' });
    expect(canceled.status).toBe(200);
    expect(await store.getOrCreateSubscription(stripe.id)).toMatchObject({
      tier: 'free', status: 'canceled', price_cents: 0,
    });

    const playEvent = (messageId: string, notificationType: number) => playWebhookPost(post('webhooks/google-play', {
      message: { messageId, data: Buffer.from(JSON.stringify({
        subscriptionNotification: {
          notificationType, purchaseToken: 'play-token-test-only', subscriptionId: 'tetherpane_ultra',
        },
      })).toString('base64') },
    }, { authorization: `Bearer ${playToken}` }));

    expect(await (await playEvent('event-shared', 2)).json()).toMatchObject({ duplicate: false });
    expect(await store.getOrCreateSubscription(play.id)).toMatchObject({ tier: 'ultra', status: 'active' });
    expect(await (await playEvent('event-shared', 2)).json()).toMatchObject({ duplicate: true });
    expect(await (await playEvent('play-canceled', 12)).json()).toMatchObject({ duplicate: false });
    expect(await store.getOrCreateSubscription(play.id)).toMatchObject({ tier: 'free', status: 'canceled' });
    const ledger = await db.select().from(schema.billingWebhookEvents)
      .where(eq(schema.billingWebhookEvents.externalEventId, 'event-shared'));
    expect(ledger.map((row) => row.provider).sort()).toEqual(['google_play', 'stripe']);
    expect(ledger.map((row) => row.payload)).toEqual([{}, {}]);

    await store.deleteAccountCascade(stripe.id);
    const late = await stripeEvent('stripe-late', 'checkout.session.completed', purchase);
    expect(late.status).toBe(200);
    expect((await late.json()).duplicate).toBe(false);
    expect(await store.findSubscriptionByProviderSub('stripe', 'sub_sql')).toBeNull();
  });

  it('rolls back webhook claims and writes together so delivery can be retried', async () => {
    const owner = await account('sql-webhook-rollback');
    const event = { provider: 'stripe', external_event_id: 'rollback', event_type: 'test' } as const;
    await expect(store.processWebhookEvent(event, async (transaction) => {
      await transaction.updateSubscription(owner.id, { tier: 'pro' }, { recordInvoice: true });
      throw new Error('Simulated failure after subscription update');
    })).rejects.toThrow('Simulated failure');
    expect(await store.getAccountOverview(owner.id)).toMatchObject({ subscription: { tier: 'free' }, invoices: [] });
    expect(await store.processWebhookEvent(event, (transaction) => transaction.updateSubscription(owner.id, {
      tier: 'premium',
    }))).toMatchObject({ inserted: true, value: { tier: 'premium' } });
    expect(await store.recordWebhookEventIfNew(event)).toEqual({ inserted: false });
  });

  it.each([
    ['free', 1], ['pro', 2], ['premium', 5], ['ultra', 10],
  ] as const)('atomically enforces the %s cap of %i hosts', async (tier, cap) => {
    const owner = await account(`sql-hosts-${tier}`, tier);
    const secondStore = createPostgresStore(drizzle(client));
    const results = await Promise.allSettled(Array.from({ length: cap + 3 }, (_, i) =>
      (i % 2 === 0 ? store : secondStore).registerHost(owner.id, hostInput(`${tier}-${i}`)),
    ));
    const successful = results.filter((result) => result.status === 'fulfilled');
    expect(successful).toHaveLength(cap);
    expect(results.filter((result) => result.status === 'rejected').map((result) => result.reason))
      .toEqual(Array.from({ length: 3 }, () => expect.objectContaining({
        code: 'tier_pc_limit_reached', statusCode: 403,
      })));
    const hostRows = await db.select().from(schema.hosts).where(eq(schema.hosts.userId, owner.id));
    expect(hostRows).toHaveLength(cap);
    const first = successful[0].value.host;
    const renewed = await secondStore.registerHost(owner.id, {
      ...hostInput('unused'), hardware_fp_hash: first.hardware_fp_hash, name: 'Renamed', monitors_count: 3,
    });
    expect(renewed.host).toMatchObject({ id: first.id, name: 'Renamed', monitors_count: 3 });
    expect((await secondStore.getAccountOverview(owner.id)).caps).toMatchObject({ used_pcs: cap, max_pcs: cap });
  });

  it('pairs devices, enforces Device Lock, and terminates pending and active sessions on revocation', async () => {
    const owner = await account('sql-device');
    const { host } = await store.registerHost(owner.id, hostInput('device'));
    const input = deviceInput(host.id, 'device');
    const device = await store.registerDevice(owner.id, input);
    await expect(store.registerDevice(owner.id, { ...input, device_name: 'Renamed tablet' }))
      .resolves.toMatchObject({ id: device.id, host_id: host.id, device_name: 'Renamed tablet' });
    const target = { host_id: host.id, client_device_id: device.id, preferred_region: 'sin' };
    await expect(store.createRelaySession(owner.id, target))
      .rejects.toMatchObject({ code: 'plan_gated_relay', statusCode: 403 });

    await store.updateSubscription(owner.id, { tier: 'pro' });
    await expect(store.setDeviceLock(owner.id, device.id, true))
      .rejects.toMatchObject({ code: 'plan_gated_device_lock', statusCode: 403 });
    const pro = await store.createRelaySession(owner.id, target);
    await store.updateSubscription(owner.id, { tier: 'premium' });
    expect(await store.setDeviceLock(owner.id, device.id, true)).toMatchObject({ device_lock_enforced: true });
    await expect(store.createRelaySession(owner.id, { ...target, client_public_key_fp: 'wrong_key' }))
      .rejects.toMatchObject({ code: 'device_lock_mismatch', statusCode: 403 });
    const premium = await store.createRelaySession(owner.id, { ...target, client_public_key_fp: input.public_key_fp });
    expect(await store.setDeviceLock(owner.id, device.id, false)).toMatchObject({ device_lock_enforced: false });
    await store.updateSubscription(owner.id, { tier: 'ultra' });
    const ultra = await store.createRelaySession(owner.id, target);
    const [pending] = await db.insert(schema.relaySessions).values({
      userId: owner.id, hostId: host.id, clientDeviceId: device.id, status: 'pending',
    }).returning();

    const rows = await db.select().from(schema.relaySessions).where(eq(schema.relaySessions.userId, owner.id));
    const priorities = new Map(rows.map((row) => [row.id, row.priority]));
    expect([priorities.get(pro.session.id), priorities.get(premium.session.id), priorities.get(ultra.session.id)])
      .toEqual([1, 2, 3]);
    const revoked = await store.revokeDevice(owner.id, device.id, 'lost');
    expect(revoked.device.status).toBe('revoked');
    expect(revoked.terminated_session_ids.sort())
      .toEqual([pro.session.id, premium.session.id, ultra.session.id, pending.id].sort());
    const closed = await db.select().from(schema.relaySessions).where(eq(schema.relaySessions.userId, owner.id));
    expect(closed).toEqual(expect.arrayContaining(rows.map((row) =>
      expect.objectContaining({ id: row.id, status: 'closed', endedAt: expect.any(Date) }),
    )));
    await expect(store.createRelaySession(owner.id, target)).rejects.toMatchObject({ code: 'device_revoked' });
    await expect(store.registerDevice(owner.id, input)).rejects.toMatchObject({ code: 'device_revoked' });
    expect((await store.getAccountOverview(owner.id)).active_relay_sessions).toBe(0);
    expect(await store.getRecentAuditEvents(owner.id)).toContainEqual(
      expect.objectContaining({ event_type: 'device.revoked', client_device_id: device.id }),
    );
  });

  it('persists KVM mesh links and rotates Ed25519 host entitlements', async () => {
    const owner = await account('sql-kvm', 'pro');
    const source = await store.registerHost(owner.id, hostInput('source'));
    const target = await store.registerHost(owner.id, hostInput('target'));
    expect(await store.getKvmMesh(owner.id)).toMatchObject({ mesh: { enabled: false }, peers: [] });
    const peer = { source_host_id: source.host.id, target_host_id: target.host.id, edge: 'right' } as const;
    const input = { enabled: true, clipboard_sync_enabled: false, peers: [peer] };
    const mesh = await store.updateKvmMesh(owner.id, input);
    expect(await store.getKvmMesh(owner.id)).toEqual(mesh);
    await expect(store.updateKvmMesh(owner.id, { ...input, peers: [peer, peer] }))
      .rejects.toMatchObject({ code: 'kvm_edge_collision', statusCode: 409 });
    expect(await store.getKvmMesh(owner.id)).toEqual(mesh);
    await expect(store.issueEntitlementTicket(owner.id, source.host.id, 'wrong'))
      .rejects.toMatchObject({ code: 'hardware_fingerprint_mismatch', statusCode: 403 });
    const replacement = await store.issueEntitlementTicket(owner.id, source.host.id, source.host.hardware_fp_hash);
    expect(replacement.id).not.toBe(source.entitlement_ticket.id);
    expect(verifyEntitlementTicket(replacement)).toEqual({ valid: true });
    const tickets = await db.select().from(schema.entitlementTickets)
      .where(eq(schema.entitlementTickets.hostId, source.host.id));
    expect(tickets).toEqual(expect.arrayContaining([
      expect.objectContaining({ id: source.entitlement_ticket.id, revokedAt: expect.any(Date) }),
      expect.objectContaining({ id: replacement.id, signatureEd25519: replacement.signature_ed25519, revokedAt: null }),
    ]));
    await store.updateSubscription(owner.id, { tier: 'free' }, { revokeStaleEntitlements: true });
    const stale = await db.select().from(schema.entitlementTickets).where(eq(schema.entitlementTickets.id, replacement.id));
    expect(stale[0].revokedAt).toBeInstanceOf(Date);
    await expect(store.getKvmMesh(owner.id)).rejects.toMatchObject({ code: 'plan_gated_kvm', statusCode: 403 });
    expect(await store.deleteHost(owner.id, target.host.id)).toEqual({ deleted: true });
    expect(await db.select().from(schema.kvmPeerLinks).where(eq(schema.kvmPeerLinks.meshId, mesh.mesh.id))).toEqual([]);
  });

  it('isolates tenants and cascades GDPR deletion through every user-owned table', async () => {
    const alice = await account('sql-gdpr-a', 'pro');
    const bob = await account('sql-gdpr-b', 'pro');
    await db.insert(schema.profileCredentials).values({ userId: alice.id, passwordHash: 'test-credential' });
    const { host } = await store.registerHost(alice.id, hostInput('gdpr-a'));
    const { host: secondHost } = await store.registerHost(alice.id, hostInput('gdpr-b'));
    const device = await store.registerDevice(alice.id, deviceInput(host.id, 'gdpr'));
    const { session } = await store.createRelaySession(alice.id, {
      host_id: host.id, client_device_id: device.id, preferred_region: 'sin',
    });
    await store.updateSubscription(alice.id, {
      provider: 'stripe', provider_sub_id: 'sub_gdpr', tier: 'pro',
    }, { recordInvoice: true });
    await store.updateKvmMesh(alice.id, {
      enabled: true, clipboard_sync_enabled: true,
      peers: [{ source_host_id: host.id, target_host_id: secondHost.id, edge: 'left' }],
    });

    expect(await store.getAccountOverview(bob.id)).toMatchObject({
      hosts: [], devices: [], invoices: [], active_relay_sessions: 0,
    });
    expect(await store.getRecentAuditEvents(bob.id)).toEqual([]);
    expect(await store.getKvmMesh(bob.id)).toMatchObject({ peers: [] });
    expect(await store.getDevice(bob.id, device.id)).toBeNull();
    await expect(store.registerDevice(bob.id, deviceInput(host.id, 'foreign'))).rejects.toMatchObject({ statusCode: 404 });
    await expect(store.issueEntitlementTicket(bob.id, host.id, host.hardware_fp_hash))
      .rejects.toMatchObject({ code: 'host_not_found' });
    await expect(store.revokeDevice(bob.id, device.id, 'foreign')).rejects.toMatchObject({ code: 'device_not_found' });

    const values = [alice.id, host.id];
    await client.query(`INSERT INTO pairing_invites (user_id,host_id,nonce_hash,host_public_key,expires_at)
      VALUES ($1,$2,'hash','key',now() + interval '1 hour')`, values);
    await client.query(`INSERT INTO virtual_display_profiles (user_id,host_id,width,height,refresh_hz)
      VALUES ($1,$2,1920,1080,60)`, values);
    await client.query(`INSERT INTO personal_voice_slots (user_id,host_id,slot_name,embedding_sha256)
      VALUES ($1,$2,'default','hash')`, values);
    await client.query(`INSERT INTO workflow_graphs (user_id,host_id,name) VALUES ($1,$2,'workflow')`, values);
    const conversation = await client.query<{ id: string }>(`
      INSERT INTO conversations (user_id,host_id,title) VALUES ($1,$2,'title') RETURNING id`, values);
    const conversationValues = [alice.id, conversation.rows[0].id];
    await client.query(`INSERT INTO conversation_messages (user_id,conversation_id,role)
      VALUES ($1,$2,'user')`, conversationValues);
    await client.query(`INSERT INTO media_upload_sessions
      (user_id,conversation_id,file_name,mime_type,total_bytes,expires_at)
      VALUES ($1,$2,'file','image/png',100,now() + interval '1 hour')`, conversationValues);

    const ownedTables = [
      'subscriptions', 'hosts', 'client_devices', 'pairing_invites', 'entitlement_tickets', 'relay_sessions',
      'virtual_display_profiles', 'kvm_meshes', 'kvm_peer_links', 'audit_events', 'conversations',
      'conversation_messages', 'personal_voice_slots', 'media_upload_sessions', 'workflow_graphs', 'invoices',
      'profile_credentials',
    ];
    const countOwned = async (table: string) => (await client.query<{ count: number }>(
      `SELECT count(*)::int AS count FROM "${table}" WHERE user_id=$1`, [alice.id],
    )).rows[0].count;
    for (const table of ownedTables) expect(await countOwned(table), table).toBeGreaterThan(0);

    expect(await store.deleteAccountCascade(alice.id)).toEqual({
      deleted: true,
      provider: 'stripe',
      provider_sub_id: 'sub_gdpr',
      terminated_session_ids: [session.id],
      wiped_counts: { hosts: 2, devices: 1, entitlements: 2, relay_sessions: 1, kvm_links: 1 },
    });
    expect(await store.getProfileById(alice.id)).toBeNull();
    for (const table of ownedTables) expect(await countOwned(table), table).toBe(0);
    expect(await store.getProfileById(bob.id)).toMatchObject({ id: bob.id });
    expect(await store.getKvmMesh(bob.id)).toMatchObject({ mesh: { user_id: bob.id } });
    await expect(store.deleteAccountCascade(alice.id)).rejects.toMatchObject({ code: 'not_found', statusCode: 404 });
  });
});
