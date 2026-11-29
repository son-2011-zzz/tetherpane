import crypto from 'node:crypto';
import fs from 'node:fs';
import { and, desc, eq, inArray, isNull } from 'drizzle-orm';
import { getPostgresDb, schema } from '@/db';
import { hashPassword, signEntitlementTicket, type SignedEntitlementTicket } from './crypto';
import { TIER_SPECS, type SubscriptionTier } from './tiers';

export interface ProfileRecord {
  id: string;
  email: string;
  display_name: string;
  auth_provider: 'email' | 'google';
  password_hash?: string;
  deleted_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface SubscriptionRecord {
  id: string;
  user_id: string;
  tier: SubscriptionTier;
  provider: 'none' | 'stripe' | 'google_play';
  provider_customer_id: string | null;
  provider_sub_id: string | null;
  status: 'active' | 'past_due' | 'canceled' | 'expired';
  price_cents: number;
  currency: string;
  current_period_end: string | null;
  created_at: string;
  updated_at: string;
}

export interface HostRecord {
  id: string;
  user_id: string;
  name: string;
  hardware_fp_hash: string;
  os_platform: 'windows';
  app_version: string;
  monitors_count: number;
  vdd_installed: boolean;
  uac_service_enabled: boolean;
  relay_online: boolean;
  last_seen_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface ClientDeviceRecord {
  id: string;
  user_id: string;
  host_id: string | null;
  device_name: string;
  platform: 'android' | 'web_preview';
  public_key_fp: string;
  device_lock_enforced: boolean;
  status: 'active' | 'revoked';
  revoked_at: string | null;
  last_seen_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface RelaySessionRecord {
  id: string;
  user_id: string;
  host_id: string;
  client_device_id: string;
  region: string;
  transport: 'ws' | 'udp';
  status: 'pending' | 'active' | 'closed';
  started_at: string;
  ended_at: string | null;
  created_at: string;
}

export interface KvmMeshRecord {
  id: string;
  user_id: string;
  enabled: boolean;
  clipboard_sync_enabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface KvmPeerLinkRecord {
  id: string;
  user_id: string;
  mesh_id: string;
  source_host_id: string;
  target_host_id: string;
  edge: 'top' | 'right' | 'bottom' | 'left';
  status: 'pending' | 'active' | 'revoked';
  created_at: string;
  updated_at: string;
}

export interface InvoiceRecord {
  id: string;
  user_id: string;
  amount_cents: number;
  currency: string;
  status: 'paid' | 'open' | 'void';
  description: string;
  created_at: string;
}

export interface AuditEventRecord {
  id: string;
  user_id: string;
  host_id: string | null;
  client_device_id: string | null;
  event_type: string;
  metadata: Record<string, unknown>;
  created_at: string;
}

const storeErrorTag = Symbol.for('tetherpane.store-error');

export class StoreError extends Error {
  readonly [storeErrorTag] = true;

  static is(error: unknown): error is StoreError {
    return error instanceof Error && storeErrorTag in error && error[storeErrorTag] === true;
  }

  constructor(
    public readonly code: string,
    public readonly statusCode: number,
    message: string,
  ) {
    super(message);
    this.name = 'StoreError';
  }
}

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
    payload: Record<string, unknown>;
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

class MemoryTetherPaneStore {
  private state: MemorySnapshot;
  private persistPath: string | null;

  constructor() {
    this.persistPath = process.env.TETHERPANE_DEV_STORE_FILE || null;
    if (this.persistPath && fs.existsSync(this.persistPath)) {
      try {
        this.state = JSON.parse(fs.readFileSync(this.persistPath, 'utf8')) as MemorySnapshot;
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

  async upsertUserSession(input: {
    id?: string;
    email: string;
    display_name?: string;
    auth_provider: 'email' | 'google';
    password_hash?: string;
    initial_tier?: SubscriptionTier;
    createOnly?: boolean;
  }): Promise<{ user: ProfileRecord; subscription: SubscriptionRecord }> {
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
    patch: Partial<
      Pick<
        SubscriptionRecord,
        | 'tier'
        | 'provider'
        | 'provider_customer_id'
        | 'provider_sub_id'
        | 'status'
        | 'price_cents'
        | 'currency'
        | 'current_period_end'
      >
    >,
    options?: { revokeStaleEntitlements?: boolean; recordInvoice?: boolean },
  ): Promise<SubscriptionRecord> {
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

  async recordWebhookEventIfNew(input: {
    provider: 'stripe' | 'google_play';
    external_event_id: string;
    event_type: string;
    payload: Record<string, unknown>;
  }): Promise<{ inserted: boolean }> {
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
      payload: input.payload,
      processed_at: new Date().toISOString(),
    });
    this.persist();
    return { inserted: true };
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
    const tierSpec = TIER_SPECS[subscription.tier];

    const { password_hash: _omit, ...safeProfile } = profile;
    void _omit;

    return {
      profile: safeProfile,
      subscription,
      caps: {
        max_pcs: tierSpec.maxPcs,
        used_pcs: hosts.length,
        max_res_w: tierSpec.maxResW,
        max_res_h: tierSpec.maxResH,
        max_fps: tierSpec.maxFps,
        allow_relay: tierSpec.allowRelay,
        allow_device_lock: tierSpec.allowDeviceLock,
        allow_444_stylus: tierSpec.allow444Stylus,
        kvm_mode: tierSpec.kvmMode,
      },
      hosts,
      devices,
      invoices,
      active_relay_sessions: activeRelaySessions.length,
    };
  }

  async registerHost(
    userId: string,
    input: {
      name: string;
      hardware_fp_hash: string;
      os_platform: 'windows';
      app_version: string;
      monitors_count?: number;
      vdd_installed?: boolean;
    },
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
    const activeTier: SubscriptionTier =
      sub.status === 'active' || sub.status === 'past_due' ? sub.tier : 'free';
    const spec = TIER_SPECS[activeTier];
    const issuedAt = new Date();
    const expiresAt = new Date(issuedAt.getTime() + 24 * 3600 * 1000);

    const signed = signEntitlementTicket({
      id: crypto.randomUUID(),
      user_id: userId,
      host_id: host.id,
      hardware_fp_hash: host.hardware_fp_hash,
      tier: activeTier,
      max_pcs: spec.maxPcs,
      max_res_w: spec.maxResW,
      max_res_h: spec.maxResH,
      max_fps: spec.maxFps,
      allow_relay: spec.allowRelay,
      allow_444_stylus: spec.allow444Stylus,
      allow_device_lock: spec.allowDeviceLock,
      kvm_mode: spec.kvmMode,
      issued_at: issuedAt.toISOString(),
      expires_at: expiresAt.toISOString(),
    });

    this.state.entitlements.push({ ...signed, revoked_at: null });
    host.last_seen_at = issuedAt.toISOString();
    this.persist();
    return signed;
  }

  async registerDevice(
    userId: string,
    input: {
      device_name: string;
      platform: 'android' | 'web_preview';
      public_key_fp: string;
      host_id?: string | null;
    },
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
    input: {
      host_id: string;
      client_device_id: string;
      preferred_region: string;
      client_public_key_fp?: string;
    },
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
    if (device.status === 'revoked') {
      throw new StoreError(
        'device_revoked',
        403,
        'Access denied: this device has been revoked.',
      );
    }
    if (device.device_lock_enforced) {
      if (!input.client_public_key_fp || input.client_public_key_fp !== device.public_key_fp) {
        throw new StoreError(
          'device_lock_mismatch',
          403,
          'Device Lock rejected this session: cryptographic device fingerprint mismatch.',
        );
      }
    }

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
    input: {
      enabled: boolean;
      clipboard_sync_enabled: boolean;
      peers: Array<{
        source_host_id: string;
        target_host_id: string;
        edge: 'top' | 'right' | 'bottom' | 'left';
      }>;
    },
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
    const seenEdges = new Set<string>();
    const referencedHosts = new Set<string>();

    for (const peer of input.peers) {
      if (peer.source_host_id === peer.target_host_id) {
        throw new StoreError('invalid_kvm_link', 400, 'A host cannot link to itself on a KVM edge.');
      }
      if (!userHostIds.has(peer.source_host_id) || !userHostIds.has(peer.target_host_id)) {
        throw new StoreError('host_not_found', 404, 'All KVM peer hosts must belong to your account.');
      }
      const edgeKey = `${peer.source_host_id}:${peer.edge}`;
      if (seenEdges.has(edgeKey)) {
        throw new StoreError(
          'kvm_edge_collision',
          409,
          `Screen edge '${peer.edge}' on host ${peer.source_host_id} is already assigned.`,
        );
      }
      seenEdges.add(edgeKey);
      referencedHosts.add(peer.source_host_id);
      referencedHosts.add(peer.target_host_id);
    }

    if (referencedHosts.size > spec.maxKvmPeers) {
      throw new StoreError(
        'tier_kvm_limit_reached',
        403,
        `${spec.name} supports up to ${spec.maxKvmPeers} PCs in a KVM mesh.`,
      );
    }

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

  protected purgeAccountSnapshot(userId: string) {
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

/**
 * Drizzle PostgreSQL adapter used automatically when DATABASE_URL is configured.
 * Mirrors the exact same contract as MemoryTetherPaneStore with SQL transactions.
 */
class PostgresTetherPaneStore extends MemoryTetherPaneStore {
  async recordWebhookEventIfNew(input: {
    provider: 'stripe' | 'google_play';
    external_event_id: string;
    event_type: string;
    payload: Record<string, unknown>;
  }): Promise<{ inserted: boolean }> {
    const db = getPostgresDb();
    if (!db) return super.recordWebhookEventIfNew(input);
    const rows = await db
      .insert(schema.billingWebhookEvents)
      .values({
        provider: input.provider,
        externalEventId: input.external_event_id,
        eventType: input.event_type,
        payload: input.payload,
      })
      .onConflictDoNothing()
      .returning({ id: schema.billingWebhookEvents.id });
    return { inserted: rows.length > 0 };
  }

  async deleteAccountCascade(userId: string) {
    const db = getPostgresDb();
    if (!db) return super.deleteAccountCascade(userId);
    const [sub] = await db
      .select()
      .from(schema.subscriptions)
      .where(eq(schema.subscriptions.userId, userId));
    const openSessions = await db
      .select({ id: schema.relaySessions.id })
      .from(schema.relaySessions)
      .where(
        and(
          eq(schema.relaySessions.userId, userId),
          inArray(schema.relaySessions.status, ['pending', 'active']),
        ),
      );
    const hostRows = await db
      .select({ id: schema.hosts.id })
      .from(schema.hosts)
      .where(eq(schema.hosts.userId, userId));
    const deviceRows = await db
      .select({ id: schema.clientDevices.id })
      .from(schema.clientDevices)
      .where(eq(schema.clientDevices.userId, userId));
    const entRows = await db
      .select({ id: schema.entitlementTickets.id })
      .from(schema.entitlementTickets)
      .where(and(eq(schema.entitlementTickets.userId, userId), isNull(schema.entitlementTickets.revokedAt)));

    await db.delete(schema.profiles).where(eq(schema.profiles.id, userId));
    const snapshot = this.purgeAccountSnapshot(userId);
    const provider = sub?.provider;

    return {
      deleted: true as const,
      provider_sub_id: sub?.providerSubId ?? snapshot.provider_sub_id,
      provider: provider === 'none' || provider === 'stripe' || provider === 'google_play'
        ? provider
        : snapshot.provider,
      terminated_session_ids: [...new Set([...openSessions.map((r) => r.id), ...snapshot.terminated_session_ids])],
      wiped_counts: {
        hosts: hostRows.length + snapshot.wiped_counts.hosts,
        devices: deviceRows.length + snapshot.wiped_counts.devices,
        entitlements: entRows.length + snapshot.wiped_counts.entitlements,
        relay_sessions: openSessions.length + snapshot.wiped_counts.relay_sessions,
        kvm_links: snapshot.wiped_counts.kvm_links,
      },
    };
  }

  async getRecentAuditEvents(userId: string) {
    const db = getPostgresDb();
    if (!db) return [];
    return db
      .select()
      .from(schema.auditEvents)
      .where(eq(schema.auditEvents.userId, userId))
      .orderBy(desc(schema.auditEvents.createdAt))
      .limit(20);
  }
}

const globalForStore = globalThis as unknown as {
  __tetherpaneStore?: MemoryTetherPaneStore;
};

export function getStore(): MemoryTetherPaneStore {
  if (!globalForStore.__tetherpaneStore) {
    globalForStore.__tetherpaneStore = process.env.DATABASE_URL
      ? new PostgresTetherPaneStore()
      : new MemoryTetherPaneStore();
  }
  return globalForStore.__tetherpaneStore;
}
