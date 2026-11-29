import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { attachSessionCookie, resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { hashPassword, signSessionCookieValue, verifyPassword } from '@/lib/crypto';
import { getClientIp, handleRouteError, parseJsonBody } from '@/lib/http';
import { checkRateLimit } from '@/lib/rate-limit';
import { DEMO_USER_EMAIL, DEMO_USER_ID, getStore } from '@/lib/store';

const sessionSchema = z.object({
  mode: z.enum(['signin', 'signup', 'oauth', 'bootstrap']).default('bootstrap'),
  email: z.string().email().max(255),
  password: z.string().min(8).max(128).optional(),
  display_name: z.string().trim().min(1).max(120).optional(),
  auth_provider: z.enum(['email', 'google']).default('email'),
});

export async function POST(req: NextRequest) {
  try {
    const rate = checkRateLimit(`auth:${getClientIp(req)}`, 30, 60_000);
    if (!rate.allowed) {
      return NextResponse.json(
        { error: 'rate_limited', message: 'Too many authentication attempts. Try again shortly.' },
        { status: 429 },
      );
    }

    const parsed = await parseJsonBody(req, sessionSchema);
    if ('response' in parsed) return parsed.response;
    const body = parsed.data;
    const store = getStore();

    if (body.mode === 'signin') {
      const existing = await store.getProfileByEmail(body.email);
      if (!existing || (existing.id === DEMO_USER_ID &&
          (process.env.NODE_ENV === 'production' || process.env.DATABASE_URL)) ||
          !body.password || !existing.password_hash || !verifyPassword(body.password, existing.password_hash)) {
        return NextResponse.json(
          { error: 'invalid_credentials', message: 'Invalid email or password.' },
          { status: 401 },
        );
      }
      const subscription = await store.getOrCreateSubscription(existing.id);
      const { password_hash: _omit, ...safeUser } = existing;
      void _omit;
      const res = NextResponse.json({
        user: safeUser,
        subscription,
        access_token: signSessionCookieValue(existing.id),
      });
      return attachSessionCookie(res, existing.id);
    }

    if (body.mode === 'signup') {
      if (!body.password) {
        return NextResponse.json(
          { error: 'validation_error', message: 'Password is required for email signup.' },
          { status: 400 },
        );
      }
      const { user, subscription } = await store.upsertUserSession({
        createOnly: true,
        email: body.email,
        display_name: body.display_name,
        auth_provider: 'email',
        password_hash: hashPassword(body.password),
      });
      const { password_hash: _omit, ...safeUser } = user;
      void _omit;
      const res = NextResponse.json(
        { user: safeUser, subscription, access_token: signSessionCookieValue(user.id) },
        { status: 201 },
      );
      return attachSessionCookie(res, user.id);
    }

    // The development OAuth mock may open only the seeded workspace.
    let user;
    if (body.mode === 'oauth') {
      if (process.env.NODE_ENV !== 'development' || process.env.DATABASE_URL ||
          body.email.toLowerCase() !== DEMO_USER_EMAIL) {
        return NextResponse.json(
          { error: 'oauth_unavailable', message: 'Google sign-in is unavailable.' },
          { status: 403 },
        );
      }
      user = await store.getProfileById(DEMO_USER_ID);
    } else {
      user = await resolveAuthenticatedUser(req, { allowDemoHeader: false });
    }
    if (!user) return unauthorizedResponse();
    const subscription = await store.getOrCreateSubscription(user.id);
    const { password_hash: _omit, ...safeUser } = user;
    void _omit;
    const res = NextResponse.json({
      user: safeUser,
      subscription,
      access_token: signSessionCookieValue(user.id),
    });
    return attachSessionCookie(res, user.id);
  } catch (err) {
    return handleRouteError(err);
  }
}
