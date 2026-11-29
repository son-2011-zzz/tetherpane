import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { resolveAuthenticatedUser, unauthorizedResponse } from '@/lib/auth';
import { getEd25519KeyPair, signRelayTicket, type RelayTicketPayload } from '@/lib/crypto';
import { handleRouteError, parseJsonBody } from '@/lib/http';
import { getStore } from '@/lib/store';
import { TIER_SPECS } from '@/lib/tiers';

const relaySessionSchema = z.object({
  host_id: z.string().uuid(),
  client_device_id: z.string().uuid(),
  preferred_region: z.enum(['sin', 'iad', 'fra', 'nrt', 'sjc']).default('sin'),
  client_public_key_fp: z.string().trim().min(6).max(256).optional(),
});

export async function POST(req: NextRequest) {
  try {
    const user = await resolveAuthenticatedUser(req);
    if (!user) return unauthorizedResponse();

    const parsed = await parseJsonBody(req, relaySessionSchema);
    if ('response' in parsed) return parsed.response;

    const { session, tier } = await getStore().createRelaySession(user.id, parsed.data);
    const tierSpec = TIER_SPECS[tier];
    const issuedAt = new Date();
    const expiresAt = new Date(issuedAt.getTime() + 15 * 60 * 1000);

    const priority =
      tierSpec.relayPriority === 'priority'
        ? 3
        : tierSpec.relayPriority === 'high'
          ? 2
          : 1;

    const claims: Omit<RelayTicketPayload, 'role' | 'device_id'> = {
      session_id: session.id,
      user_id: user.id,
      host_id: session.host_id,
      region: session.region,
      tier,
      priority,
      issued_at_unix: Math.floor(issuedAt.getTime() / 1000),
      expires_at_unix: Math.floor(expiresAt.getTime() / 1000),
    };
    const relayTicket = signRelayTicket({ ...claims, role: 'client', device_id: session.client_device_id });
    const hostRelayTicket = signRelayTicket({ ...claims, role: 'host', device_id: session.host_id });

    const relayBase =
      process.env.NEXT_PUBLIC_RELAY_WS_URL?.replace(/\/$/, '') || 'ws://127.0.0.1:48300';

    return NextResponse.json(
      {
        session_id: session.id,
        region: session.region,
        relay_ws_url: `${relayBase}/relay/v1/tunnel`,
        relay_ticket: relayTicket,
        host_relay_ticket: hostRelayTicket,
        ticket_header: 'X-Relay-Ticket',
        public_key_pem: getEd25519KeyPair().publicKeyPem,
        expires_at: expiresAt.toISOString(),
      },
      { status: 201 },
    );
  } catch (err) {
    return handleRouteError(err);
  }
}
