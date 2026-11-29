import { randomUUID } from 'node:crypto';
import { and, count, desc, eq, isNull, ne, sql } from 'drizzle-orm';
import type { PgDatabase, PgQueryResultHKT, PgTransactionConfig } from 'drizzle-orm/pg-core';
import type { TablesRelationalConfig } from 'drizzle-orm';
import {
  auditEvents, billingWebhookEvents, clientDevices, entitlementTickets, hosts,
  invoices, kvmMeshes, kvmPeerLinks, profileCredentials, profiles, relaySessions, subscriptions,
} from '@/db/schema';
import {
  toAuditEvent, toClientDevice, toHost, toInvoice, toKvmMesh, toKvmPeerLink,
  toProfile, toRelaySession, toSubscription,
} from './postgres-records';
import { StoreError } from './store-contract';
import type {
  AccountDeletion, DeviceRegistration, HostRegistration, KvmMeshInput, RelaySessionInput,
  SubscriptionPatch, SubscriptionUpdateOptions, TetherPaneStore, UserSessionInput,
  WebhookEventInput, WebhookResult,
} from './store-contract';
import {
  buildAccountOverview, relayPriority, signHostEntitlement, validateKvmPeers, validateRelayDevice,
} from './store-rules';
import { TIER_SPECS, type SubscriptionTier } from './tiers';

type Database = PgDatabase<PgQueryResultHKT, Record<string, unknown>, TablesRelationalConfig>;

const uuid = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;
const transactionConfig: PgTransactionConfig = { isolationLevel: 'read committed' };

function accountNotFound() {
  return new StoreError('not_found', 404, 'Account not found');
}

function emailExists() {
  return new StoreError('email_exists', 409, 'An account with this email already exists.');
}

export class PostgresTetherPaneStore implements TetherPaneStore {
  constructor(private readonly db: Database) {}

  // Lock the profile before mutating its children. This serializes plan changes,
  // capacity checks, device revocation and deletion across application instances.
  // Read committed makes the queries after the lock see the preceding write.
  private async withAccount<T>(
    userId: string,
    apply: (db: Database, profile: typeof profiles.$inferSelect) => Promise<T>,
  ): Promise<T> {
    if (!uuid.test(userId)) throw accountNotFound();
    return this.db.transaction(async (tx) => {
      const [profile] = await tx.select().from(profiles)
        .where(and(eq(profiles.id, userId), isNull(profiles.deletedAt))).for('update');
      if (!profile) throw accountNotFound();
      return apply(tx, profile);
    }, transactionConfig);
  }

  async getProfileById(userId: string) {
    if (!uuid.test(userId)) return null;
    const [row] = await this.db.select({ profile: profiles, passwordHash: profileCredentials.passwordHash })
      .from(profiles).leftJoin(profileCredentials, eq(profiles.id, profileCredentials.userId))
      .where(and(eq(profiles.id, userId), isNull(profiles.deletedAt)));
    return row ? toProfile(row.profile, row.passwordHash ?? undefined) : null;
  }

  async getProfileByEmail(email: string) {
    const [row] = await this.db.select({ profile: profiles, passwordHash: profileCredentials.passwordHash })
      .from(profiles).leftJoin(profileCredentials, eq(profiles.id, profileCredentials.userId))
      .where(and(sql`lower(${profiles.email}) = ${email.toLowerCase()}`, isNull(profiles.deletedAt)))
      .limit(1);
    return row ? toProfile(row.profile, row.passwordHash ?? undefined) : null;
  }

