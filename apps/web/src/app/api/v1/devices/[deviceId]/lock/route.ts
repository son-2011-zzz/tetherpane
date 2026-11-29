import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';

const lockSchema = z.object({
  enabled: z.boolean(),
});

export async function PATCH(
  req: NextRequest,
  context: { params: Promise<{ deviceId: string }> },
) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    const parsed = await parseJsonBody(req, lockSchema);
    if ('response' in parsed) return parsed.response;

    const { deviceId } = await context.params;
    const device = await getStore().setDeviceLock(user.id, deviceId, parsed.data.enabled);
    return NextResponse.json({ device });
  } catch (err) {
    return handleRouteError(err);
  }
}
