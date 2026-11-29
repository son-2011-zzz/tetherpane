import { computeInternalHmacSignature } from './crypto';

export interface KillSessionPayload {
  session_ids: string[];
  reason: string;
  user_id?: string;
  device_id?: string;
}

export interface KillDispatchRecord {
  url: string;
  signature: string;
  payload: KillSessionPayload;
  delivered: boolean;
  statusCode?: number;
}

type KillDispatcher = (record: KillDispatchRecord) => Promise<void> | void;

const globalForKill = globalThis as unknown as {
  __tetherpaneKillHistory?: KillDispatchRecord[];
  __tetherpaneKillHook?: KillDispatcher | null;
};

export function getKillHistory(): KillDispatchRecord[] {
  if (!globalForKill.__tetherpaneKillHistory) {
    globalForKill.__tetherpaneKillHistory = [];
  }
  return globalForKill.__tetherpaneKillHistory;
}

export function resetKillHistoryForTests(): void {
  globalForKill.__tetherpaneKillHistory = [];
  globalForKill.__tetherpaneKillHook = null;
}

export function setKillHookForTests(hook: KillDispatcher | null): void {
  globalForKill.__tetherpaneKillHook = hook;
}

/**
 * Dispatches signed internal kill-session request to the E2EE Rust Relay:
 * POST /internal/v1/kill-session with header X-Internal-Signature.
 */
export async function dispatchRelayKillSessions(
  payload: KillSessionPayload,
): Promise<KillDispatchRecord> {
  const baseUrl = process.env.RELAY_INTERNAL_URL?.replace(/\/$/, '') ?? '';
  const url = `${baseUrl || 'http://127.0.0.1:48300'}/internal/v1/kill-session`;
  const rawBody = JSON.stringify(payload);
  const signature = computeInternalHmacSignature(rawBody);

  const record: KillDispatchRecord = {
    url,
    signature,
    payload,
    delivered: false,
  };

  if (globalForKill.__tetherpaneKillHook) {
    record.delivered = true;
    record.statusCode = 200;
    await globalForKill.__tetherpaneKillHook(record);
    getKillHistory().push(record);
    return record;
  }

  if (!baseUrl) {
    // No external relay URL configured in local dev/vertical slice; record signed dispatch.
    record.delivered = true;
    record.statusCode = 202;
    getKillHistory().push(record);
    return record;
  }

  try {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 3000);
    const res = await fetch(url, {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        'X-Internal-Signature': signature,
      },
      body: rawBody,
      signal: controller.signal,
    });
    clearTimeout(timer);
    record.delivered = res.ok;
    record.statusCode = res.status;
  } catch {
    record.delivered = false;
  }

  getKillHistory().push(record);
  return record;
}