  async upsertUserSession(input: UserSessionInput) {
    const email = input.email.toLowerCase();
    return this.db.transaction(async (tx) => {
      const findExisting = async () => {
        if (input.id) {
          const [byId] = await tx.select().from(profiles)
            .where(and(eq(profiles.id, input.id), isNull(profiles.deletedAt))).for('update');
          if (byId) return byId;
        }
        const [byEmail] = await tx.select().from(profiles)
          .where(and(sql`lower(${profiles.email}) = ${email}`, isNull(profiles.deletedAt)))
          .limit(1).for('update');
        return byEmail;
      };

      let user = await findExisting();
      if (!user) {
        const [inserted] = await tx.insert(profiles).values({
          id: input.id,
          email,
          displayName: input.display_name ?? email.split('@')[0],
          authProvider: input.auth_provider,
        }).onConflictDoNothing().returning();
        if (inserted) {
          if (input.password_hash !== undefined) {
            await tx.insert(profileCredentials).values({ userId: inserted.id, passwordHash: input.password_hash });
          }
          const subscription = await this.ensureSubscription(tx, inserted.id, input.initial_tier);
          return { user: toProfile(inserted, input.password_hash), subscription };
        }
        user = await findExisting();
      }

      if (input.createOnly || !user) throw emailExists();
      const [updated] = await tx.update(profiles).set({
        displayName: input.display_name || user.displayName,
        updatedAt: new Date(),
      }).where(eq(profiles.id, user.id)).returning();
      const subscription = await this.ensureSubscription(tx, user.id, input.initial_tier);
      const [credentials] = await tx.select().from(profileCredentials).where(eq(profileCredentials.userId, user.id));
      return { user: toProfile(updated, credentials?.passwordHash), subscription };
    }, transactionConfig);
  }

  async updateProfileDisplayName(userId: string, displayName: string) {
    if (!uuid.test(userId)) throw accountNotFound();
    const [row] = await this.db.update(profiles).set({ displayName, updatedAt: new Date() })
      .where(and(eq(profiles.id, userId), isNull(profiles.deletedAt))).returning();
    if (!row) throw accountNotFound();
    return toProfile(row);
  }

  private async ensureSubscription(db: Database, userId: string, defaultTier: SubscriptionTier = 'free') {
    const [current] = await db.select().from(subscriptions).where(eq(subscriptions.userId, userId));
    if (current) return toSubscription(current);

    const [created] = await db.insert(subscriptions).values({
      userId,
      tier: defaultTier,
      provider: defaultTier === 'free' ? 'none' : 'stripe',
      priceCents: TIER_SPECS[defaultTier].priceCents,
      currentPeriodEnd: defaultTier === 'free' ? null : new Date(Date.now() + 30 * 24 * 3600 * 1000),
    }).returning();
    return toSubscription(created);
  }

  async getOrCreateSubscription(userId: string, defaultTier?: SubscriptionTier) {
    return this.withAccount(userId, (tx) => this.ensureSubscription(tx, userId, defaultTier));
  }

  async updateSubscription(userId: string, patch: SubscriptionPatch, options?: SubscriptionUpdateOptions) {
    return this.withAccount(userId, async (tx) => {
      const previous = await this.ensureSubscription(tx, userId);
      const now = new Date();
      const [row] = await tx.update(subscriptions).set({
        tier: patch.tier,
        provider: patch.provider,
        providerCustomerId: patch.provider_customer_id,
        providerSubId: patch.provider_sub_id,
        status: patch.status,
        priceCents: patch.price_cents ?? (patch.tier && TIER_SPECS[patch.tier].priceCents),
        currency: patch.currency,
        currentPeriodEnd: typeof patch.current_period_end === 'string'
          ? new Date(patch.current_period_end)
          : patch.current_period_end,
        updatedAt: now,
      }).where(eq(subscriptions.userId, userId)).returning();

      if (options?.revokeStaleEntitlements || row.tier !== previous.tier) {
        await tx.update(entitlementTickets).set({ revokedAt: now })
          .where(and(eq(entitlementTickets.userId, userId), isNull(entitlementTickets.revokedAt)));
      }
      if (options?.recordInvoice && row.priceCents > 0) {
        await tx.insert(invoices).values({
          id: `inv_${randomUUID()}`,
          userId,
          amountCents: row.priceCents,
          currency: row.currency,
          status: 'paid',
          description: `TetherPane ${TIER_SPECS[row.tier].name} — Subscription`,
        });
      }
      await this.recordAudit(tx, userId, 'subscription.updated', {
        tier: row.tier, status: row.status, provider: row.provider,
      });
      return toSubscription(row);
    });
  }

