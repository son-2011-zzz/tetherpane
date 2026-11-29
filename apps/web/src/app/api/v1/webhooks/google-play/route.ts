import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';
import { updateWebhookSubscription } from '@/lib/store-rules';
import { mapGooglePlayProductToTier } from '@/lib/tiers';

const rtdnEnvelopeSchema = z.object({
  message: z.object({
    messageId: z.string().min(1),
    data: z.string().min(1),
  }),
});

const rtdnPayloadSchema = z.object({
  subscriptionNotification: z
    .object({
      notificationType: z.number().int(),
      purchaseToken: z.string().min(4),
      subscriptionId: z.string().min(2),
    })
    .optional(),
});

export async function POST(req: NextRequest) {
  try {
    const expectedToken = process.env.GOOGLE_PLAY_PUBSUB_VERIFICATION_TOKEN;
    if (!expectedToken && (process.env.NODE_ENV === 'production' || process.env.DATABASE_URL)) {
      return NextResponse.json({ error: 'webhook_unavailable' }, { status: 503 });
    }
    if (expectedToken) {
      const auth = req.headers.get('authorization');
      if (auth !== `Bearer ${expectedToken}`) {
        return NextResponse.json({ error: 'unauthorized_pubsub' }, { status: 401 });
      }
    }

    const parsed = await parseJsonBody(req, rtdnEnvelopeSchema);
    if ('response' in parsed) return parsed.response;

    const { messageId, data } = parsed.data.message;
    let decoded: unknown;
    try {
      decoded = JSON.parse(Buffer.from(data, 'base64').toString('utf8'));
    } catch {
      return NextResponse.json({ error: 'invalid_base64_payload' }, { status: 400 });
    }

    const notif = rtdnPayloadSchema.safeParse(decoded);
    if (!notif.success) {
      return NextResponse.json({ error: 'invalid_rtdn_payload' }, { status: 400 });
    }

    const ledger = await getStore().processWebhookEvent({
      provider: 'google_play',
      external_event_id: messageId,
      event_type: `rtdn_${notif.data.subscriptionNotification?.notificationType ?? 'unknown'}`,
    }, async (store) => {
      const subNotif = notif.data.subscriptionNotification;
      if (subNotif) {
        const existing = await store.findSubscriptionByProviderSub(
          'google_play',
          subNotif.purchaseToken,
        );
        if (existing) {
          // 3=CANCELED, 12=REVOKED, 13=EXPIRED
          if ([3, 12, 13].includes(subNotif.notificationType)) {
            await updateWebhookSubscription(
              store,
              existing.user_id,
              { tier: 'free', status: 'canceled', price_cents: 0 },
              { revokeStaleEntitlements: true },
            );
          } else {
            const tier = mapGooglePlayProductToTier(subNotif.subscriptionId) ?? existing.tier;
            await updateWebhookSubscription(
              store,
              existing.user_id,
              { tier, status: 'active' },
              { revokeStaleEntitlements: true },
            );
          }
        }
      }
    });

    if (!ledger.inserted) {
      return NextResponse.json({ received: true, duplicate: true, message_id: messageId });
    }

    return NextResponse.json({ received: true, duplicate: false, message_id: messageId });
  } catch (err) {
    return handleRouteError(err);
  }
}
