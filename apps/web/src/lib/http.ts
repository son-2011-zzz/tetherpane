import { NextRequest, NextResponse } from 'next/server';
import { ZodError, type ZodTypeAny } from 'zod';
import { StoreError } from './store';

export async function parseJsonBody<T extends ZodTypeAny>(
  req: NextRequest,
  schema: T,
): Promise<{ data: ReturnType<T['parse']> } | { response: NextResponse }> {
  let raw: unknown;
  try {
    raw = await req.json();
  } catch {
    return {
      response: NextResponse.json(
        { error: 'invalid_json', message: 'Request body must be valid JSON.' },
        { status: 400 },
      ),
    };
  }
  const parsed = schema.safeParse(raw);
  if (!parsed.success) {
    return {
      response: NextResponse.json(
        {
          error: 'validation_error',
          message: 'Input validation failed.',
          issues: parsed.error.issues.map((i) => ({
            path: i.path.join('.'),
            message: i.message,
          })),
        },
        { status: 400 },
      ),
    };
  }
  return { data: parsed.data };
}

export function handleRouteError(err: unknown): NextResponse {
  if (err instanceof StoreError) {
    return NextResponse.json(
      { error: err.code, message: err.message },
      { status: err.statusCode },
    );
  }
  if (err instanceof ZodError) {
    return NextResponse.json(
      { error: 'validation_error', issues: err.issues },
      { status: 400 },
    );
  }
  return NextResponse.json(
    { error: 'internal_error', message: 'An unexpected server error occurred.' },
    { status: 500 },
  );
}

export function getClientIp(req: NextRequest): string {
  return (
    req.headers.get('x-forwarded-for')?.split(',')[0]?.trim() ||
    req.headers.get('x-real-ip') ||
    '127.0.0.1'
  );
}