  async findSubscriptionByProviderSub(provider: 'stripe' | 'google_play', providerSubId: string) {
    const [row] = await this.db.select({ subscription: subscriptions }).from(subscriptions)
      .innerJoin(profiles, eq(profiles.id, subscriptions.userId))
      .where(and(eq(subscriptions.provider, provider), eq(subscriptions.providerSubId, providerSubId),
        isNull(profiles.deletedAt))).limit(1);
    return row ? toSubscription(row.subscription) : null;
  }

  async recordWebhookEventIfNew(input: WebhookEventInput) {
    // The deduplication ledger only needs provider IDs and event types.
    const rows = await this.db.insert(billingWebhookEvents).values({
      provider: input.provider,
      externalEventId: input.external_event_id,
      eventType: input.event_type,
    }).onConflictDoNothing({
      target: [billingWebhookEvents.provider, billingWebhookEvents.externalEventId],
    }).returning({ id: billingWebhookEvents.id });
    return { inserted: rows.length > 0 };
  }

  async processWebhookEvent<T>(
    input: WebhookEventInput,
    apply: (store: TetherPaneStore) => Promise<T>,
  ): Promise<WebhookResult<T>> {
    return this.db.transaction(async (tx) => {
      const store = new PostgresTetherPaneStore(tx);
      const { inserted } = await store.recordWebhookEventIfNew(input);
      if (!inserted) return { inserted: false };
      return { inserted: true, value: await apply(store) };
    }, transactionConfig);
  }

  async getAccountOverview(userId: string) {
    return this.withAccount(userId, async (tx, profile) => {
      const subscription = await this.ensureSubscription(tx, userId);
      const hostRows = await tx.select().from(hosts)
        .where(eq(hosts.userId, userId)).orderBy(hosts.createdAt, hosts.id);
      const deviceRows = await tx.select().from(clientDevices)
        .where(eq(clientDevices.userId, userId)).orderBy(clientDevices.createdAt, clientDevices.id);
      const invoiceRows = await tx.select().from(invoices)
        .where(eq(invoices.userId, userId)).orderBy(desc(invoices.createdAt), invoices.id);
      const [{ total }] = await tx.select({ total: count() }).from(relaySessions)
        .where(and(eq(relaySessions.userId, userId), ne(relaySessions.status, 'closed')));
      return buildAccountOverview(toProfile(profile), subscription, hostRows.map(toHost),
        deviceRows.map(toClientDevice), invoiceRows.map(toInvoice), total);
    });
  }

  async registerHost(userId: string, input: HostRegistration) {
    return this.withAccount(userId, async (tx) => {
      const sub = await this.ensureSubscription(tx, userId);
      const spec = TIER_SPECS[sub.tier];
      const now = new Date();
      const [existing] = await tx.select().from(hosts)
        .where(and(eq(hosts.userId, userId), eq(hosts.hardwareFpHash, input.hardware_fp_hash)));
      const values = {
        name: input.name,
        appVersion: input.app_version,
        monitorsCount: input.monitors_count,
        vddInstalled: input.vdd_installed,
        lastSeenAt: now,
        updatedAt: now,
      };

      if (!existing) {
        const [{ total }] = await tx.select({ total: count() }).from(hosts).where(eq(hosts.userId, userId));
        if (total >= spec.maxPcs) {
          throw new StoreError(
            'tier_pc_limit_reached',
            403,
            `Your ${spec.name} plan allows up to ${spec.maxPcs} linked Windows PC${spec.maxPcs === 1 ? '' : 's'}. Upgrade your plan or unlink an existing PC.`,
          );
        }
      }
      const [row] = existing
        ? await tx.update(hosts).set(values).where(eq(hosts.id, existing.id)).returning()
        : await tx.insert(hosts).values({
          ...values, userId, hardwareFpHash: input.hardware_fp_hash,
          osPlatform: input.os_platform, relayOnline: spec.allowRelay,
        }).returning();
      const host = toHost(row);
      const entitlement_ticket = await this.rotateEntitlement(tx, host, sub, now);
      await this.recordAudit(tx, userId, 'host.registered', { host_id: host.id, name: host.name }, host.id);
      return { host, entitlement_ticket };
    });
  }

