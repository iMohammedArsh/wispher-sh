import { randomToken, sha256 } from "./crypto.ts";
import type { Env } from "./env.ts";
import { bearer, cleanText, HttpError, now } from "./http.ts";

/** A session unused for this long stops working. */
export const IDLE_LIMIT = 180 * 24 * 3600;
/** A browser signs in only to do one thing (delete the account), so it doesn't stay. */
export const WEB_SESSION = 3600;
const PLATFORMS = new Set(["macos", "windows", "linux", "android", "ios", "web"]);

export interface User {
  id: string;
  email: string;
  name: string | null;
  google_sub: string | null;
  plan: string;
  created_at: number;
}

export interface Session {
  id: string;
  platform: string;
  /** When this device signed in. */
  created_at: number;
  user: User;
}

export interface Device {
  device_id: string;
  platform: string;
  device_name: string;
  app_version: string;
}

export function readDevice(value: unknown): Device {
  const input = (typeof value === "object" && value !== null ? value : {}) as Record<string, unknown>;
  const device_id = cleanText(input.id, 64);
  const platform = cleanText(input.platform, 16);
  if (!/^[A-Za-z0-9-]{8,64}$/.test(device_id) || !PLATFORMS.has(platform)) throw new HttpError(400, "Invalid request.");
  return {
    device_id,
    platform,
    device_name: cleanText(input.name, 60) || "Unnamed device",
    app_version: cleanText(input.app_version, 24),
  };
}

export const userByEmail = (env: Env, email: string) =>
  env.DB.prepare("SELECT * FROM users WHERE email = ?1").bind(email).first<User>();

/** The user for this address, created if it's new. */
export async function findOrCreateUser(env: Env, email: string): Promise<{ user: User; created: boolean }> {
  const time = now();
  const inserted = await env.DB.prepare(
    `INSERT INTO users (id, email, created_at, last_seen_at) VALUES (?1, ?2, ?3, ?3)
     ON CONFLICT(email) DO NOTHING`,
  )
    .bind(crypto.randomUUID(), email, time)
    .run();
  const user = await userByEmail(env, email);
  if (!user) throw new Error("user row missing after insert");
  await env.DB.prepare("INSERT INTO email_prefs (user_id, news, updated_at) VALUES (?1, 0, ?2) ON CONFLICT(user_id) DO NOTHING")
    .bind(user.id, time)
    .run();
  return { user, created: inserted.meta.changes > 0 };
}

/** One live session per device: signing in again replaces the old one. */
export async function createSession(env: Env, userId: string, device: Device): Promise<string> {
  const time = now();
  const token = randomToken();
  await env.DB.batch([
    env.DB.prepare("UPDATE sessions SET revoked_at = ?3 WHERE user_id = ?1 AND device_id = ?2 AND revoked_at IS NULL").bind(
      userId,
      device.device_id,
      time,
    ),
    env.DB.prepare(
      `INSERT INTO sessions (id, user_id, token_hash, device_id, platform, device_name, app_version, created_at, last_used_at)
       VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)`,
    ).bind(crypto.randomUUID(), userId, await sha256(token), device.device_id, device.platform, device.device_name, device.app_version, time),
    env.DB.prepare("UPDATE users SET last_seen_at = ?2 WHERE id = ?1").bind(userId, time),
  ]);
  return token;
}

/** The signed-in session, or 401. The apps sign out only on this answer. */
export async function requireSession(env: Env, request: Request): Promise<Session> {
  const token = bearer(request);
  const time = now();
  const row = token
    ? await env.DB.prepare(
        `SELECT s.id AS session_id, s.platform, s.created_at AS signed_in_at, u.id, u.email, u.name, u.google_sub, u.plan, u.created_at
         FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ?1 AND s.revoked_at IS NULL AND s.last_used_at > ?2
           AND (s.platform != 'web' OR s.created_at > ?3)`,
      )
        .bind(await sha256(token), time - IDLE_LIMIT, time - WEB_SESSION)
        .first<User & { session_id: string; platform: string; signed_in_at: number }>()
    : null;
  if (!row) throw new HttpError(401, "You're signed out. Sign in again.");
  const { session_id, platform, signed_in_at, ...user } = row;
  return { id: session_id, platform, created_at: signed_in_at, user };
}

/** What the apps see. */
export async function account(env: Env, userId: string, sessionId: string) {
  const user = await env.DB.prepare("SELECT * FROM users WHERE id = ?1").bind(userId).first<User>();
  if (!user) throw new HttpError(401, "You're signed out. Sign in again.");
  const prefs = await env.DB.prepare("SELECT news FROM email_prefs WHERE user_id = ?1").bind(userId).first<{ news: number }>();
  const { results } = await env.DB.prepare(
    `SELECT id, platform, device_name AS name, app_version, last_used_at FROM sessions
     WHERE user_id = ?1 AND revoked_at IS NULL AND last_used_at > ?2 AND (platform != 'web' OR created_at > ?3)
     ORDER BY last_used_at DESC`,
  )
    .bind(userId, now() - IDLE_LIMIT, now() - WEB_SESSION)
    .all<{ id: string; platform: string; name: string; app_version: string; last_used_at: number }>();
  return {
    id: user.id,
    email: user.email,
    name: user.name ?? "",
    plan: user.plan,
    created_at: user.created_at,
    prefs: { news: prefs?.news === 1 },
    devices: results.map((device) => ({ ...device, current: device.id === sessionId })),
  };
}
