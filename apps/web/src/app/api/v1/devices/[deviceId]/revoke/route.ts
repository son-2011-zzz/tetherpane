import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { dispatchRelayKillSessions } from '@/lib/relay-kill';
import { getStore } from '@/lib/store';

const revokeSchema = z.object({
  reason: z.string().trim().min(1).max(240).default('user_revoked'),
});

export async function GET(
  req: NextRequest,
  context: { params: Promise<{ deviceId: string }> },
) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();
    const { deviceId } = await context.params;
    const device = await getStore().getDevice(user.id, deviceId);
    if (!device) {
      return NextResponse.json({ error: 'device_not_found' }, { status: 404 });
    }
    if (device.status === 'revoked') {
      return NextResponse.json(
        { error: 'device_revoked', revoked: true, message: 'Device access has been revoked.' },
        { status: 403 },
      );
    }
    return NextResponse.json({ revoked: false, device });
  } catch (err) {
    return handleRouteError(err);
  }
}

export async function POST(
  req: NextRequest,
  context: { params: Promise<{ deviceId: string }> },
) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    const parsed = await parseJsonBody(req, revokeSchema);
    if ('response' in parsed) return parsed.response;

    const { deviceId } = await context.params;
    const { device, terminated_session_ids } = await getStore().revokeDevice(
      user.id,
      deviceId,
      parsed.data.reason,
    );

    const killDispatch = await dispatchRelayKillSessions({
      session_ids: terminated_session_ids,
      user_id: user.id,
      device_id: device.id,
      reason: parsed.data.reason,
    });

    return NextResponse.json({
      revoked: true,
      device,
      terminated_sessions: terminated_session_ids.length,
      relay_kill_dispatched: killDispatch.delivered,
    });
  } catch (err) {
    return handleRouteError(err);
  }
}
