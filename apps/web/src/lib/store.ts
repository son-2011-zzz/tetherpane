import crypto from 'node:crypto';
import fs from 'node:fs';
import { getPostgresDb } from '@/db';
import { createPostgresStore } from './postgres-store';
import { hashPassword, type SignedEntitlementTicket } from './crypto';
import { buildAccountOverview, signHostEntitlement, validateKvmPeers, validateRelayDevice } from './store-rules';
import { TIER_SPECS, type SubscriptionTier } from './tiers';
import { StoreError } from './store-contract';
import type {
  TetherPaneStore,
  ProfileRecord,
  SubscriptionRecord,
  HostRecord,
  ClientDeviceRecord,
  RelaySessionRecord,
  KvmMeshRecord,
  KvmPeerLinkRecord,
  InvoiceRecord,
  AuditEventRecord,
  SubscriptionPatch,
  SubscriptionUpdateOptions,
  WebhookResult,
  UserSessionInput,
  WebhookEventInput,
  HostRegistration,
  DeviceRegistration,
  RelaySessionInput,
  KvmMeshInput,
} from './store-contract';

export * from './store-contract';
export { createPostgresStore, PostgresTetherPaneStore } from './postgres-store';

export const DEMO_USER_ID = '11111111-1111-4111-8111-111111111111';
export const DEMO_USER_EMAIL = 'alex@tetherpane.com';
export const DEMO_USER_PASSWORD = 'TetherPaneDemo2026!';

interface MemorySnapshot {
  profiles: ProfileRecord[];
  subscriptions: SubscriptionRecord[];
  webhookEvents: Array<{
    id: string;
    provider: 'stripe' | 'google_play';
    external_event_id: string;
    event_type: string;
    payload?: Record<string, unknown>;
    processed_at: string;
  }>;
  hosts: HostRecord[];
  devices: ClientDeviceRecord[];
  entitlements: Array<SignedEntitlementTicket & { revoked_at: string | null }>;
  relaySessions: RelaySessionRecord[];
  kvmMeshes: KvmMeshRecord[];
  kvmPeerLinks: KvmPeerLinkRecord[];
  invoices: InvoiceRecord[];
  auditEvents: AuditEventRecord[];
}

function buildInitialSeed(): MemorySnapshot {
  const now = new Date().toISOString();
  const nextMonth = new Date(Date.now() + 30 * 24 * 3600 * 1000).toISOString();
  const hostId = '22222222-2222-4222-8222-222222222222';
  const dev1Id = '33333333-3333-4333-8333-333333333333';
  const dev2Id = '44444444-4444-4444-8444-444444444444';
  const meshId = '55555555-5555-4555-8555-555555555555';

  return {
    profiles: [
      {
        id: DEMO_USER_ID,
        email: DEMO_USER_EMAIL,
        display_name: 'Alex Rivera',
        auth_provider: 'email',
        password_hash: hashPassword(DEMO_USER_PASSWORD),
        deleted_at: null,
        created_at: now,
        updated_at: now,
      },
    ],
    subscriptions: [
      {
        id: '66666666-6666-4666-8666-666666666666',
        user_id: DEMO_USER_ID,
        tier: 'pro',
        provider: 'stripe',
        provider_customer_id: 'cus_demo_tetherpane',
        provider_sub_id: 'sub_demo_pro_001',
        status: 'active',
        price_cents: 499,
        currency: 'usd',
        current_period_end: nextMonth,
        created_at: now,
        updated_at: now,
      },
    ],
    webhookEvents: [],
    hosts: [
      {
        id: hostId,
        user_id: DEMO_USER_ID,
        name: 'Studio-Workstation-Win11',
        hardware_fp_hash: 'hwfp_a91f0b2c4e10d881',
        os_platform: 'windows',
        app_version: '0.1.0',
        monitors_count: 2,
        vdd_installed: true,
        uac_service_enabled: true,
        relay_online: true,
        last_seen_at: now,
        created_at: now,
        updated_at: now,
      },
    ],
    devices: [
      {
        id: dev1Id,
        user_id: DEMO_USER_ID,
        host_id: hostId,
        device_name: 'Pixel 9 Pro Tablet',
        platform: 'android',
        public_key_fp: 'ed25519_4f77a9e01c8b9912',
        device_lock_enforced: false,
        status: 'active',
        revoked_at: null,
        last_seen_at: now,
        created_at: now,
        updated_at: now,
      },
      {
        id: dev2Id,
        user_id: DEMO_USER_ID,
        host_id: hostId,
        device_name: 'Galaxy S25 Ultra',
        platform: 'android',
        public_key_fp: 'ed25519_d201c847bb320041',
        device_lock_enforced: false,
        status: 'active',
        revoked_at: null,
        last_seen_at: now,
        created_at: now,
        updated_at: now,
      },
    ],
    entitlements: [],
    relaySessions: [],
    kvmMeshes: [
      {
        id: meshId,
        user_id: DEMO_USER_ID,
        enabled: true,
        clipboard_sync_enabled: true,
        created_at: now,
        updated_at: now,
      },
    ],
    kvmPeerLinks: [],
    invoices: [
      {
        id: 'inv_demo_001',
        user_id: DEMO_USER_ID,
        amount_cents: 499,
        currency: 'usd',
        status: 'paid',
        description: 'TetherPane Pro — Monthly Subscription',
        created_at: now,
      },
    ],
    auditEvents: [
      {
        id: crypto.randomUUID(),
        user_id: DEMO_USER_ID,
        host_id: hostId,
        client_device_id: null,
        event_type: 'host.registered',
        metadata: { name: 'Studio-Workstation-Win11' },
        created_at: now,
      },
    ],
  };
}

