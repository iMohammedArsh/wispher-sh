import { hmac } from "./crypto.ts";
import type { Env } from "./env.ts";
import { HttpError, now } from "./http.ts";

/**
 * Counts one use of `subject` in the current window and refuses once past `max`. The stored
 * key is a keyed hash that includes the window, so it can't be traced to an address or IP
 * or linked across windows.
 */
export async function limit(env: Env, kind: string, subject: string, max: number, windowSeconds: number): Promise<void> {
  const time = now();
  const window = Math.floor(time / windowSeconds);
  const key = await hmac(env.CODE_PEPPER, `rate|${kind}|${window}|${subject}`);
  const row = await env.DB.prepare(
    `INSERT INTO rate_counts (key, count, expires_at) VALUES (?1, 1, ?2)
     ON CONFLICT(key) DO UPDATE SET count = count + 1 RETURNING count`,
  )
    .bind(key, (window + 1) * windowSeconds)
    .first<{ count: number }>();
  if ((row?.count ?? 1) > max) throw new HttpError(429, "Too many tries. Wait a while and try again.");
}

export const HOUR = 3600;
