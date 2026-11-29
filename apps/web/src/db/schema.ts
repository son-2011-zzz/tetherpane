import {
  boolean,
  index,
  integer,
  jsonb,
  pgTable,
  text,
  timestamp,
  uniqueIndex,
  uuid,
} from 'drizzle-orm/pg-core';

// 1. User profiles (1-to-1 with auth.users.id)
export const profiles = pgTable(
  'profiles',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    email: text('email').notNull().unique(),
    displayName: text('display_name').notNull().default(''),
    authProvider: text('auth_provider').notNull().default('email'),
    deletedAt: timestamp('deleted_at', { withTimezone: true }),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp('updated_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [index('idx_profiles_email').on(table.email)],
);

// 2. Subscriptions (1-to-1 active billing state per user)
export const subscriptions = pgTable(
  'subscriptions',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .unique()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    tier: text('tier').notNull().default('free'),
    provider: text('provider').notNull().default('none'),
    providerCustomerId: text('provider_customer_id'),
    providerSubId: text('provider_sub_id'),
    status: text('status').notNull().default('active'),
    priceCents: integer('price_cents').notNull().default(0),
    currency: text('currency').notNull().default('usd'),
    currentPeriodEnd: timestamp('current_period_end', { withTimezone: true }),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp('updated_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    index('idx_subscriptions_user_id').on(table.userId),
    index('idx_subscriptions_provider_sub').on(table.provider, table.providerSubId),
  ],
);

// 3. Idempotent webhook ledger (service role only)
export const billingWebhookEvents = pgTable(
  'billing_webhook_events',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    provider: text('provider').notNull(),
    externalEventId: text('external_event_id').notNull(),
    eventType: text('event_type').notNull(),
    payload: jsonb('payload').notNull().default({}),
    processedAt: timestamp('processed_at', { withTimezone: true }).notNull().defaultNow(),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    uniqueIndex('uq_billing_webhooks_provider_event').on(table.provider, table.externalEventId),
    index('idx_billing_webhooks_provider_created').on(table.provider, table.createdAt),
  ],
);

// 4. Linked Windows host PCs (tier-capped: free=1, pro=2, premium=5, ultra=10)
export const hosts = pgTable(
  'hosts',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    name: text('name').notNull(),
    hardwareFpHash: text('hardware_fp_hash').notNull(),
    osPlatform: text('os_platform').notNull().default('windows'),
    appVersion: text('app_version').notNull().default('0.1.0'),
    monitorsCount: integer('monitors_count').notNull().default(1),
    vddInstalled: boolean('vdd_installed').notNull().default(false),
    uacServiceEnabled: boolean('uac_service_enabled').notNull().default(false),
    relayOnline: boolean('relay_online').notNull().default(false),
    lastSeenAt: timestamp('last_seen_at', { withTimezone: true }),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp('updated_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    uniqueIndex('uq_hosts_user_hwfp').on(table.userId, table.hardwareFpHash),
    index('idx_hosts_user_id').on(table.userId),
    index('idx_hosts_last_seen').on(table.userId, table.lastSeenAt),
  ],
);

// 5. Paired client devices (Android devices with Device Lock & revocation support)
export const clientDevices = pgTable(
  'client_devices',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    hostId: uuid('host_id').references(() => hosts.id, { onDelete: 'set null' }),
    deviceName: text('device_name').notNull(),
    platform: text('platform').notNull().default('android'),
    publicKeyFp: text('public_key_fp').notNull(),
    deviceLockEnforced: boolean('device_lock_enforced').notNull().default(false),
    status: text('status').notNull().default('active'),
    revokedAt: timestamp('revoked_at', { withTimezone: true }),
    lastSeenAt: timestamp('last_seen_at', { withTimezone: true }),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp('updated_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    uniqueIndex('uq_client_devices_user_pubkey').on(table.userId, table.publicKeyFp),
    index('idx_client_devices_user_id').on(table.userId),
    index('idx_client_devices_host_id').on(table.hostId),
    index('idx_client_devices_status').on(table.userId, table.status),
  ],
);

// 6. Short-lived QR pairing invites
export const pairingInvites = pgTable(
  'pairing_invites',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    hostId: uuid('host_id')
      .notNull()
      .references(() => hosts.id, { onDelete: 'cascade' }),
    nonceHash: text('nonce_hash').notNull(),
    lanAddrs: jsonb('lan_addrs').notNull().default([]),
    hostPublicKey: text('host_public_key').notNull(),
    expiresAt: timestamp('expires_at', { withTimezone: true }).notNull(),
    consumedAt: timestamp('consumed_at', { withTimezone: true }),
    consumedByDeviceId: uuid('consumed_by_device_id').references(() => clientDevices.id, {
      onDelete: 'set null',
    }),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    index('idx_pairing_invites_user_id').on(table.userId),
    index('idx_pairing_invites_host_expires').on(table.hostId, table.expiresAt),
  ],
);

