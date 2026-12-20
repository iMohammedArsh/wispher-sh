import type { Env } from "./env.ts";
import { fail, HttpError, json, now, secured, WEB_ORIGIN } from "./http.ts";
import { deleteMe, deleteSession, getMe, getSession, patchMe, putEmailPrefs, signOut } from "./me.ts";
import { getRules } from "./rules.ts";
import { deleteStyle, getStyle, putStyle } from "./style.ts";
import { emailStart, emailVerify, google } from "./signin.ts";
import { unsubscribe } from "./unsubscribe.ts";
import { IDLE_LIMIT, WEB_SESSION } from "./users.ts";

type Handler = (env: Env, request: Request, ctx: ExecutionContext) => Promise<Response>;

const ROUTES: Record<string, Handler> = {
  "POST /v1/auth/email/start": emailStart,
  "POST /v1/auth/email/verify": emailVerify,
  "POST /v1/auth/google": google,
  "POST /v1/auth/signout": signOut,
  "GET /v1/rules": getRules,
  "GET /v1/me": getMe,
  "GET /v1/session": getSession,
  "PATCH /v1/me": patchMe,
  "DELETE /v1/me": deleteMe,
  "PUT /v1/me/email-prefs": putEmailPrefs,
  "GET /v1/me/style": getStyle,
  "PUT /v1/me/style": putStyle,
  "DELETE /v1/me/style": deleteStyle,
  "GET /unsubscribe": unsubscribe,
  "POST /unsubscribe": unsubscribe,
};

async function route(request: Request, env: Env, ctx: ExecutionContext): Promise<Response> {
  const path = new URL(request.url).pathname;
  const session = /^\/v1\/sessions\/([0-9a-f-]{36})$/.exec(path);
  if (request.method === "DELETE" && session) return deleteSession(env, request, session[1]);
  const handler = ROUTES[`${request.method} ${path}`];
  return handler ? handler(env, request, ctx) : fail(404, "Not found.");
}

/** Lets the site's account-deletion page read the answers; no other origin gets this. */
function cors(request: Request, response: Response): Response {
  if (request.headers.get("origin") !== WEB_ORIGIN) return response;
  const headers = new Headers(response.headers);
  headers.set("access-control-allow-origin", WEB_ORIGIN);
  headers.set("access-control-allow-methods", "GET, POST, DELETE");
  headers.set("access-control-allow-headers", "authorization, content-type");
  headers.set("vary", "origin");
  return new Response(response.body, { status: response.status, headers });
}

/** Hourly: drops what has expired. */
export async function cleanUp(env: Env): Promise<void> {
  const time = now();
  await env.DB.batch([
    env.DB.prepare("DELETE FROM email_codes WHERE expires_at <= ?1").bind(time),
    env.DB.prepare("DELETE FROM rate_counts WHERE expires_at <= ?1").bind(time),
    env.DB.prepare("DELETE FROM sessions WHERE revoked_at < ?1 OR last_used_at < ?2 OR (platform = 'web' AND created_at <= ?3)").bind(
      time - 30 * 24 * 3600,
      time - IDLE_LIMIT,
      time - WEB_SESSION,
    ),
  ]);
}

async function answer(request: Request, env: Env, ctx: ExecutionContext): Promise<Response> {
  const url = new URL(request.url);
  // Tokens and codes never travel unencrypted. (The local dev server is plain http.)
  if (url.protocol !== "https:" && env.ENV !== "dev") return fail(403, "Use https.");
  if (request.method === "OPTIONS") return cors(request, new Response(null, { status: 204 }));
  if (request.method === "GET" && url.pathname === "/") return json({ service: "hams-accounts" });
  try {
    return cors(request, await route(request, env, ctx));
  } catch (error) {
    if (error instanceof HttpError) return cors(request, fail(error.status, error.message));
    // The message only. Request contents (emails, codes, tokens) are never logged.
    console.error("request failed:", error instanceof Error ? error.message : "unknown error");
    return cors(request, fail(500, "Something went wrong. Try again."));
  }
}

export default {
  async fetch(request, env, ctx) {
    return secured(await answer(request, env, ctx));
  },
  async scheduled(_controller, env) {
    await cleanUp(env);
  },
} satisfies ExportedHandler<Env>;
