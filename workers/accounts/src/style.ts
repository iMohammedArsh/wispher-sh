import type { Env } from "./env.ts";
import { HttpError, json, now, readJson } from "./http.ts";
import { limit } from "./limits.ts";
import { requireSession, type Session } from "./users.ts";

/** What the apps write: a few sentences, and plain counts. Nothing a person typed. */
const MAX_GUIDE = 1000;
const MAX_STATS = 2000;

interface Row {
  guide: string;
  stats: string;
  studied_at: number;
  updated_at: number;
}

/** A browser session (the site's deletion page) has no use for a writing style. */
async function appSession(env: Env, request: Request): Promise<Session> {
  const session = await requireSession(env, request);
  if (session.platform === "web") throw new HttpError(403, "Open Hams on your phone or computer.");
  await limit(env, "style", session.user.id, 60, 3600);
  return session;
}

const shape = (row: Row | null) =>
  json({
    style: row && { guide: row.guide, stats: JSON.parse(row.stats), studied_at: row.studied_at, updated_at: row.updated_at },
  });

export async function getStyle(env: Env, request: Request): Promise<Response> {
  const { user } = await appSession(env, request);
  return shape(await env.DB.prepare("SELECT guide, stats, studied_at, updated_at FROM style_profiles WHERE user_id = ?1").bind(user.id).first<Row>());
}

export async function putStyle(env: Env, request: Request): Promise<Response> {
  const { user } = await appSession(env, request);
  const body = await readJson(request);

  const { guide, stats, studied_at } = body;
  if (typeof guide !== "string" || !guide.trim() || [...guide].length > MAX_GUIDE) throw new HttpError(400, "That style guide isn't valid.");
  // Plain text: a new line is fine, other control characters are not.
  if (/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(guide.replace(/\n/g, ""))) throw new HttpError(400, "That style guide isn't valid.");
  if (typeof stats !== "object" || stats === null || Array.isArray(stats)) throw new HttpError(400, "Invalid request.");
  const statsText = JSON.stringify(stats);
  if (statsText.length > MAX_STATS) throw new HttpError(413, "Request too large.");
  if (!Number.isSafeInteger(studied_at) || (studied_at as number) < 0) throw new HttpError(400, "Invalid request.");

  const time = now();
  await env.DB.prepare(
    `INSERT INTO style_profiles (user_id, guide, stats, studied_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
     ON CONFLICT(user_id) DO UPDATE SET guide = ?2, stats = ?3, studied_at = ?4, updated_at = ?5`,
  )
    .bind(user.id, guide.trim(), statsText, studied_at, time)
    .run();
  return shape({ guide: guide.trim(), stats: statsText, studied_at: studied_at as number, updated_at: time });
}

export async function deleteStyle(env: Env, request: Request): Promise<Response> {
  const { user } = await appSession(env, request);
  await env.DB.prepare("DELETE FROM style_profiles WHERE user_id = ?1").bind(user.id).run();
  return json({ style: null });
}
