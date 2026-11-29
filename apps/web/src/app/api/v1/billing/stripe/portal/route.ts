import { NextRequest, NextResponse } from 'next/server';
import Stripe from 'stripe';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError } from '@/lib/http';
import { getStore } from '@/lib/store';

export async function POST(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    const store = getStore();
    const sub = await store.getOrCreateSubscription(user.id);
    const appOrigin = process.env.NEXT_PUBLIC_APP_URL?.replace(/\/$/, '') || 'http://localhost:3000';

    if (
      process.env.STRIPE_SECRET_KEY &&
      sub.provider_customer_id &&
      !sub.provider_customer_id.startsWith('cus_demo_') &&
      !sub.provider_customer_id.startsWith('cus_sandbox_')
    ) {
      const stripe = new Stripe(process.env.STRIPE_SECRET_KEY);
      const portalSession = await stripe.billingPortal.sessions.create({
        customer: sub.provider_customer_id,
        return_url: `${appOrigin}/billing`,
      });
      return NextResponse.json({ portal_url: portalSession.url, mode: 'stripe' });
    }

    return NextResponse.json({
      portal_url: `${appOrigin}/billing?portal=sandbox`,
      mode: 'sandbox_simulated',
    });
  } catch (err) {
    return handleRouteError(err);
  }
}