export class MemoryTetherPaneStore implements TetherPaneStore {
  private state: MemorySnapshot;
  private persistPath: string | null;

  constructor() {
    this.persistPath = process.env.TETHERPANE_DEV_STORE_FILE || null;
    if (this.persistPath && fs.existsSync(this.persistPath)) {
      try {
        this.state = JSON.parse(fs.readFileSync(this.persistPath, 'utf8')) as MemorySnapshot;
        for (const event of this.state.webhookEvents) event.payload = {};
        return;
      } catch {
        // Fallback to clean seed if corrupted
      }
    }
    this.state = buildInitialSeed();
  }

  private persist(): void {
    if (!this.persistPath) return;
    try {
      fs.writeFileSync(this.persistPath, JSON.stringify(this.state, null, 2), 'utf8');
    } catch {
      // Ignore dev persistence write errors
    }
  }

  resetForTests(): void {
    this.state = buildInitialSeed();
  }

  async getProfileById(userId: string): Promise<ProfileRecord | null> {
    return this.state.profiles.find((p) => p.id === userId && !p.deleted_at) ?? null;
  }

  async getProfileByEmail(email: string): Promise<ProfileRecord | null> {
    const lower = email.toLowerCase();
    return (
      this.state.profiles.find((p) => p.email.toLowerCase() === lower && !p.deleted_at) ?? null
    );
  }

  async upsertUserSession(input: UserSessionInput): Promise<{ user: ProfileRecord; subscription: SubscriptionRecord }> {
    const email = input.email.toLowerCase();
    const existing = this.state.profiles.find((profile) => input.id === profile.id && !profile.deleted_at) ??
      this.state.profiles.find((profile) => email === profile.email && !profile.deleted_at);
    const now = new Date().toISOString();

    if (existing) {
      if (input.createOnly) {
        throw new StoreError('email_exists', 409, 'An account with this email already exists.');
      }
      if (input.display_name) existing.display_name = input.display_name;
      existing.updated_at = now;
      const sub = await this.getOrCreateSubscription(existing.id, input.initial_tier ?? 'free');
      this.persist();
      return { user: existing, subscription: sub };
    }

    const user: ProfileRecord = {
      id: input.id ?? crypto.randomUUID(),
      email,
      display_name: input.display_name ?? input.email.split('@')[0],
      auth_provider: input.auth_provider,
      password_hash: input.password_hash,
      deleted_at: null,
      created_at: now,
      updated_at: now,
    };
    this.state.profiles.push(user);
    const sub = await this.getOrCreateSubscription(user.id, input.initial_tier ?? 'free');
    this.persist();
    return { user, subscription: sub };
  }

