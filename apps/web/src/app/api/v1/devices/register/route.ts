import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';

const registerDeviceSchema = z.object({
  device_name: z.string().trim().min(1).max(120),
  platform: z.enum(['android', 'web_preview']).default('android'),
  public_key_fp: z.string().trim().min(6).max(256),
  host_id: z.string().uuid().nullable().optional(),
});

export async function POST(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    const parsed = await parseJsonBody(req, registerDeviceSchema);
    if ('response' in parsed) return parsed.response;

    const device = await getStore().registerDevice(user.id, parsed.data);
    return NextResponse.json({ device }, { status: 201 });
  } catch (err) {
    return handleRouteError(err);
  }
}
