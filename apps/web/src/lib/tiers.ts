export type SubscriptionTier = 'free' | 'pro' | 'premium' | 'ultra';
export type KvmMode = 'none' | 'same_os_2' | 'cross_os_2' | 'multi_4edge';

export interface TierSpec {
  id: SubscriptionTier;
  name: string;
  priceCents: number;
  priceLabel: string;
  annualPriceCents: number;
  annualMonthlyLabel: string;
  annualTotalLabel: string;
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
    annualTotalLabel: '$0 forever',
    tagline: 'Free forever on local Wi-Fi — no account required',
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
      '1 Windows PC on LAN (no account needed)',
      '1080p @ 30 FPS + HiDPI Virtual Extended Display',
      'Host Privacy Screen & low-latency PC audio',
      '56 neural TTS voices + offline STT + 1 local Personal Voice slot',
      'Up to 5 MB attachments + 13-tool local MCP server',
    ],
  },
  pro: {
    id: 'pro',
    name: 'Pro',
    priceCents: 499,
    priceLabel: '$4.99',
    annualPriceCents: 4900,
    annualMonthlyLabel: '$4.08',
    annualTotalLabel: '$49/yr',
    tagline: 'For solo builders roaming over E2EE 4G/5G relay',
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
      'Up to 2 linked Windows PCs',
      'Zero-knowledge E2EE 4G/5G Cloud Relay',
      '2K (1440p) @ 60 FPS hardware streaming',
      '20 MB attachments + 2 local Personal Voice slots',
      '2-PC same-OS KVM + transient RAM-only clipboard',
    ],
  },
  premium: {
    id: 'premium',
    name: 'Premium',
    priceCents: 999,
    priceLabel: '$9.99',
    annualPriceCents: 9900,
    annualMonthlyLabel: '$8.25',
    annualTotalLabel: '$99/yr',
    tagline: 'Studio 4K clarity, chunked sync & Device Lock',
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
      'Up to 5 linked Windows PCs',
      'Priority E2EE Cloud Relay + 4K @ 60 FPS streaming',
      'Unlimited chunked video & file sync',
      '5 local Personal Voice slots (raw WAV auto-purged)',
      'Hardware-bound Device Lock + instant HTTP 403 revocation',
    ],
  },
  ultra: {
    id: 'ultra',
    name: 'Ultra',
    priceCents: 1990,
    priceLabel: '$19.90',
    annualPriceCents: 19900,
    annualMonthlyLabel: '$16.58',
    annualTotalLabel: '$199/yr',
    tagline: 'Text-Sharp 4:4:4 at 4K 120 FPS, stylus & 10-PC KVM',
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
      'Up to 10 linked Windows PCs + top-priority relay',
      '4K @ 120 FPS with crisp Text-Sharp 4:4:4 color accuracy',
      'Wacom & Android stylus pressure + tilt forwarding',
      '4-edge multi-PC KVM mesh & mixed-DPI layout stitching',
      'Unlimited local Personal Voice slots + 24h Ed25519 tickets',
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