  async updateProfileDisplayName(userId: string, displayName: string): Promise<ProfileRecord> {
    const user = await this.getProfileById(userId);
    if (!user) throw new StoreError('not_found', 404, 'Account not found');
    user.display_name = displayName;
    user.updated_at = new Date().toISOString();
    this.persist();
    return user;
  }

  async getOrCreateSubscription(
    userId: string,
    defaultTier: SubscriptionTier = 'free',
  ): Promise<SubscriptionRecord> {
    const found = this.state.subscriptions.find((s) => s.user_id === userId);
    if (found) return found;

    const now = new Date().toISOString();
    const spec = TIER_SPECS[defaultTier];
    const sub: SubscriptionRecord = {
      id: crypto.randomUUID(),
      user_id: userId,
      tier: defaultTier,
      provider: defaultTier === 'free' ? 'none' : 'stripe',
      provider_customer_id: null,
      provider_sub_id: null,
      status: 'active',
      price_cents: spec.priceCents,
      currency: 'usd',
      current_period_end:
        defaultTier === 'free' ? null : new Date(Date.now() + 30 * 24 * 3600 * 1000).toISOString(),
      created_at: now,
      updated_at: now,
    };
    this.state.subscriptions.push(sub);
    this.persist();
    return sub;
  }

  async updateSubscription(
    userId: string,
    patch: SubscriptionPatch,
    options?: SubscriptionUpdateOptions,
  ): Promise<SubscriptionRecord> {
    if (!await this.getProfileById(userId)) throw new StoreError('not_found', 404, 'Account not found');
    const sub = await this.getOrCreateSubscription(userId);
    const prevTier = sub.tier;
    Object.assign(sub, patch, { updated_at: new Date().toISOString() });
    if (patch.tier && patch.price_cents === undefined) {
      sub.price_cents = TIER_SPECS[patch.tier].priceCents;
    }

    if (options?.revokeStaleEntitlements || (patch.tier && patch.tier !== prevTier)) {
      const revokedAt = new Date().toISOString();
      for (const ticket of this.state.entitlements) {
        if (ticket.user_id === userId && !ticket.revoked_at) {
          ticket.revoked_at = revokedAt;
        }
      }
    }

    if (options?.recordInvoice && sub.price_cents > 0) {
      this.state.invoices.unshift({
        id: `inv_${crypto.randomBytes(4).toString('hex')}`,
        user_id: userId,
        amount_cents: sub.price_cents,
        currency: sub.currency,
        status: 'paid',
        description: `TetherPane ${TIER_SPECS[sub.tier].name} — Subscription`,
        created_at: new Date().toISOString(),
      });
    }

    this.recordAudit(userId, 'subscription.updated', {
      tier: sub.tier,
      status: sub.status,
      provider: sub.provider,
    });
    this.persist();
    return sub;
  }

  async findSubscriptionByProviderSub(
    provider: 'stripe' | 'google_play',
    providerSubId: string,
  ): Promise<SubscriptionRecord | null> {
    return (
      this.state.subscriptions.find(
        (s) => s.provider === provider && s.provider_sub_id === providerSubId,
      ) ?? null
    );
  }

  async recordWebhookEventIfNew(input: WebhookEventInput): Promise<{ inserted: boolean }> {
    const exists = this.state.webhookEvents.some(
      (e) => e.provider === input.provider && e.external_event_id === input.external_event_id,
    );
    if (exists) {
      return { inserted: false };
    }
    this.state.webhookEvents.push({
      id: crypto.randomUUID(),
      provider: input.provider,
      external_event_id: input.external_event_id,
      event_type: input.event_type,
      payload: {},
      processed_at: new Date().toISOString(),
    });
    this.persist();
    return { inserted: true };
  }

  async processWebhookEvent<T>(
    input: WebhookEventInput,
    apply: (store: TetherPaneStore) => Promise<T>,
  ): Promise<WebhookResult<T>> {
    const { inserted } = await this.recordWebhookEventIfNew(input);
    if (!inserted) return { inserted: false };
    try {
      return { inserted: true, value: await apply(this) };
    } catch (error) {
      this.state.webhookEvents = this.state.webhookEvents.filter((event) =>
        event.provider !== input.provider || event.external_event_id !== input.external_event_id,
      );
      this.persist();
      throw error;
    }
  }

