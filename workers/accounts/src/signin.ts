import { hmac, randomCode, sameText, sha256 } from "./crypto.ts";
import { codeMail, newDeviceMail, send } from "./email.ts";
import type { Env } from "./env.ts";
import { exchangeCode, verifyIdToken } from "./google.ts";
import { cleanEmail, cleanText, clientIp, HttpError, json, now, readJson } from "./http.ts";
import { HOUR, limit } from "./limits.ts";
import { account, createSession, type Device, findOrCreateUser, readDevice, requireSession, type User } from "./users.ts";

export const CODE_TTL = 600;
export const MAX_ATTEMPTS = 5;
const WRONG_CODE = "That code is wrong or has expired.";

const codeHash = (env: Env, email: string, code: string) => hmac(env.CODE_PEPPER, `code|${email}|${code}`);

/**
 * App store reviewers can't read a mailbox of ours, so one address signs in with a fixed
 * code and is never sent email. It is an ordinary account with nothing special in it.
 */
const isReviewer = (env: Env, email: string) =>
  !!env.REVIEW_EMAIL && /^\d{6}$/.test(env.REVIEW_CODE ?? "") && email === env.REVIEW_EMAIL.trim().toLowerCase();
/** The fixed code never expires, so guesses at it are capped across all addresses. */
export const REVIEW_TRIES = 20;

/** The same answer whether or not the address has an account. */
export async function emailStart(env: Env, request: Request): Promise<Response> {
  const body = await readJson(request);
  const email = cleanEmail(body.email);
  await limit(env, "start-ip", clientIp(request), 20, HOUR);
  await limit(env, "start-email", email, 5, HOUR);
  if (isReviewer(env, email)) return json({ ok: true });
  const code = randomCode();
  await env.DB.prepare(
    `INSERT INTO email_codes (email, code_hash, expires_at, attempts) VALUES (?1, ?2, ?3, 0)
     ON CONFLICT(email) DO UPDATE SET code_hash = ?2, expires_at = ?3, attempts = 0`,
  )
    .bind(email, await codeHash(env, email, code), now() + CODE_TTL)
    .run();
  if (!(await send(env, codeMail(email, code)))) throw new HttpError(503, "Couldn't send the email. Try again.");
  return json({ ok: true });
}

export async function emailVerify(env: Env, request: Request, ctx: ExecutionContext): Promise<Response> {
  const body = await readJson(request);
  const email = cleanEmail(body.email);
  const code = cleanText(body.code, 12).replace(/\s/g, "");
  const device = readDevice(body.device);
  await limit(env, "verify-ip", clientIp(request), 40, HOUR);

  if (isReviewer(env, email)) {
    await limit(env, "review-code", email, REVIEW_TRIES, HOUR);
    if (!sameText(env.REVIEW_CODE!, code)) throw new HttpError(400, WRONG_CODE);
    const { user, created } = await findOrCreateUser(env, email);
    return signedIn(env, ctx, user, created, device);
  }

  // The attempt is counted before the comparison, so parallel guesses can't skip the cap.
  const row = await env.DB.prepare(
    `UPDATE email_codes SET attempts = attempts + 1
     WHERE email = ?1 AND attempts < ?2 AND expires_at > ?3 RETURNING code_hash`,
  )
    .bind(email, MAX_ATTEMPTS, now())
    .first<{ code_hash: string }>();
  if (!row || !sameText(row.code_hash, await codeHash(env, email, code))) throw new HttpError(400, WRONG_CODE);
  // Single use: only the request that removes the code goes on.
  const used = await env.DB.prepare("DELETE FROM email_codes WHERE email = ?1 AND code_hash = ?2 RETURNING email")
    .bind(email, row.code_hash)
    .first();
  if (!used) throw new HttpError(400, WRONG_CODE);

  const { user, created } = await findOrCreateUser(env, email);
  return signedIn(env, ctx, user, created, device);
}

export async function google(env: Env, request: Request, ctx: ExecutionContext): Promise<Response> {
  const body = await readJson(request);
  const device = readDevice(body.device);
  const desktop = typeof body.code === "string";
  if (!(desktop ? env.GOOGLE_DESKTOP_CLIENT_ID && env.GOOGLE_CLIENT_SECRET : env.GOOGLE_WEB_CLIENT_ID)) {
    throw new HttpError(503, "Google sign-in isn't set up yet. Use an email code.");
  }
  await limit(env, "google-ip", clientIp(request), 40, HOUR);

  let identity;
  if (desktop) {
    const token = await exchangeCode(env, String(body.code), cleanText(body.code_verifier, 128), cleanText(body.redirect_uri, 64));
    identity = await verifyIdToken(token, env.GOOGLE_DESKTOP_CLIENT_ID);
  } else {
    const token = typeof body.id_token === "string" ? body.id_token : "";
    const nonce = cleanText(body.nonce, 128);
    if (nonce.length < 16) throw new HttpError(400, "Invalid request.");
    identity = await verifyIdToken(token, env.GOOGLE_WEB_CLIENT_ID, nonce);
    // Each ID token signs in once, so a copied one is worthless afterwards.
    await limit(env, "google-once", await sha256(token), 1, 24 * HOUR);
  }

  let user = await env.DB.prepare("SELECT * FROM users WHERE google_sub = ?1").bind(identity.sub).first<User>();
  let created = false;
  if (!user) {
    ({ user, created } = await findOrCreateUser(env, identity.email));
    await env.DB.prepare("UPDATE users SET google_sub = ?2 WHERE id = ?1").bind(user.id, identity.sub).run();
  }
  const name = cleanText(identity.name, 100);
  if (!user.name && name) await env.DB.prepare("UPDATE users SET name = ?2 WHERE id = ?1").bind(user.id, name).run();
  return signedIn(env, ctx, user, created, device);
}

async function signedIn(env: Env, ctx: ExecutionContext, user: User, created: boolean, device: Device): Promise<Response> {
  const { token, newDevice } = await createSession(env, user.id, device);
  if (!created && newDevice && device.platform !== "web" && !isReviewer(env, user.email)) {
    ctx.waitUntil(send(env, newDeviceMail(user.email, device.device_name, device.platform)));
  }
  const session = await requireSession(env, new Request("https://session", { headers: { authorization: `Bearer ${token}` } }));
  return json({ session_token: token, account: await account(env, user.id, session.id) });
}
