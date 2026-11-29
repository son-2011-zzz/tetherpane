import { NextRequest, NextResponse } from 'next/server';
import Stripe from 'stripe';
import { z } from 'zod';
import { clearSessionCookie, resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { dispatchRelayKillSessions } from '@/lib/relay-kill';
import { getStore } from '@/lib/store';

const deleteSchema = z.object({
  confirm_email: z.string().email().max(255),
});

export async function POST(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    const parsed = await parseJsonBody(req, deleteSchema);
    if ('response' in parsed) return parsed.response;

    if (parsed.data.confirm_email.trim().toLowerCase() !== user.email.toLowerCase()) {
      return NextResponse.json(
        {
          error: 'email_confirmation_mismatch',
          message: 'Confirmation email does not match your signed-in account.',
        },
        { status: 400 },
      );
    }

    const store = getStore();
    const subscription = await store.getOrCreateSubscription(user.id);
    const providerId = subscription.provider_sub_id;

    let stripeCanceled = false;
    if (
      subscription.provider === 'stripe' &&
      providerId &&
      !providerId.startsWith('sub_demo_') &&
      !providerId.startsWith('sub_sandbox_')
    ) {
      const secret = process.env.STRIPE_SECRET_KEY;
      if (!secret) {
        return NextResponse.json(
          { error: 'billing_unavailable', message: 'Stripe cancellation is currently unavailable.' },
          { status: 503 },
        );
      }
      const stripe = new Stripe(secret);
      await stripe.subscriptions.cancel(providerId);
      stripeCanceled = true;
    }

    const result = await store.deleteAccountCascade(user.id);
    const killDispatch = await dispatchRelayKillSessions({
      session_ids: result.terminated_session_ids,
      user_id: user.id,
      reason: 'gdpr_account_deleted',
    });

    const res = NextResponse.json({
      deleted: true,
      stripe_subscription_canceled: stripeCanceled,
      terminated_sessions: result.terminated_session_ids.length,
      relay_kill_dispatched: killDispatch.delivered,
      wiped_counts: result.wiped_counts,
    });
    return clearSessionCookie(res);
  } catch (err) {
    return handleRouteError(err);
  }
}