  async getRecentAuditEvents(userId: string): Promise<AuditEventRecord[]> {
    return this.state.auditEvents.filter((event) => event.user_id === userId).slice(0, 20);
  }

  async getAccountOverview(userId: string) {
    const profile = await this.getProfileById(userId);
    if (!profile) {
      throw new StoreError('not_found', 404, 'Account not found');
    }
    const subscription = await this.getOrCreateSubscription(userId);
    const hosts = this.state.hosts.filter((h) => h.user_id === userId);
    const devices = this.state.devices.filter((d) => d.user_id === userId);
    const invoices = this.state.invoices.filter((i) => i.user_id === userId);
    const activeRelaySessions = this.state.relaySessions.filter(
      (s) => s.user_id === userId && s.status !== 'closed',
    );
    return buildAccountOverview(profile, subscription, hosts, devices, invoices, activeRelaySessions.length);
  }

  async registerHost(
    userId: string,
    input: HostRegistration,
  ): Promise<{ host: HostRecord; entitlement_ticket: SignedEntitlementTicket }> {
    const profile = await this.getProfileById(userId);
    if (!profile) throw new StoreError('not_found', 404, 'Account not found');
    const sub = await this.getOrCreateSubscription(userId);
    const tierSpec = TIER_SPECS[sub.tier];
    const now = new Date().toISOString();

    const userHosts = this.state.hosts.filter((h) => h.user_id === userId);
    let host = userHosts.find((h) => h.hardware_fp_hash === input.hardware_fp_hash);

    if (host) {
      host.name = input.name;
      host.app_version = input.app_version;
      host.monitors_count = input.monitors_count ?? host.monitors_count;
      host.vdd_installed = input.vdd_installed ?? host.vdd_installed;
      host.last_seen_at = now;
      host.updated_at = now;
    } else {
      if (userHosts.length >= tierSpec.maxPcs) {
        throw new StoreError(
          'tier_pc_limit_reached',
          403,
          `Your ${tierSpec.name} plan allows up to ${tierSpec.maxPcs} linked Windows PC${tierSpec.maxPcs === 1 ? '' : 's'}. Upgrade your plan or unlink an existing PC.`,
        );
      }
      host = {
        id: crypto.randomUUID(),
        user_id: userId,
        name: input.name,
        hardware_fp_hash: input.hardware_fp_hash,
        os_platform: 'windows',
        app_version: input.app_version,
        monitors_count: input.monitors_count ?? 1,
        vdd_installed: input.vdd_installed ?? false,
        uac_service_enabled: false,
        relay_online: tierSpec.allowRelay,
        last_seen_at: now,
        created_at: now,
        updated_at: now,
      };
      this.state.hosts.push(host);
    }

    const ticket = await this.issueEntitlementTicket(userId, host.id, host.hardware_fp_hash);
    this.recordAudit(userId, 'host.registered', { host_id: host.id, name: host.name }, host.id);
    this.persist();
    return { host, entitlement_ticket: ticket };
  }

  async deleteHost(userId: string, hostId: string): Promise<{ deleted: boolean }> {
    const idx = this.state.hosts.findIndex((h) => h.id === hostId && h.user_id === userId);
    if (idx === -1) throw new StoreError('not_found', 404, 'Host not found');
    this.state.hosts.splice(idx, 1);
    this.state.kvmPeerLinks = this.state.kvmPeerLinks.filter(
      (l) => l.source_host_id !== hostId && l.target_host_id !== hostId,
    );
    this.state.entitlements = this.state.entitlements.filter((ticket) => ticket.host_id !== hostId);
    this.state.relaySessions = this.state.relaySessions.filter((session) => session.host_id !== hostId);
    for (const device of this.state.devices) {
      if (device.host_id === hostId) device.host_id = null;
    }
    for (const event of this.state.auditEvents) {
      if (event.host_id === hostId) event.host_id = null;
    }
    this.recordAudit(userId, 'host.unlinked', { host_id: hostId });
    this.persist();
    return { deleted: true };
  }

