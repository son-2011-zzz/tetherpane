import { NextRequest, NextResponse } from 'next/server';
import { signSessionCookieValue, verifySessionCookieValue } from './crypto';
import { DEMO_USER_ID, getStore, type ProfileRecord } from './store';

export const SESSION_COOKIE_NAME = 'tetherpane_session';

export function attachSessionCookie(res: NextResponse, userId: string): NextResponse {
  res.cookies.set(SESSION_COOKIE_NAME, signSessionCookieValue(userId), {
    httpOnly: true,
    sameSite: 'lax',
    secure: process.env.NODE_ENV === 'production',
    path: '/',
    maxAge: 60 * 60 * 24 * 14,
  });
  return res;
}

export function clearSessionCookie(res: NextResponse): NextResponse {
  res.cookies.set(SESSION_COOKIE_NAME, '', {
    httpOnly: true,
    sameSite: 'lax',
    secure: process.env.NODE_ENV === 'production',
    path: '/',
    maxAge: 0,
  });
  return res;
}

/**
 * Resolves the authenticated user from:
 * 1. Signed HTTP-only `tetherpane_session` cookie
 * 2. `Authorization: Bearer <signed-token>` (for Windows Host / Android Client API calls)
 * 3. In non-production dev/demo mode when no auth header/cookie is set and allowDemoFallback is true,
 *    falls back to the seeded demo account only if explicitly requested via X-Demo-Session: 1.
 */
export async function resolveAuthenticatedUser(
  req: NextRequest,
  options?: { allowDemoHeader?: boolean },
): Promise<ProfileRecord | null> {
  const store = getStore();

  const cookieVal = req.cookies.get(SESSION_COOKIE_NAME)?.value;
  const cookieUserId = verifySessionCookieValue(cookieVal);
  if (cookieUserId) {
    return store.getProfileById(cookieUserId);
  }

  const authHeader = req.headers.get('authorization');
  if (authHeader?.toLowerCase().startsWith('bearer ')) {
    const token = authHeader.slice(7).trim();
    const verifiedUserId = verifySessionCookieValue(token);
    if (verifiedUserId) {
      return store.getProfileById(verifiedUserId);
    }
  }

  if (process.env.NODE_ENV === 'development' && !process.env.DATABASE_URL &&
      options?.allowDemoHeader !== false && req.headers.get('x-demo-session') === '1') {
    return store.getProfileById(DEMO_USER_ID);
  }

  return null;
}

export function unauthorizedResponse() {
  return NextResponse.json(
    { error: 'unauthorized', message: 'Authentication required. Please sign in.' },
    { status: 401 },
  );
}
