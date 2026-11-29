import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';

export async function GET(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();
    const overview = await getStore().getAccountOverview(user.id);
    return NextResponse.json(overview);
  } catch (err) {
    return handleRouteError(err);
  }
}

const patchSchema = z.object({
  display_name: z.string().trim().min(1).max(120),
});

export async function PATCH(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();
    const parsed = await parseJsonBody(req, patchSchema);
    if ('response' in parsed) return parsed.response;
    const updated = await getStore().updateProfileDisplayName(user.id, parsed.data.display_name);
    const { password_hash: _omit, ...safeProfile } = updated;
    void _omit;
    return NextResponse.json({ profile: safeProfile });
  } catch (err) {
    return handleRouteError(err);
  }
}