  async issueEntitlementTicket(
    userId: string,
    hostId: string,
    hardwareFpHash: string,
  ): Promise<SignedEntitlementTicket> {
    const host = this.state.hosts.find((h) => h.id === hostId && h.user_id === userId);
    if (!host) {
      throw new StoreError('host_not_found', 404, 'Linked Windows host not found');
    }
    if (host.hardware_fp_hash !== hardwareFpHash) {
      throw new StoreError(
        'hardware_fingerprint_mismatch',
        403,
        'Hardware fingerprint does not match the registered host.',
      );
    }

    const sub = await this.getOrCreateSubscription(userId);
    const issuedAt = new Date();
    const signed = signHostEntitlement(host, sub, issuedAt);
    for (const ticket of this.state.entitlements) {
      if (ticket.host_id === host.id && !ticket.revoked_at) ticket.revoked_at = signed.issued_at;
    }
    this.state.entitlements.push({ ...signed, revoked_at: null });
    host.last_seen_at = issuedAt.toISOString();
    this.persist();
    return signed;
  }

  async registerDevice(
    userId: string,
    input: DeviceRegistration,
  ): Promise<ClientDeviceRecord> {
    const profile = await this.getProfileById(userId);
    if (!profile) throw new StoreError('not_found', 404, 'Account not found');
    const now = new Date().toISOString();

    const existing = this.state.devices.find(
      (d) => d.user_id === userId && d.public_key_fp === input.public_key_fp,
    );
    if (existing) {
      if (existing.status === 'revoked') {
        throw new StoreError(
          'device_revoked',
          403,
          'This device key was revoked. Pair again with a newly rotated key.',
        );
      }
      existing.device_name = input.device_name;
      existing.last_seen_at = now;
      existing.updated_at = now;
      this.persist();
      return existing;
    }

    if (input.host_id && !this.state.hosts.some((host) => host.user_id === userId && host.id === input.host_id)) {
      throw new StoreError('host_not_found', 404, 'Linked Windows host not found');
    }
    const device: ClientDeviceRecord = {
      id: crypto.randomUUID(),
      user_id: userId,
      host_id: input.host_id ?? null,
      device_name: input.device_name,
      platform: input.platform,
      public_key_fp: input.public_key_fp,
      device_lock_enforced: false,
      status: 'active',
      revoked_at: null,
      last_seen_at: now,
      created_at: now,
      updated_at: now,
    };
    this.state.devices.push(device);
    this.recordAudit(userId, 'device.registered', { device_name: device.device_name }, null, device.id);
    this.persist();
    return device;
  }

  async getDevice(userId: string, deviceId: string): Promise<ClientDeviceRecord | null> {
    return this.state.devices.find((d) => d.id === deviceId && d.user_id === userId) ?? null;
  }

  async setDeviceLock(
    userId: string,
    deviceId: string,
    enabled: boolean,
  ): Promise<ClientDeviceRecord> {
    const sub = await this.getOrCreateSubscription(userId);
    const spec = TIER_SPECS[sub.tier];
    if (!spec.allowDeviceLock) {
      throw new StoreError(
        'plan_gated_device_lock',
        403,
        'Hardware-bound Device Lock requires Premium ($9.99/mo) or Ultra ($19.90/mo).',
      );
    }

    const device = await this.getDevice(userId, deviceId);
    if (!device) {
      throw new StoreError('device_not_found', 404, 'Client device not found');
    }
    if (device.status === 'revoked') {
      throw new StoreError(
        'device_revoked',
        403,
        'Revoked devices cannot be modified. Re-pair with a fresh QR invite.',
      );
    }

    device.device_lock_enforced = enabled;
    device.updated_at = new Date().toISOString();
    this.recordAudit(userId, 'device.lock_toggled', { enabled }, null, device.id);
    this.persist();
    return device;
  }

