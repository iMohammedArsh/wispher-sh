import { hmac } from "./crypto.ts";
import type { Env } from "./env.ts";
import { HttpError, now } from "./http.ts";

const REFUSED = "Too many tries. Wait a while and try again.";

/**
 * The stored key is a keyed hash that includes the window, so it can't be traced to an
 * address or IP or linked across windows.
 */
async function slot(env: Env, kind: string, subject: string, windowSeconds: number) {
  const window = Math.floor(now() / windowSeconds);
  return { key: await hmac(env.CODE_PEPPER, `rate|${kind}|${window}|${subject}`), expires: (window + 1) * windowSeconds };
}

/** Counts one use of `subject` in the current window and returns the count so far. */
export async function count(env: Env, kind: string, subject: string, windowSeconds: number): Promise<number> {
  const { key, expires } = await slot(env, kind, subject, windowSeconds);
  const row = await env.DB.prepare(
    `INSERT INTO rate_counts (key, count, expires_at) VALUES (?1, 1, ?2)
     ON CONFLICT(key) DO UPDATE SET count = count + 1 RETURNING count`,
  )
    .bind(key, expires)
    .first<{ count: number }>();
  return row?.count ?? 1;
}

/** Counts one use and refuses once past `max`. */
export async function limit(env: Env, kind: string, subject: string, max: number, windowSeconds: number): Promise<void> {
  if ((await count(env, kind, subject, windowSeconds)) > max) throw new HttpError(429, REFUSED);
}

/** Takes back one use, for a try that turned out to be the real thing. */
export async function forgive(env: Env, kind: string, subject: string, windowSeconds: number): Promise<void> {
  const { key } = await slot(env, kind, subject, windowSeconds);
  await env.DB.prepare("UPDATE rate_counts SET count = count - 1 WHERE key = ?1 AND count > 0").bind(key).run();
}

/** Refuses a second use of `subject` until `until`, whatever the time of day. */
export async function once(env: Env, kind: string, subject: string, until: number): Promise<void> {
  const key = await hmac(env.CODE_PEPPER, `once|${kind}|${subject}`);
  const added = await env.DB.prepare("INSERT INTO rate_counts (key, count, expires_at) VALUES (?1, 1, ?2) ON CONFLICT(key) DO NOTHING")
    .bind(key, until)
    .run();
  if (added.meta.changes === 0) throw new HttpError(429, REFUSED);
}

/**
 * What an IP address counts as. One IPv6 connection has billions of addresses, so it is
 * counted by its /64 (`narrow`), and by the /48 around it (`wide`).
 */
export function networks(ip: string): { narrow: string; wide: string | null } {
  // IPv4, also when written inside an IPv6 address.
  if (!ip.includes(":") || ip.includes(".")) return { narrow: ip.slice(ip.lastIndexOf(":") + 1), wide: null };
  const [head, tail] = ip.toLowerCase().split("::");
  const left = head ? head.split(":") : [];
  const right = tail ? tail.split(":") : [];
  const gap = tail === undefined ? 0 : Math.max(0, 8 - left.length - right.length);
  const groups = [...left, ...Array<string>(gap).fill("0"), ...right].map((group) => parseInt(group || "0", 16).toString(16));
  return { narrow: `${groups.slice(0, 4).join(":")}/64`, wide: `${groups.slice(0, 3).join(":")}/48` };
}

/**
 * The mailbox behind an address, for counting only: `name+anything@` reaches `name@`, and
 * Gmail ignores dots. The account keeps the address as it was typed.
 */
export function mailbox(email: string): string {
  const at = email.lastIndexOf("@");
  let name = email.slice(0, at);
  let domain = email.slice(at + 1);
  name = name.split("+")[0] || name;
  if (domain === "gmail.com" || domain === "googlemail.com") {
    name = name.replaceAll(".", "") || name;
    domain = "gmail.com";
  }
  return `${name}@${domain}`;
}

export const HOUR = 3600;
export const DAY = 24 * HOUR;
