import * as schema from '@/db/schema';
import type {
  ProfileRecord,
  SubscriptionRecord,
  HostRecord,
  ClientDeviceRecord,
  RelaySessionRecord,
  KvmMeshRecord,
  KvmPeerLinkRecord,
  InvoiceRecord,
  AuditEventRecord,
} from './store-contract';

export function toProfile(row: typeof schema.profiles.$inferSelect, passwordHash?: string): ProfileRecord {
  return {
    id: row.id,
    email: row.email,
    display_name: row.displayName,
    auth_provider: row.authProvider,
    password_hash: passwordHash,
    deleted_at: row.deletedAt?.toISOString() ?? null,
    created_at: row.createdAt.toISOString(),
    updated_at: row.updatedAt.toISOString(),
  };
}

export function toSubscription(row: typeof schema.subscriptions.$inferSelect): SubscriptionRecord {
  return {
    id: row.id,
    user_id: row.userId,
    tier: row.tier,
    provider: row.provider,
    provider_customer_id: row.providerCustomerId,
    provider_sub_id: row.providerSubId,
    status: row.status,
    price_cents: row.priceCents,
    currency: row.currency,
    current_period_end: row.currentPeriodEnd?.toISOString() ?? null,
    created_at: row.createdAt.toISOString(),
    updated_at: row.updatedAt.toISOString(),
  };
}

export function toHost(row: typeof schema.hosts.$inferSelect): HostRecord {
  return {
    id: row.id,
    user_id: row.userId,
    name: row.name,
    hardware_fp_hash: row.hardwareFpHash,
    os_platform: row.osPlatform,
    app_version: row.appVersion,
    monitors_count: row.monitorsCount,
    vdd_installed: row.vddInstalled,
    uac_service_enabled: row.uacServiceEnabled,
    relay_online: row.relayOnline,
    last_seen_at: row.lastSeenAt?.toISOString() ?? null,
    created_at: row.createdAt.toISOString(),
    updated_at: row.updatedAt.toISOString(),
  };
}

export function toClientDevice(row: typeof schema.clientDevices.$inferSelect): ClientDeviceRecord {
  return {
    id: row.id,
    user_id: row.userId,
    host_id: row.hostId,
    device_name: row.deviceName,
    platform: row.platform,
    public_key_fp: row.publicKeyFp,
    device_lock_enforced: row.deviceLockEnforced,
    status: row.status,
    revoked_at: row.revokedAt?.toISOString() ?? null,
    last_seen_at: row.lastSeenAt?.toISOString() ?? null,
    created_at: row.createdAt.toISOString(),
    updated_at: row.updatedAt.toISOString(),
  };
}

export function toRelaySession(row: typeof schema.relaySessions.$inferSelect): RelaySessionRecord {
  return {
    id: row.id,
    user_id: row.userId,
    host_id: row.hostId,
    client_device_id: row.clientDeviceId,
    region: row.region,
    transport: row.transport,
    status: row.status,
    started_at: row.startedAt.toISOString(),
    ended_at: row.endedAt?.toISOString() ?? null,
    created_at: row.createdAt.toISOString(),
  };
}

export function toKvmMesh(row: typeof schema.kvmMeshes.$inferSelect): KvmMeshRecord {
  return {
    id: row.id,
    user_id: row.userId,
    enabled: row.enabled,
    clipboard_sync_enabled: row.clipboardSyncEnabled,
    created_at: row.createdAt.toISOString(),
    updated_at: row.updatedAt.toISOString(),
  };
}

export function toKvmPeerLink(row: typeof schema.kvmPeerLinks.$inferSelect): KvmPeerLinkRecord {
  return {
    id: row.id,
    user_id: row.userId,
    mesh_id: row.meshId,
    source_host_id: row.sourceHostId,
    target_host_id: row.targetHostId,
    edge: row.edge,
    status: row.status,
    created_at: row.createdAt.toISOString(),
    updated_at: row.updatedAt.toISOString(),
  };
}

export function toInvoice(row: typeof schema.invoices.$inferSelect): InvoiceRecord {
  return {
    id: row.id,
    user_id: row.userId,
    amount_cents: row.amountCents,
    currency: row.currency,
    status: row.status,
    description: row.description,
    created_at: row.createdAt.toISOString(),
  };
}

export function toAuditEvent(row: typeof schema.auditEvents.$inferSelect): AuditEventRecord {
  return {
    id: row.id,
    user_id: row.userId,
    host_id: row.hostId,
    client_device_id: row.clientDeviceId,
    event_type: row.eventType,
    metadata: row.metadata,
    created_at: row.createdAt.toISOString(),
  };
}
