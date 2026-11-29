import { NextRequest, NextResponse } from 'next/server';
import Stripe from 'stripe';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';
import { TIER_SPECS } from '@/lib/tiers';

const checkoutSchema = z.object({
  tier: z.enum(['free', 'pro', 'premium', 'ultra']),
  interval: z.enum(['month', 'year']).default('month'),
});

const priceEnvMap = {
  pro: { month: 'STRIPE_PRICE_PRO_MONTHLY', year: 'STRIPE_PRICE_PRO_YEARLY' },
  premium: { month: 'STRIPE_PRICE_PREMIUM_MONTHLY', year: 'STRIPE_PRICE_PREMIUM_YEARLY' },
  ultra: { month: 'STRIPE_PRICE_ULTRA_MONTHLY', year: 'STRIPE_PRICE_ULTRA_YEARLY' },
};

export async function POST(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    const parsed = await parseJsonBody(req, checkoutSchema);
    if ('response' in parsed) return parsed.response;
    const { tier, interval } = parsed.data;

    const store = getStore();
    const appOrigin = process.env.NEXT_PUBLIC_APP_URL?.replace(/\/$/, '') || 'http://localhost:3000';

    if (tier === 'free') {
      const current = await store.getOrCreateSubscription(user.id);
      const providerId = current.provider_sub_id;
      if (current.provider === 'stripe' && providerId &&
          !providerId.startsWith('sub_demo_') && !providerId.startsWith('sub_sandbox_')) {
        const secret = process.env.STRIPE_SECRET_KEY;
        if (!secret) {
          return NextResponse.json(
            { error: 'billing_unavailable', message: 'Stripe cancellation is currently unavailable.' },
            { status: 503 },
          );
        }
        const stripe = new Stripe(secret);
        await stripe.subscriptions.cancel(providerId);
      }
      const sub = await store.updateSubscription(
        user.id,
        {
          tier: 'free',
          provider: 'none',
          provider_sub_id: null,
          status: 'active',
          price_cents: 0,
          current_period_end: null,
        },
        { revokeStaleEntitlements: true },
      );
      return NextResponse.json({
        checkout_url: `${appOrigin}/billing?updated=free`,
        mode: 'downgraded_free',
        subscription: sub,
      });
    }

    const stripeSecret = process.env.STRIPE_SECRET_KEY;
    const configuredPriceId = process.env[priceEnvMap[tier][interval]];

    if (stripeSecret) {
      if (!configuredPriceId) {
        return NextResponse.json(
          { error: 'price_unavailable', message: 'This billing interval is currently unavailable.' },
          { status: 503 },
        );
      }
      const stripe = new Stripe(stripeSecret);
      const session = await stripe.checkout.sessions.create({
        mode: 'subscription',
        customer_email: user.email,
        line_items: [{ price: configuredPriceId, quantity: 1 }],
        metadata: { user_id: user.id, tier, interval },
        success_url: `${appOrigin}/billing?checkout=success&tier=${tier}`,
        cancel_url: `${appOrigin}/billing?checkout=canceled`,
      });
      return NextResponse.json({
        checkout_url: session.url,
        session_id: session.id,
        mode: 'stripe_live_or_test',
      });
    }

    if (process.env.NODE_ENV === 'production' || process.env.DATABASE_URL) {
      return NextResponse.json(
        { error: 'billing_unavailable', message: 'Stripe Checkout is currently unavailable.' },
        { status: 503 },
      );
    }

    // Local sandbox checkout simulation.
    const spec = TIER_SPECS[tier];
    const priceCents = interval === 'year' ? spec.annualPriceCents : spec.priceCents;
    const sub = await store.updateSubscription(
      user.id,
      {
        tier,
        provider: 'stripe',
        provider_customer_id: `cus_sandbox_${user.id.slice(0, 8)}`,
        provider_sub_id: `sub_sandbox_${tier}_${Date.now()}`,
        status: 'active',
        price_cents: priceCents,
        current_period_end: new Date(
          Date.now() + (interval === 'year' ? 365 : 30) * 24 * 3600 * 1000,
        ).toISOString(),
      },
      { revokeStaleEntitlements: true, recordInvoice: true },
    );

    return NextResponse.json({
      checkout_url: `${appOrigin}/billing?checkout=simulated&tier=${tier}`,
      mode: 'sandbox_simulated',
      subscription: sub,
    });
  } catch (err) {
    return handleRouteError(err);
  }
}