  async revokeDevice(
    userId: string,
    deviceId: string,
    reason: string,
  ): Promise<{ device: ClientDeviceRecord; terminated_session_ids: string[] }> {
    const device = await this.getDevice(userId, deviceId);
    if (!device) {
      throw new StoreError('device_not_found', 404, 'Client device not found');
    }
    const now = new Date().toISOString();
    device.status = 'revoked';
    device.revoked_at = now;
    device.updated_at = now;

    const terminated: string[] = [];
    for (const session of this.state.relaySessions) {
      if (
        session.user_id === userId &&
        session.client_device_id === deviceId &&
        session.status !== 'closed'
      ) {
        session.status = 'closed';
        session.ended_at = now;
        terminated.push(session.id);
      }
    }

    this.recordAudit(
      userId,
      'device.revoked',
      { reason, terminated_sessions: terminated.length },
      null,
      device.id,
    );
    this.persist();
    return { device, terminated_session_ids: terminated };
  }

  async createRelaySession(
    userId: string,
    input: RelaySessionInput,
  ): Promise<{ session: RelaySessionRecord; tier: SubscriptionTier }> {
    const sub = await this.getOrCreateSubscription(userId);
    const spec = TIER_SPECS[sub.tier];
    if (!spec.allowRelay) {
      throw new StoreError(
        'plan_gated_relay',
        403,
        'E2EE 4G/5G Cloud Relay requires Pro ($4.99/mo) or higher.',
      );
    }

    const host = this.state.hosts.find((h) => h.id === input.host_id && h.user_id === userId);
    if (!host) {
      throw new StoreError('host_not_found', 404, 'Target Windows host not found');
    }

    const device = await this.getDevice(userId, input.client_device_id);
    if (!device) {
      throw new StoreError('device_not_found', 404, 'Client device not found');
    }
    validateRelayDevice(device, input.client_public_key_fp);

    const now = new Date().toISOString();
    const session: RelaySessionRecord = {
      id: crypto.randomUUID(),
      user_id: userId,
      host_id: host.id,
      client_device_id: device.id,
      region: input.preferred_region,
      transport: 'ws',
      status: 'active',
      started_at: now,
      ended_at: null,
      created_at: now,
    };
    this.state.relaySessions.push(session);
    this.recordAudit(userId, 'relay.session_allocated', { region: session.region }, host.id, device.id);
    this.persist();
    return { session, tier: sub.tier };
  }

  async getKvmMesh(userId: string): Promise<{ mesh: KvmMeshRecord; peers: KvmPeerLinkRecord[] }> {
    const sub = await this.getOrCreateSubscription(userId);
    if (TIER_SPECS[sub.tier].kvmMode === 'none') {
      throw new StoreError(
        'plan_gated_kvm',
        403,
        'Multi-PC KVM sharing requires Pro ($4.99/mo) or higher.',
      );
    }

    let mesh = this.state.kvmMeshes.find((m) => m.user_id === userId);
    if (!mesh) {
      const now = new Date().toISOString();
      mesh = {
        id: crypto.randomUUID(),
        user_id: userId,
        enabled: false,
        clipboard_sync_enabled: true,
        created_at: now,
        updated_at: now,
      };
      this.state.kvmMeshes.push(mesh);
      this.persist();
    }
    const peers = this.state.kvmPeerLinks.filter((p) => p.mesh_id === mesh!.id);
    return { mesh, peers };
  }

  async updateKvmMesh(
    userId: string,
    input: KvmMeshInput,
  ): Promise<{ mesh: KvmMeshRecord; peers: KvmPeerLinkRecord[] }> {
    const sub = await this.getOrCreateSubscription(userId);
    const spec = TIER_SPECS[sub.tier];
    if (spec.kvmMode === 'none') {
      throw new StoreError(
        'plan_gated_kvm',
        403,
        'Multi-PC KVM sharing requires Pro ($4.99/mo) or higher.',
      );
    }

    const userHostIds = new Set(
      this.state.hosts.filter((h) => h.user_id === userId).map((h) => h.id),
    );
    validateKvmPeers(input.peers, userHostIds, spec);

    const { mesh } = await this.getKvmMesh(userId);
    const now = new Date().toISOString();
    mesh.enabled = input.enabled;
    mesh.clipboard_sync_enabled = input.clipboard_sync_enabled;
    mesh.updated_at = now;

    this.state.kvmPeerLinks = this.state.kvmPeerLinks.filter((p) => p.mesh_id !== mesh.id);
    const newPeers: KvmPeerLinkRecord[] = input.peers.map((p) => ({
      id: crypto.randomUUID(),
      user_id: userId,
      mesh_id: mesh.id,
      source_host_id: p.source_host_id,
      target_host_id: p.target_host_id,
      edge: p.edge,
      status: 'active',
      created_at: now,
      updated_at: now,
    }));
    this.state.kvmPeerLinks.push(...newPeers);
    this.persist();
    return { mesh, peers: newPeers };
  }

