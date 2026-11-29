export type SubscriptionTier = 'free' | 'pro' | 'premium' | 'ultra';
export type KvmMode = 'none' | 'same_os_2' | 'cross_os_2' | 'multi_4edge';

export interface TierSpec {
  id: SubscriptionTier;
  name: string;
  priceCents: number;
  priceLabel: string;
  annualPriceCents: number;
  annualMonthlyLabel: string;
  tagline: string;
  maxPcs: number;
  maxResW: number;
  maxResH: number;
  maxFps: number;
  allowRelay: boolean;
  relayPriority: 'none' | 'standard' | 'high' | 'priority';
  allowDeviceLock: boolean;
  allow444Stylus: boolean;
  kvmMode: KvmMode;
  maxKvmPeers: number;
  features: string[];
}

export const TIER_SPECS: Record<SubscriptionTier, TierSpec> = {
  free: {
    id: 'free',
    name: 'Free',
    priceCents: 0,
    priceLabel: '$0',
    annualPriceCents: 0,
    annualMonthlyLabel: '$0',
    tagline: 'Local-first LAN remote desktop & virtual display',
    maxPcs: 1,
    maxResW: 1920,
    maxResH: 1080,
    maxFps: 30,
    allowRelay: false,
    relayPriority: 'none',
    allowDeviceLock: false,
    allow444Stylus: false,
    kvmMode: 'none',
    maxKvmPeers: 0,
    features: [
      '1 linked Windows host PC',
      'LAN Remote Desktop up to 1080p 30 FPS',
      'HiDPI Virtual Extended Display on LAN',
      'Touch, 320ms hold-drag, trackpad & pinned keyboard',
      'Host privacy curtain & low-latency PC audio',
    ],
  },
  pro: {
    id: 'pro',
    name: 'Pro',
    priceCents: 499,
    priceLabel: '$4.99',
    annualPriceCents: 4990,
    annualMonthlyLabel: '$4.16',
    tagline: 'E2EE 4G/5G cloud relay & smooth 2K 60 FPS',
    maxPcs: 2,
    maxResW: 2560,
    maxResH: 1440,
    maxFps: 60,
    allowRelay: true,
    relayPriority: 'standard',
    allowDeviceLock: false,
    allow444Stylus: false,
    kvmMode: 'same_os_2',
    maxKvmPeers: 2,
    features: [
      'Up to 2 linked Windows host PCs',
      'Up to 2K (1440p) 60 FPS hardware streaming',
      'End-to-end encrypted 4G/5G Cloud Relay',
      '2-PC same-OS KVM mouse, keyboard & clipboard',
      '24-hour Ed25519 offline-grace entitlement tickets',
    ],
  },
  premium: {
    id: 'premium',
    name: 'Premium',
    priceCents: 999,
    priceLabel: '$9.99',
    annualPriceCents: 9990,
    annualMonthlyLabel: '$8.33',
    tagline: '4K 60 FPS clarity & hardware-bound Device Lock',
    maxPcs: 5,
    maxResW: 3840,
    maxResH: 2160,
    maxFps: 60,
    allowRelay: true,
    relayPriority: 'high',
    allowDeviceLock: true,
    allow444Stylus: false,
    kvmMode: 'cross_os_2',
    maxKvmPeers: 5,
    features: [
      'Up to 5 linked Windows host PCs',
      'Up to 4K 60 FPS Remote & Virtual Extended Display',
      'Hardware-bound Device Lock & instant HTTP 403 revocation',
      'High-priority regional E2EE Cloud Relay routing',
      'Multi-PC KVM & transient in-memory clipboard sync',
    ],
  },
  ultra: {
    id: 'ultra',
    name: 'Ultra',
    priceCents: 1990,
    priceLabel: '$19.90',
    annualPriceCents: 19900,
    annualMonthlyLabel: '$16.58',
    tagline: '4K 120 FPS 4:4:4 chroma, stylus tilt & 10-PC KVM',
    maxPcs: 10,
    maxResW: 3840,
    maxResH: 2160,
    maxFps: 120,
    allowRelay: true,
    relayPriority: 'priority',
    allowDeviceLock: true,
    allow444Stylus: true,
    kvmMode: 'multi_4edge',
    maxKvmPeers: 10,
    features: [
      'Up to 10 linked Windows host PCs',
      '4K 120 FPS with 4:4:4 chroma subsampling',
      'Wacom & stylus pressure + tilt forwarding',
      'Up to 10-PC 4-edge KVM mesh & mixed-DPI stitching',
      'Priority lowest-latency E2EE Cloud Relay tier',
    ],
  },
};

export const TIER_ORDER: SubscriptionTier[] = ['free', 'pro', 'premium', 'ultra'];

export function isPaidTier(tier: SubscriptionTier): boolean {
  return tier !== 'free';
}

export function canUseRelay(tier: SubscriptionTier): boolean {
  return TIER_SPECS[tier].allowRelay;
}

export function canUseDeviceLock(tier: SubscriptionTier): boolean {
  return TIER_SPECS[tier].allowDeviceLock;
}

export function mapGooglePlayProductToTier(productId: string): SubscriptionTier | null {
  const normalized = productId.toLowerCase();
  if (normalized.includes('ultra')) return 'ultra';
  if (normalized.includes('premium')) return 'premium';
  if (normalized.includes('pro')) return 'pro';
  return null;
}
