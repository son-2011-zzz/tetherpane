import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';

const registerHostSchema = z.object({
  name: z.string().trim().min(1).max(120),
  hardware_fp_hash: z.string().trim().min(4).max(256),
  os_platform: z.literal('windows').default('windows'),
  app_version: z.string().trim().min(1).max(40).default('0.1.0'),
  monitors_count: z.number().int().min(0).max(16).optional(),
  vdd_installed: z.boolean().optional(),
});

export async function POST(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    const parsed = await parseJsonBody(req, registerHostSchema);
    if ('response' in parsed) return parsed.response;

    const result = await getStore().registerHost(user.id, parsed.data);
    return NextResponse.json(result, { status: 201 });
  } catch (err) {
    return handleRouteError(err);
  }
}