  async deleteHost(userId: string, hostId: string) {
    return this.withAccount(userId, async (tx) => {
      const [deleted] = uuid.test(hostId) ? await tx.delete(hosts)
        .where(and(eq(hosts.userId, userId), eq(hosts.id, hostId))).returning({ id: hosts.id }) : [];
      if (!deleted) throw new StoreError('not_found', 404, 'Host not found');
      await this.recordAudit(tx, userId, 'host.unlinked', { host_id: hostId });
      return { deleted: true };
    });
  }

  private async findHost(db: Database, userId: string, hostId: string) {
    if (!uuid.test(hostId)) return undefined;
    const [row] = await db.select().from(hosts).where(and(eq(hosts.userId, userId), eq(hosts.id, hostId)));
    return row;
  }

  private async rotateEntitlement(
    db: Database,
    host: ReturnType<typeof toHost>,
    sub: ReturnType<typeof toSubscription>,
    now: Date,
  ) {
    const ticket = signHostEntitlement(host, sub, now);
    await db.update(entitlementTickets).set({ revokedAt: now }).where(and(
      eq(entitlementTickets.userId, host.user_id), eq(entitlementTickets.hostId, host.id),
      isNull(entitlementTickets.revokedAt),
    ));
    await db.insert(entitlementTickets).values({
      id: ticket.id,
      userId: ticket.user_id,
      hostId: ticket.host_id,
      tier: ticket.tier,
      maxPcs: ticket.max_pcs,
      maxResW: ticket.max_res_w,
      maxResH: ticket.max_res_h,
      maxFps: ticket.max_fps,
      allowRelay: ticket.allow_relay,
      allow444Stylus: ticket.allow_444_stylus,
      allowDeviceLock: ticket.allow_device_lock,
      kvmMode: ticket.kvm_mode,
      issuedAt: now,
      expiresAt: new Date(ticket.expires_at),
      signatureEd25519: ticket.signature_ed25519,
    });
    return ticket;
  }

  async issueEntitlementTicket(userId: string, hostId: string, hardwareFpHash: string) {
    return this.withAccount(userId, async (tx) => {
      const host = await this.findHost(tx, userId, hostId);
      if (!host) throw new StoreError('host_not_found', 404, 'Linked Windows host not found');
      if (host.hardwareFpHash !== hardwareFpHash) {
        throw new StoreError('hardware_fingerprint_mismatch', 403,
          'Hardware fingerprint does not match the registered host.');
      }
      const sub = await this.ensureSubscription(tx, userId);
      const now = new Date();
      const ticket = await this.rotateEntitlement(tx, toHost(host), sub, now);
      await tx.update(hosts).set({ lastSeenAt: now }).where(eq(hosts.id, hostId));
      return ticket;
    });
  }


  async registerDevice(userId: string, input: DeviceRegistration) {
    return this.withAccount(userId, async (tx) => {
      const [existing] = await tx.select().from(clientDevices)
        .where(and(eq(clientDevices.userId, userId), eq(clientDevices.publicKeyFp, input.public_key_fp)));
      const now = new Date();
      const values = { deviceName: input.device_name, lastSeenAt: now, updatedAt: now };
      if (existing) {
        if (existing.status === 'revoked') {
          throw new StoreError('device_revoked', 403, 'This device key was revoked. Pair again with a newly rotated key.');
        }
        const [row] = await tx.update(clientDevices).set(values)
          .where(eq(clientDevices.id, existing.id)).returning();
        return toClientDevice(row);
      }

      const pairedHost = input.host_id ? await this.findHost(tx, userId, input.host_id) : null;
      if (input.host_id && !pairedHost) {
        throw new StoreError('host_not_found', 404, 'Linked Windows host not found');
      }
      const [row] = await tx.insert(clientDevices).values({
        ...values, userId, hostId: pairedHost?.id ?? null,
        platform: input.platform, publicKeyFp: input.public_key_fp,
      }).returning();
      await this.recordAudit(tx, userId, 'device.registered', { device_name: row.deviceName }, null, row.id);
      return toClientDevice(row);
    });
  }

  private async findDevice(db: Database, userId: string, deviceId: string) {
    if (!uuid.test(userId) || !uuid.test(deviceId)) return undefined;
    const [row] = await db.select().from(clientDevices)
      .where(and(eq(clientDevices.userId, userId), eq(clientDevices.id, deviceId)));
    return row;
  }

