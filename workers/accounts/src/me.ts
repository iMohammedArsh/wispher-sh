import { deletedMail, send } from "./email.ts";
import type { Env } from "./env.ts";
import { cleanText, HttpError, json, now, readJson } from "./http.ts";
import { account, requireSession, type Session } from "./users.ts";

/** Deleting needs a sign-in this fresh, so a copied token can't do it. */
const FRESH = 600;

const current = async (env: Env, session: Session) => json(await account(env, session.user.id, session.id));

export async function getMe(env: Env, request: Request): Promise<Response> {
  const session = await requireSession(env, request);
  const time = now();
  // The app tells us its version, so the device list stays right after updates.
  const version = cleanText(request.headers.get("x-hams-version"), 24);
  await env.DB.batch([
    env.DB.prepare("UPDATE sessions SET last_used_at = ?2, app_version = COALESCE(NULLIF(?3, ''), app_version) WHERE id = ?1").bind(
      session.id,
      time,
      version,
    ),
    env.DB.prepare("UPDATE users SET last_seen_at = ?2 WHERE id = ?1").bind(session.user.id, time),
  ]);
  return current(env, session);
}

/** For Hams' speech server: is this sign-in real? It only reads, and gets no audio or text. */
export async function getSession(env: Env, request: Request): Promise<Response> {
  const { user, platform } = await requireSession(env, request);
  // A browser never dictates.
  if (platform === "web") throw new HttpError(401, "You're signed out. Sign in again.");
  return json({ user_id: user.id, plan: user.plan, created_at: user.created_at });
}

export async function patchMe(env: Env, request: Request): Promise<Response> {
  const session = await requireSession(env, request);
  const body = await readJson(request);
  if (typeof body.name !== "string") throw new HttpError(400, "Invalid request.");
  await env.DB.prepare("UPDATE users SET name = ?2 WHERE id = ?1").bind(session.user.id, cleanText(body.name, 100)).run();
  return current(env, session);
}

export async function putEmailPrefs(env: Env, request: Request): Promise<Response> {
  const session = await requireSession(env, request);
  const body = await readJson(request);
  if (typeof body.news !== "boolean") throw new HttpError(400, "Invalid request.");
  await env.DB.prepare("UPDATE email_prefs SET news = ?2, updated_at = ?3 WHERE user_id = ?1")
    .bind(session.user.id, body.news ? 1 : 0, now())
    .run();
  return current(env, session);
}

export async function signOut(env: Env, request: Request): Promise<Response> {
  const session = await requireSession(env, request);
  await env.DB.prepare("UPDATE sessions SET revoked_at = ?2 WHERE id = ?1").bind(session.id, now()).run();
  return json({ ok: true });
}

export async function deleteSession(env: Env, request: Request, id: string): Promise<Response> {
  const session = await requireSession(env, request);
  // Scoped to the caller: another user's session id simply isn't found.
  const result = await env.DB.prepare("UPDATE sessions SET revoked_at = ?3 WHERE id = ?1 AND user_id = ?2 AND revoked_at IS NULL")
    .bind(id, session.user.id, now())
    .run();
  if (result.meta.changes === 0) throw new HttpError(404, "That device is already signed out.");
  return current(env, session);
}

export async function deleteMe(env: Env, request: Request, ctx: ExecutionContext): Promise<Response> {
  const { user, created_at } = await requireSession(env, request);
  // 403, not 401: the apps show the message and stay signed in.
  if (now() - created_at > FRESH) throw new HttpError(403, "To delete the account, sign out, sign in again, then delete it.");
  await env.DB.batch([
    env.DB.prepare("DELETE FROM sessions WHERE user_id = ?1").bind(user.id),
    env.DB.prepare("DELETE FROM email_prefs WHERE user_id = ?1").bind(user.id),
    env.DB.prepare("DELETE FROM style_profiles WHERE user_id = ?1").bind(user.id),
    env.DB.prepare("DELETE FROM email_codes WHERE email = ?1").bind(user.email),
    env.DB.prepare("DELETE FROM users WHERE id = ?1").bind(user.id),
  ]);
  ctx.waitUntil(send(env, deletedMail(user.email)));
  return json({ ok: true });
}
