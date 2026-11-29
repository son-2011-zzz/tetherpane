interface Bucket {
  count: number;
  resetAt: number;
}

const globalForRate = globalThis as unknown as { __tetherpaneRateBuckets?: Map<string, Bucket> };

function getBuckets(): Map<string, Bucket> {
  if (!globalForRate.__tetherpaneRateBuckets) {
    globalForRate.__tetherpaneRateBuckets = new Map();
  }
  return globalForRate.__tetherpaneRateBuckets;
}

export function checkRateLimit(
  key: string,
  limit = 30,
  windowMs = 60_000,
): { allowed: boolean; remaining: number; resetAt: number } {
  const buckets = getBuckets();
  const now = Date.now();
  const current = buckets.get(key);
  if (!current || current.resetAt <= now) {
    const resetAt = now + windowMs;
    buckets.set(key, { count: 1, resetAt });
    return { allowed: true, remaining: limit - 1, resetAt };
  }
  if (current.count >= limit) {
    return { allowed: false, remaining: 0, resetAt: current.resetAt };
  }
  current.count += 1;
  return { allowed: true, remaining: limit - current.count, resetAt: current.resetAt };
}

export function clearRateLimitsForTests(): void {
  getBuckets().clear();
}
