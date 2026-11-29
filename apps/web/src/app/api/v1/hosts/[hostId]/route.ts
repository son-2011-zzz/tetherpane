import { NextRequest, NextResponse } from 'next/server';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { handleRouteError } from '@/lib/http';
import { getStore } from '@/lib/store';

export async function DELETE(
  req: NextRequest,
  context: { params: Promise<{ hostId: string }> },
) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();
    const { hostId } = await context.params;
    const result = await getStore().deleteHost(user.id, hostId);
    return NextResponse.json(result);
  } catch (err) {
    return handleRouteError(err);
  }
}