  async getDevice(userId: string, deviceId: string) {
    const row = await this.findDevice(this.db, userId, deviceId);
    return row ? toClientDevice(row) : null;
  }

  async setDeviceLock(userId: string, deviceId: string, enabled: boolean) {
    return this.withAccount(userId, async (tx) => {
      const sub = await this.ensureSubscription(tx, userId);
      if (!TIER_SPECS[sub.tier].allowDeviceLock) {
        throw new StoreError('plan_gated_device_lock', 403,
          'Hardware-bound Device Lock requires Premium ($9.99/mo) or Ultra ($19.90/mo).');
      }
      const device = await this.findDevice(tx, userId, deviceId);
      if (!device) throw new StoreError('device_not_found', 404, 'Client device not found');
      if (device.status === 'revoked') {
        throw new StoreError('device_revoked', 403,
          'Revoked devices cannot be modified. Re-pair with a fresh QR invite.');
      }
      const [row] = await tx.update(clientDevices).set({ deviceLockEnforced: enabled, updatedAt: new Date() })
        .where(eq(clientDevices.id, device.id)).returning();
      await this.recordAudit(tx, userId, 'device.lock_toggled', { enabled }, null, device.id);
      return toClientDevice(row);
    });
  }

  async revokeDevice(userId: string, deviceId: string, reason: string) {
    return this.withAccount(userId, async (tx) => {
      const now = new Date();
      const [device] = uuid.test(deviceId) ? await tx.update(clientDevices)
        .set({ status: 'revoked', revokedAt: now, updatedAt: now })
        .where(and(eq(clientDevices.userId, userId), eq(clientDevices.id, deviceId))).returning() : [];
      if (!device) throw new StoreError('device_not_found', 404, 'Client device not found');

      const terminated = await tx.update(relaySessions).set({ status: 'closed', endedAt: now })
        .where(and(eq(relaySessions.userId, userId), eq(relaySessions.clientDeviceId, device.id),
          ne(relaySessions.status, 'closed'))).returning({ id: relaySessions.id });
      await this.recordAudit(tx, userId, 'device.revoked', { reason, terminated_sessions: terminated.length },
        null, device.id);
      return { device: toClientDevice(device), terminated_session_ids: terminated.map((row) => row.id) };
    });
  }

  async createRelaySession(userId: string, input: RelaySessionInput) {
    return this.withAccount(userId, async (tx) => {
      const sub = await this.ensureSubscription(tx, userId);
      if (!TIER_SPECS[sub.tier].allowRelay) {
        throw new StoreError('plan_gated_relay', 403, 'E2EE 4G/5G Cloud Relay requires Pro ($4.99/mo) or higher.');
      }
      const host = await this.findHost(tx, userId, input.host_id);
      if (!host) throw new StoreError('host_not_found', 404, 'Target Windows host not found');
      const device = await this.findDevice(tx, userId, input.client_device_id);
      if (!device) throw new StoreError('device_not_found', 404, 'Client device not found');
      validateRelayDevice(toClientDevice(device), input.client_public_key_fp);

      const [row] = await tx.insert(relaySessions).values({
        userId, hostId: host.id, clientDeviceId: device.id, region: input.preferred_region,
        transport: 'ws', status: 'active', priority: relayPriority(sub.tier),
      }).returning();
      await this.recordAudit(tx, userId, 'relay.session_allocated', { region: row.region }, host.id, device.id);
      return { session: toRelaySession(row), tier: sub.tier };
    });
  }

  private async requireKvmPlan(db: Database, userId: string) {
    const sub = await this.ensureSubscription(db, userId);
    const spec = TIER_SPECS[sub.tier];
    if (spec.kvmMode === 'none') {
      throw new StoreError('plan_gated_kvm', 403, 'Multi-PC KVM sharing requires Pro ($4.99/mo) or higher.');
    }
    return spec;
  }

