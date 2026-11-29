import crypto from 'node:crypto';
import { signEntitlementTicket } from './crypto';
import { TIER_SPECS, type TierSpec, type SubscriptionTier } from './tiers';
import { StoreError } from './store-contract';
import type {
  AccountOverview, ClientDeviceRecord, HostRecord, InvoiceRecord, KvmMeshInput,
  ProfileRecord, SubscriptionPatch, SubscriptionRecord, SubscriptionUpdateOptions, TetherPaneStore,
} from './store-contract';

export function buildAccountOverview(
  profile: ProfileRecord,
  subscription: SubscriptionRecord,
  hosts: HostRecord[],
  devices: ClientDeviceRecord[],
  invoices: InvoiceRecord[],
  activeRelaySessions: number,
): AccountOverview {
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
    active_relay_sessions: activeRelaySessions,
  };
}

export function signHostEntitlement(host: HostRecord, sub: SubscriptionRecord, issuedAt: Date) {
  const activeTier: SubscriptionTier =
    sub.status === 'active' || sub.status === 'past_due' ? sub.tier : 'free';
  const spec = TIER_SPECS[activeTier];
  const expiresAt = new Date(issuedAt.getTime() + 24 * 3600 * 1000);

  return signEntitlementTicket({
    id: crypto.randomUUID(),
    user_id: host.user_id,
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
}

export function validateKvmPeers(
  peers: KvmMeshInput['peers'],
  userHostIds: ReadonlySet<string>,
  spec: TierSpec,
) {
  const seenEdges = new Set<string>();
  const referencedHosts = new Set<string>();

  for (const peer of peers) {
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
}

export function validateRelayDevice(device: ClientDeviceRecord, fingerprint?: string) {
  if (device.status === 'revoked') {
    throw new StoreError(
      'device_revoked',
      403,
      'Access denied: this device has been revoked.',
    );
  }
  if (device.device_lock_enforced) {
    if (!fingerprint || fingerprint !== device.public_key_fp) {
      throw new StoreError(
        'device_lock_mismatch',
        403,
        'Device Lock rejected this session: cryptographic device fingerprint mismatch.',
      );
    }
  }
}

export function relayPriority(tier: SubscriptionTier) {
  switch (TIER_SPECS[tier].relayPriority) {
    case 'priority': return 3;
    case 'high': return 2;
    default: return 1;
  }
}

export async function updateWebhookSubscription(
  store: TetherPaneStore,
  userId: string,
  patch: SubscriptionPatch,
  options?: SubscriptionUpdateOptions,
) {
  try {
    await store.updateSubscription(userId, patch, options);
  } catch (error) {
    // A provider can deliver an event after the corresponding account was erased.
    if (!StoreError.is(error) || error.code !== 'not_found') throw error;
  }
}
