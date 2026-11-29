import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { verifyStripeWebhookSignature } from '@/lib/crypto';
import { handleRouteError } from '@/lib/http';
import { getStore } from '@/lib/store';
import { updateWebhookSubscription } from '@/lib/store-rules';
import { TIER_SPECS, type SubscriptionTier } from '@/lib/tiers';

const stripeEventSchema = z.object({
  id: z.string().min(1),
  type: z.string().min(1),
  data: z.object({
    object: z.record(z.string(), z.unknown()),
  }),
});

function parseTier(raw: unknown): SubscriptionTier | null {
  if (raw === 'free' || raw === 'pro' || raw === 'premium' || raw === 'ultra') {
    return raw;
  }
  return null;
}

export async function POST(req: NextRequest) {
  try {
    const rawBody = await req.text();
    const sigHeader = req.headers.get('stripe-signature');
    const webhookSecret = process.env.STRIPE_WEBHOOK_SECRET;
    if (!webhookSecret) {
      return NextResponse.json({ error: 'webhook_unavailable' }, { status: 503 });
    }

    const verification = verifyStripeWebhookSignature(rawBody, sigHeader, webhookSecret);
    if (!verification.valid) {
      return NextResponse.json(
        { error: 'invalid_signature', reason: verification.reason },
        { status: 400 },
      );
    }

    let jsonBody: unknown;
    try {
      jsonBody = JSON.parse(rawBody);
    } catch {
      return NextResponse.json({ error: 'invalid_json' }, { status: 400 });
    }

    const parsed = stripeEventSchema.safeParse(jsonBody);
    if (!parsed.success) {
      return NextResponse.json(
        { error: 'validation_error', issues: parsed.error.issues },
        { status: 400 },
      );
    }

    const event = parsed.data;
    const ledger = await getStore().processWebhookEvent({
      provider: 'stripe',
      external_event_id: event.id,
      event_type: event.type,
    }, async (store) => {
      const obj = event.data.object;
      const metadata = (obj.metadata as Record<string, unknown> | undefined) ?? {};
      let userId = typeof metadata.user_id === 'string' ? metadata.user_id : null;
      const subId =
        typeof obj.subscription === 'string'
          ? obj.subscription
          : typeof obj.id === 'string' && obj.id.startsWith('sub_')
            ? obj.id
            : null;

      if (!userId && subId) {
        const existing = await store.findSubscriptionByProviderSub('stripe', subId);
        userId = existing?.user_id ?? null;
      }

      if (userId) {
        const tier = parseTier(metadata.tier);
        switch (event.type) {
          case 'checkout.session.completed': {
            const nextTier = tier ?? 'pro';
            await updateWebhookSubscription(
              store,
              userId,
              {
                tier: nextTier,
                provider: 'stripe',
                provider_customer_id: typeof obj.customer === 'string' ? obj.customer : null,
                provider_sub_id: subId,
                status: 'active',
                price_cents: TIER_SPECS[nextTier].priceCents,
                current_period_end: new Date(Date.now() + 30 * 24 * 3600 * 1000).toISOString(),
              },
              { revokeStaleEntitlements: true, recordInvoice: true },
            );
            break;
          }
          case 'customer.subscription.updated': {
            const nextTier = tier ?? 'pro';
            const statusRaw = typeof obj.status === 'string' ? obj.status : 'active';
            const mappedStatus =
              statusRaw === 'past_due'
                ? 'past_due'
                : statusRaw === 'canceled'
                  ? 'canceled'
                  : 'active';
            await updateWebhookSubscription(
              store,
              userId,
              {
                tier: mappedStatus === 'canceled' ? 'free' : nextTier,
                provider: 'stripe',
                provider_sub_id: subId,
                status: mappedStatus,
              },
              { revokeStaleEntitlements: true },
            );
            break;
          }
          case 'customer.subscription.deleted': {
            await updateWebhookSubscription(
              store,
              userId,
              {
                tier: 'free',
                provider: 'stripe',
                provider_sub_id: subId,
                status: 'canceled',
                price_cents: 0,
              },
              { revokeStaleEntitlements: true },
            );
            break;
          }
          case 'invoice.payment_failed': {
            await updateWebhookSubscription(
              store,
              userId,
              { status: 'past_due' },
              { revokeStaleEntitlements: false },
            );
            break;
          }
          default:
            break;
        }
      }
      return userId;
    });

    if (!ledger.inserted) {
      return NextResponse.json({ received: true, duplicate: true, event_id: event.id });
    }

    return NextResponse.json({
      received: true,
      duplicate: false,
      event_id: event.id,
      handled_user_id: ledger.value,
    });
  } catch (err) {
    return handleRouteError(err);
  }
}
