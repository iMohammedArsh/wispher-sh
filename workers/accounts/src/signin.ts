import { hmac, randomCode, sameText, sha256 } from "./crypto.ts";
import { codeMail, newDeviceMail, send } from "./email.ts";
import type { Env } from "./env.ts";
import { exchangeCode, verifyIdToken } from "./google.ts";
import { cleanEmail, cleanText, clientIp, HttpError, json, now, readJson } from "./http.ts";
import { count, DAY, forgive, HOUR, limit, mailbox, networks, once } from "./limits.ts";
import { account, createSession, type Device, findOrCreateUser, readDevice, requireSession, type User, userByEmail } from "./users.ts";

export const CODE_TTL = 600;
export const MAX_ATTEMPTS = 5;
/** Sign-in emails a day when `EMAIL_DAILY_MAX` isn't set. */
const EMAIL_DAILY_MAX = 90;
/** The share of them an address without an account may use up. */
const NEW_ADDRESS_SHARE = 0.7;
const CANT_SEND = "Couldn't send the email. Try again.";
/** The day's whole budget is gone. This holds for every address, so it says nothing about any one. */
const BUDGET_USED = "We can't send more sign-in codes today. Continue with Google instead, or try again tomorrow.";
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

/**
 * Codes per network and per mailbox. Networks are counted first, so one that is already
 * refused doesn't use up the allowance of the person it is aiming at.
 */
async function limitCodes(env: Env, request: Request, email: string): Promise<void> {
  const { narrow, wide } = networks(clientIp(request));
  const box = mailbox(email);
  await limit(env, "start-net", narrow, 20, HOUR);
  await limit(env, "start-net-day", narrow, 40, DAY);
  if (wide) await limit(env, "start-wide-day", wide, 100, DAY);
  await limit(env, "start-pair", `${box}|${narrow}`, 5, HOUR);
  await limit(env, "start-pair-day", `${box}|${narrow}`, 8, DAY);
  await limit(env, "start-box-day", box, 15, DAY);
}

/**
 * Whether today's email budget has room. Part of it is kept for people who already have an
 * account, so a flood of new addresses can't stop them signing in.
 */
async function mayEmail(env: Env, email: string): Promise<boolean> {
  const max = Number(env.EMAIL_DAILY_MAX) || EMAIL_DAILY_MAX;
  if (!(await userByEmail(env, email)) && (await count(env, "mail-new", "all", DAY)) > Math.floor(max * NEW_ADDRESS_SHARE)) {
    console.error("sign-in email budget for new addresses is used up for today");
    return false;
  }
  if ((await count(env, "mail", "all", DAY)) > max) {
    console.error("sign-in email budget is used up for today");
    throw new HttpError(503, BUDGET_USED);
  }
  return true;
}

/** The same answer whether or not the address has an account. */
export async function emailStart(env: Env, request: Request): Promise<Response> {
  const body = await readJson(request);
  const email = cleanEmail(body.email);
  await limitCodes(env, request, email);
  if (isReviewer(env, email)) return json({ ok: true });
  // Past the new-address share, the answer stays the same and nothing is sent.
  if (!(await mayEmail(env, email))) return json({ ok: true });
  const code = randomCode();
  await env.DB.prepare(
    `INSERT INTO email_codes (email, code_hash, expires_at, attempts) VALUES (?1, ?2, ?3, 0)
     ON CONFLICT(email) DO UPDATE SET code_hash = ?2, expires_at = ?3, attempts = 0`,
  )
    .bind(email, await codeHash(env, email, code), now() + CODE_TTL)
    .run();
  if (!(await send(env, codeMail(email, code)))) throw new HttpError(503, CANT_SEND);
  return json({ ok: true });
}

export async function emailVerify(env: Env, request: Request, ctx: ExecutionContext): Promise<Response> {
  const body = await readJson(request);
  const email = cleanEmail(body.email);
  const code = cleanText(body.code, 12).replace(/\s/g, "");
  const device = readDevice(body.device);
  const { narrow } = networks(clientIp(request));
  await limit(env, "verify-ip", narrow, 40, HOUR);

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
  if (!row) throw new HttpError(400, WRONG_CODE);
  // Wrong guesses have a daily limit too: counted before comparing, for the same reason,
  // and taken back when the code is right. Only guesses at a waiting code count.
  const box = mailbox(email);
  await limit(env, "guess-pair", `${box}|${narrow}`, 10, DAY);
  await limit(env, "guess-box", box, 30, DAY);
  if (!sameText(row.code_hash, await codeHash(env, email, code))) throw new HttpError(400, WRONG_CODE);
  await forgive(env, "guess-pair", `${box}|${narrow}`, DAY);
  await forgive(env, "guess-box", box, DAY);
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
  await limit(env, "google-ip", networks(clientIp(request)).narrow, 40, HOUR);

  let identity;
  if (desktop) {
    const token = await exchangeCode(env, String(body.code), cleanText(body.code_verifier, 128), cleanText(body.redirect_uri, 64));
    identity = await verifyIdToken(token, env.GOOGLE_DESKTOP_CLIENT_ID);
  } else {
    const token = typeof body.id_token === "string" ? body.id_token : "";
    const nonce = cleanText(body.nonce, 128);
    if (nonce.length < 16) throw new HttpError(400, "Invalid request.");
    identity = await verifyIdToken(token, env.GOOGLE_WEB_CLIENT_ID, nonce);
    // Each ID token signs in once, so a copied one is worthless afterwards. The signed part
    // names it: the signature itself can be spelled several ways.
    await once(env, "google-token", await sha256(token.slice(0, token.lastIndexOf("."))), identity.expires);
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
  const token = await createSession(env, user.id, device);
  // Every sign-in, whatever the device says it is: what a client claims can't hide one.
  if (!created && !isReviewer(env, user.email)) {
    ctx.waitUntil(send(env, newDeviceMail(user.email, device.device_name, device.platform)));
  }
  const session = await requireSession(env, new Request("https://session", { headers: { authorization: `Bearer ${token}` } }));
  return json({ session_token: token, account: await account(env, user.id, session.id) });
}