// 7. Signed offline-grace entitlement tickets (Ed25519)
export const entitlementTickets = pgTable(
  'entitlement_tickets',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    hostId: uuid('host_id')
      .notNull()
      .references(() => hosts.id, { onDelete: 'cascade' }),
    tier: text('tier').notNull(),
    maxPcs: integer('max_pcs').notNull(),
    maxResW: integer('max_res_w').notNull(),
    maxResH: integer('max_res_h').notNull(),
    maxFps: integer('max_fps').notNull(),
    allowRelay: boolean('allow_relay').notNull().default(false),
    allow444Stylus: boolean('allow_444_stylus').notNull().default(false),
    allowDeviceLock: boolean('allow_device_lock').notNull().default(false),
    kvmMode: text('kvm_mode').notNull().default('none'),
    issuedAt: timestamp('issued_at', { withTimezone: true }).notNull().defaultNow(),
    expiresAt: timestamp('expires_at', { withTimezone: true }).notNull(),
    signatureEd25519: text('signature_ed25519').notNull(),
    revokedAt: timestamp('revoked_at', { withTimezone: true }),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    index('idx_entitlement_tickets_user_id').on(table.userId),
    index('idx_entitlement_tickets_host_expires').on(table.hostId, table.expiresAt),
  ],
);

// 8. E2EE 4G/5G Cloud Relay sessions
export const relaySessions = pgTable(
  'relay_sessions',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    hostId: uuid('host_id')
      .notNull()
      .references(() => hosts.id, { onDelete: 'cascade' }),
    clientDeviceId: uuid('client_device_id')
      .notNull()
      .references(() => clientDevices.id, { onDelete: 'cascade' }),
    region: text('region').notNull().default('sin'),
    transport: text('transport').notNull().default('ws'),
    status: text('status').notNull().default('pending'),
    startedAt: timestamp('started_at', { withTimezone: true }).notNull().defaultNow(),
    endedAt: timestamp('ended_at', { withTimezone: true }),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    index('idx_relay_sessions_user_id').on(table.userId, table.createdAt),
    index('idx_relay_sessions_host_status').on(table.hostId, table.status),
    index('idx_relay_sessions_client_device').on(table.clientDeviceId, table.status),
  ],
);

// 9. Virtual extended display profiles per Windows host
export const virtualDisplayProfiles = pgTable(
  'virtual_display_profiles',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    hostId: uuid('host_id')
      .notNull()
      .references(() => hosts.id, { onDelete: 'cascade' }),
    label: text('label').notNull().default('Virtual Display 1'),
    width: integer('width').notNull(),
    height: integer('height').notNull(),
    refreshHz: integer('refresh_hz').notNull(),
    dpiScale: integer('dpi_scale').notNull().default(100),
    isActive: boolean('is_active').notNull().default(false),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp('updated_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    index('idx_vdd_profiles_user_id').on(table.userId),
    index('idx_vdd_profiles_host_id').on(table.hostId),
  ],
);

// 10. Multi-PC KVM mesh configuration (1 per user)
export const kvmMeshes = pgTable(
  'kvm_meshes',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .unique()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    enabled: boolean('enabled').notNull().default(false),
    clipboardSyncEnabled: boolean('clipboard_sync_enabled').notNull().default(true),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp('updated_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [index('idx_kvm_meshes_user_id').on(table.userId)],
);

// 11. Multi-PC KVM screen-edge peer links
export const kvmPeerLinks = pgTable(
  'kvm_peer_links',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    meshId: uuid('mesh_id')
      .notNull()
      .references(() => kvmMeshes.id, { onDelete: 'cascade' }),
    sourceHostId: uuid('source_host_id')
      .notNull()
      .references(() => hosts.id, { onDelete: 'cascade' }),
    targetHostId: uuid('target_host_id')
      .notNull()
      .references(() => hosts.id, { onDelete: 'cascade' }),
    edge: text('edge').notNull(),
    status: text('status').notNull().default('active'),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp('updated_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    uniqueIndex('uq_kvm_source_edge').on(table.sourceHostId, table.edge),
    index('idx_kvm_links_user_id').on(table.userId),
    index('idx_kvm_links_mesh_id').on(table.meshId),
    index('idx_kvm_links_target_host').on(table.targetHostId),
  ],
);

// 12. Security & billing audit events
export const auditEvents = pgTable(
  'audit_events',
  {
    id: uuid('id').defaultRandom().primaryKey(),
    userId: uuid('user_id')
      .notNull()
      .references(() => profiles.id, { onDelete: 'cascade' }),
    hostId: uuid('host_id').references(() => hosts.id, { onDelete: 'set null' }),
    clientDeviceId: uuid('client_device_id').references(() => clientDevices.id, {
      onDelete: 'set null',
    }),
    eventType: text('event_type').notNull(),
    metadata: jsonb('metadata').notNull().default({}),
    createdAt: timestamp('created_at', { withTimezone: true }).notNull().defaultNow(),
  },
  (table) => [
    index('idx_audit_events_user_created').on(table.userId, table.createdAt),
    index('idx_audit_events_host_id').on(table.hostId),
    index('idx_audit_events_device_id').on(table.clientDeviceId),
  ],
);