  async getKvmMesh(userId: string) {
    return this.withAccount(userId, async (tx) => {
      await this.requireKvmPlan(tx, userId);
      const [existing] = await tx.select().from(kvmMeshes).where(eq(kvmMeshes.userId, userId));
      if (!existing) {
        const [row] = await tx.insert(kvmMeshes).values({ userId }).returning();
        return { mesh: toKvmMesh(row), peers: [] };
      }
      const peers = await tx.select().from(kvmPeerLinks)
        .where(and(eq(kvmPeerLinks.userId, userId), eq(kvmPeerLinks.meshId, existing.id)))
        .orderBy(kvmPeerLinks.sourceHostId, kvmPeerLinks.edge);
      return { mesh: toKvmMesh(existing), peers: peers.map(toKvmPeerLink) };
    });
  }

  async updateKvmMesh(userId: string, input: KvmMeshInput) {
    return this.withAccount(userId, async (tx) => {
      const spec = await this.requireKvmPlan(tx, userId);
      const ownedHosts = await tx.select({ id: hosts.id }).from(hosts).where(eq(hosts.userId, userId));
      validateKvmPeers(input.peers, new Set(ownedHosts.map((row) => row.id)), spec);

      const values = {
        enabled: input.enabled,
        clipboardSyncEnabled: input.clipboard_sync_enabled,
        updatedAt: new Date(),
      };
      const [mesh] = await tx.insert(kvmMeshes).values({ ...values, userId })
        .onConflictDoUpdate({ target: kvmMeshes.userId, set: values }).returning();
      await tx.delete(kvmPeerLinks).where(and(eq(kvmPeerLinks.userId, userId), eq(kvmPeerLinks.meshId, mesh.id)));
      const peers = input.peers.length === 0 ? [] : await tx.insert(kvmPeerLinks).values(input.peers.map((peer) => ({
        userId, meshId: mesh.id, sourceHostId: peer.source_host_id, targetHostId: peer.target_host_id, edge: peer.edge,
      }))).returning();
      return { mesh: toKvmMesh(mesh), peers: peers.map(toKvmPeerLink) };
    });
  }

  async deleteAccountCascade(userId: string): Promise<AccountDeletion> {
    return this.withAccount(userId, async (tx) => {
      const [sub] = await tx.select({
        provider: subscriptions.provider,
        providerSubId: subscriptions.providerSubId,
      }).from(subscriptions).where(eq(subscriptions.userId, userId));
      const openSessions = await tx.select({ id: relaySessions.id }).from(relaySessions)
        .where(and(eq(relaySessions.userId, userId), ne(relaySessions.status, 'closed')));
      const [hostCount] = await tx.select({ total: count() }).from(hosts).where(eq(hosts.userId, userId));
      const [deviceCount] = await tx.select({ total: count() }).from(clientDevices).where(eq(clientDevices.userId, userId));
      const [ticketCount] = await tx.select({ total: count() }).from(entitlementTickets)
        .where(eq(entitlementTickets.userId, userId));
      const [sessionCount] = await tx.select({ total: count() }).from(relaySessions).where(eq(relaySessions.userId, userId));
      const [linkCount] = await tx.select({ total: count() }).from(kvmPeerLinks).where(eq(kvmPeerLinks.userId, userId));

      await tx.delete(profiles).where(eq(profiles.id, userId));
      return {
        deleted: true,
        provider: sub?.provider ?? 'none',
        provider_sub_id: sub?.providerSubId ?? null,
        terminated_session_ids: openSessions.map((row) => row.id),
        wiped_counts: {
          hosts: hostCount.total,
          devices: deviceCount.total,
          entitlements: ticketCount.total,
          relay_sessions: sessionCount.total,
          kvm_links: linkCount.total,
        },
      };
    });
  }

  async getRecentAuditEvents(userId: string) {
    if (!uuid.test(userId)) return [];
    const rows = await this.db.select().from(auditEvents).where(eq(auditEvents.userId, userId))
      .orderBy(desc(auditEvents.createdAt), auditEvents.id).limit(20);
    return rows.map(toAuditEvent);
  }

  private async recordAudit(
    db: Database,
    userId: string,
    eventType: string,
    metadata: Record<string, unknown>,
    hostId: string | null = null,
    clientDeviceId: string | null = null,
  ) {
    await db.insert(auditEvents).values({ userId, eventType, metadata, hostId, clientDeviceId });
  }
}

export function createPostgresStore(db: Database) {
  return new PostgresTetherPaneStore(db);
}