  async deleteAccountCascade(userId: string): Promise<{
    deleted: true;
    provider_sub_id: string | null;
    provider: 'none' | 'stripe' | 'google_play';
    terminated_session_ids: string[];
    wiped_counts: {
      hosts: number;
      devices: number;
      entitlements: number;
      relay_sessions: number;
      kvm_links: number;
    };
  }> {
    if (!this.state.profiles.some((profile) => profile.id === userId && !profile.deleted_at)) {
      throw new StoreError('not_found', 404, 'Account not found');
    }

    return this.purgeAccountSnapshot(userId);
  }

  private purgeAccountSnapshot(userId: string) {
    const sub = this.state.subscriptions.find((s) => s.user_id === userId) ?? null;
    const activeSessions = this.state.relaySessions.filter(
      (s) => s.user_id === userId && s.status !== 'closed',
    );
    const terminatedSessionIds = activeSessions.map((s) => s.id);

    const wipedCounts = {
      hosts: this.state.hosts.filter((h) => h.user_id === userId).length,
      devices: this.state.devices.filter((d) => d.user_id === userId).length,
      entitlements: this.state.entitlements.filter((e) => e.user_id === userId).length,
      relay_sessions: this.state.relaySessions.filter((s) => s.user_id === userId).length,
      kvm_links: this.state.kvmPeerLinks.filter((l) => l.user_id === userId).length,
    };

    // Cascade delete every table owned by this user
    this.state.profiles = this.state.profiles.filter((p) => p.id !== userId);
    this.state.subscriptions = this.state.subscriptions.filter((s) => s.user_id !== userId);
    this.state.hosts = this.state.hosts.filter((h) => h.user_id !== userId);
    this.state.devices = this.state.devices.filter((d) => d.user_id !== userId);
    this.state.entitlements = this.state.entitlements.filter((e) => e.user_id !== userId);
    this.state.relaySessions = this.state.relaySessions.filter((s) => s.user_id !== userId);
    this.state.kvmMeshes = this.state.kvmMeshes.filter((m) => m.user_id !== userId);
    this.state.kvmPeerLinks = this.state.kvmPeerLinks.filter((l) => l.user_id !== userId);
    this.state.invoices = this.state.invoices.filter((i) => i.user_id !== userId);
    this.state.auditEvents = this.state.auditEvents.filter((a) => a.user_id !== userId);

    this.persist();
    return {
      deleted: true as const,
      provider_sub_id: sub?.provider_sub_id ?? null,
      provider: sub?.provider ?? 'none',
      terminated_session_ids: terminatedSessionIds,
      wiped_counts: wipedCounts,
    };
  }

  private recordAudit(
    userId: string,
    eventType: string,
    metadata: Record<string, unknown>,
    hostId: string | null = null,
    deviceId: string | null = null,
  ) {
    this.state.auditEvents.unshift({
      id: crypto.randomUUID(),
      user_id: userId,
      host_id: hostId,
      client_device_id: deviceId,
      event_type: eventType,
      metadata,
      created_at: new Date().toISOString(),
    });
  }
}

const globalForStore = globalThis as typeof globalThis & {
  __tetherpaneMemoryStore?: MemoryTetherPaneStore;
  __tetherpanePostgresStore?: TetherPaneStore;
};

export function getStore(): TetherPaneStore {
  const db = getPostgresDb();
  if (db) return globalForStore.__tetherpanePostgresStore ??= createPostgresStore(db);
  return globalForStore.__tetherpaneMemoryStore ??= new MemoryTetherPaneStore();
}
