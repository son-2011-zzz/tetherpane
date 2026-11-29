import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';
import { mapGooglePlayProductToTier, TIER_SPECS } from '@/lib/tiers';

const verifySchema = z.object({
  purchase_token: z.string().min(8).max(512),
  product_id: z.string().min(3).max(128),
  host_id: z.string().uuid().optional(),
  hardware_fp_hash: z.string().min(4).max(256).optional(),
});

export async function POST(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    if (process.env.NODE_ENV === 'production' || process.env.DATABASE_URL) {
      return NextResponse.json(
        { error: 'play_verification_unavailable', message: 'Google Play verification is unavailable.' },
        { status: 503 },
      );
    }

    const parsed = await parseJsonBody(req, verifySchema);
    if ('response' in parsed) return parsed.response;
    const { purchase_token, product_id, host_id, hardware_fp_hash } = parsed.data;

    const tier = mapGooglePlayProductToTier(product_id);
    if (!tier) {
      return NextResponse.json(
        { error: 'unknown_product_id', message: `Unsupported Google Play product: ${product_id}` },
        { status: 400 },
      );
    }

    const store = getStore();
    const subscription = await store.updateSubscription(
      user.id,
      {
        tier,
        provider: 'google_play',
        provider_sub_id: purchase_token,
        status: 'active',
        price_cents: TIER_SPECS[tier].priceCents,
        current_period_end: new Date(Date.now() + 30 * 24 * 3600 * 1000).toISOString(),
      },
      { revokeStaleEntitlements: true, recordInvoice: true },
    );

    let entitlement_ticket = null;
    if (host_id && hardware_fp_hash) {
      entitlement_ticket = await store.issueEntitlementTicket(user.id, host_id, hardware_fp_hash);
    }

    return NextResponse.json({
      verified: true,
      subscription,
      entitlement_ticket,
      entitlement_ticket_token: entitlement_ticket?.token ?? null,
    });
  } catch (err) {
    return handleRouteError(err);
  }
}
