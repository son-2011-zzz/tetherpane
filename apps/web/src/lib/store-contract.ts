import type { SignedEntitlementTicket } from './crypto';
import type { KvmMode, SubscriptionTier } from './tiers';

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

export interface UserSessionInput {
  id?: string;
  email: string;
  display_name?: string;
  auth_provider: 'email' | 'google';
  password_hash?: string;
  initial_tier?: SubscriptionTier;
  createOnly?: boolean;
}

export interface WebhookEventInput {
  provider: 'stripe' | 'google_play';
  external_event_id: string;
  event_type: string;
}

export type HostRegistration = {
  name: string;
  hardware_fp_hash: string;
  os_platform: 'windows';
  app_version: string;
  monitors_count?: number;
  vdd_installed?: boolean;
};
export type DeviceRegistration = {
  device_name: string;
  platform: 'android' | 'web_preview';
  public_key_fp: string;
  host_id?: string | null;
};
export type RelaySessionInput = {
  host_id: string;
  client_device_id: string;
  preferred_region: string;
  client_public_key_fp?: string;
};
export type KvmMeshInput = {
  enabled: boolean;
  clipboard_sync_enabled: boolean;
  peers: Array<{
    source_host_id: string;
    target_host_id: string;
    edge: 'top' | 'right' | 'bottom' | 'left';
  }>;
};
export type SubscriptionPatch = Partial<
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
>;
export type SubscriptionUpdateOptions = { revokeStaleEntitlements?: boolean; recordInvoice?: boolean };

export interface AccountOverview {
  profile: Omit<ProfileRecord, 'password_hash'>;
  subscription: SubscriptionRecord;
  caps: {
    max_pcs: number;
    used_pcs: number;
    max_res_w: number;
    max_res_h: number;
    max_fps: number;
    allow_relay: boolean;
    allow_device_lock: boolean;
    allow_444_stylus: boolean;
    kvm_mode: KvmMode;
  };
  hosts: HostRecord[];
  devices: ClientDeviceRecord[];
  invoices: InvoiceRecord[];
  active_relay_sessions: number;
}

export interface AccountDeletion {
  deleted: true;
  provider_sub_id: string | null;
  provider: SubscriptionRecord['provider'];
  terminated_session_ids: string[];
  wiped_counts: {
    hosts: number;
    devices: number;
    entitlements: number;
    relay_sessions: number;
    kvm_links: number;
  };
}

export type WebhookResult<T> = { inserted: false } | { inserted: true; value: T };

export interface TetherPaneStore {
  getProfileById(userId: string): Promise<ProfileRecord | null>;
  getProfileByEmail(email: string): Promise<ProfileRecord | null>;
  upsertUserSession(input: UserSessionInput): Promise<{ user: ProfileRecord; subscription: SubscriptionRecord }>;
  updateProfileDisplayName(userId: string, displayName: string): Promise<ProfileRecord>;
  getOrCreateSubscription(userId: string, defaultTier?: SubscriptionTier): Promise<SubscriptionRecord>;
  updateSubscription(userId: string, patch: SubscriptionPatch, options?: SubscriptionUpdateOptions): Promise<SubscriptionRecord>;
  findSubscriptionByProviderSub(provider: 'stripe' | 'google_play', providerSubId: string): Promise<SubscriptionRecord | null>;
  recordWebhookEventIfNew(input: WebhookEventInput): Promise<{ inserted: boolean }>;
  processWebhookEvent<T>(
    input: WebhookEventInput,
    apply: (store: TetherPaneStore) => Promise<T>,
  ): Promise<WebhookResult<T>>;
  getAccountOverview(userId: string): Promise<AccountOverview>;
  registerHost(userId: string, input: HostRegistration): Promise<{ host: HostRecord; entitlement_ticket: SignedEntitlementTicket }>;
  deleteHost(userId: string, hostId: string): Promise<{ deleted: boolean }>;
  issueEntitlementTicket(userId: string, hostId: string, hardwareFpHash: string): Promise<SignedEntitlementTicket>;
  registerDevice(userId: string, input: DeviceRegistration): Promise<ClientDeviceRecord>;
  getDevice(userId: string, deviceId: string): Promise<ClientDeviceRecord | null>;
  setDeviceLock(userId: string, deviceId: string, enabled: boolean): Promise<ClientDeviceRecord>;
  revokeDevice(userId: string, deviceId: string, reason: string): Promise<{ device: ClientDeviceRecord; terminated_session_ids: string[] }>;
  createRelaySession(userId: string, input: RelaySessionInput): Promise<{ session: RelaySessionRecord; tier: SubscriptionTier }>;
  getKvmMesh(userId: string): Promise<{ mesh: KvmMeshRecord; peers: KvmPeerLinkRecord[] }>;
  updateKvmMesh(userId: string, input: KvmMeshInput): Promise<{ mesh: KvmMeshRecord; peers: KvmPeerLinkRecord[] }>;
  deleteAccountCascade(userId: string): Promise<AccountDeletion>;
  getRecentAuditEvents(userId: string): Promise<AuditEventRecord[]>;
}
