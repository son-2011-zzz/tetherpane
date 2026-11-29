import { NextRequest, NextResponse } from 'next/server';
import { z } from 'zod';
import { getClientIp, parseJsonBody } from '@/lib/http';
import { checkRateLimit } from '@/lib/rate-limit';

const resetSchema = z.object({
  email: z.string().email().max(255),
});

export async function POST(req: NextRequest) {
  const rate = checkRateLimit(`reset:${getClientIp(req)}`, 10, 60_000);
  if (!rate.allowed) {
    return NextResponse.json(
      { error: 'rate_limited', message: 'Too many reset requests. Please wait a minute.' },
      { status: 429 },
    );
  }
  const parsed = await parseJsonBody(req, resetSchema);
  if ('response' in parsed) return parsed.response;

  // Always return neutral confirmation to avoid account enumeration.
  return NextResponse.json({
    sent: true,
    message: 'If an account matches that address, a password recovery link has been queued.',
  });
}
