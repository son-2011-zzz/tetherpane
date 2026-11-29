import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';

const entitlementSchema = z.object({
  hardware_fp_hash: z.string().trim().min(4).max(256),
});

export async function POST(
  req: NextRequest,
  context: { params: Promise<{ hostId: string }> },
) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    const parsed = await parseJsonBody(req, entitlementSchema);
    if ('response' in parsed) return parsed.response;

    const { hostId } = await context.params;
    const entitlement_ticket = await getStore().issueEntitlementTicket(
      user.id,
      hostId,
      parsed.data.hardware_fp_hash,
    );

    return NextResponse.json({ entitlement_ticket });
  } catch (err) {
    return handleRouteError(err);
  }
}
