import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';

const updateKvmSchema = z.object({
  enabled: z.boolean(),
  clipboard_sync_enabled: z.boolean(),
  peers: z
    .array(
      z.object({
        source_host_id: z.string().uuid(),
        target_host_id: z.string().uuid(),
        edge: z.enum(['top', 'right', 'bottom', 'left']),
      }),
    )
    .max(40),
});

export async function GET(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();
    const result = await getStore().getKvmMesh(user.id);
    return NextResponse.json(result);
  } catch (err) {
    return handleRouteError(err);
  }
}

export async function PUT(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();
    const parsed = await parseJsonBody(req, updateKvmSchema);
    if ('response' in parsed) return parsed.response;
    const result = await getStore().updateKvmMesh(user.id, parsed.data);
    return NextResponse.json(result);
  } catch (err) {
    return handleRouteError(err);
  }
}
