import { hmac, sameText } from "./crypto.ts";
import type { Env } from "./env.ts";
import { now } from "./http.ts";

/** Signed, so a link only works for the person it was sent to. */
export async function unsubscribeToken(key: string, userId: string): Promise<string> {
  return `${userId}.${await hmac(key, `unsubscribe|${userId}`)}`;
}

const page = (title: string, body: string, status = 200): Response =>
  new Response(
    `<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>${title}</title><body style="font:16px/1.5 system-ui;max-width:28rem;margin:15vh auto;padding:0 16px"><h1 style="font-size:20px">${title}</h1>${body}`,
    {
      status,
      headers: {
        "content-type": "text/html; charset=utf-8",
        "cache-control": "no-store",
        "content-security-policy": "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'",
        "referrer-policy": "no-referrer",
      },
    },
  );

/**
 * GET only asks, because mail scanners open links on their own. POST unsubscribes; it is
 * also what the one-click List-Unsubscribe header sends (RFC 8058).
 */
export async function unsubscribe(env: Env, request: Request): Promise<Response> {
  const token = new URL(request.url).searchParams.get("t") ?? "";
  const userId = token.split(".")[0] ?? "";
  if (!/^[0-9a-f-]{36}$/.test(userId) || !sameText(token, await unsubscribeToken(env.UNSUBSCRIBE_KEY, userId))) {
    return page("This link doesn't work", "<p>Turn product news off in Hams, under Account.</p>", 400);
  }
  if (request.method !== "POST") {
    // The token was just checked, so it is safe to place in the form's address.
    return page("Stop product news?", `<p>Sign-in and security emails will still arrive.</p><form method="post" action="/unsubscribe?t=${token}"><button style="font:inherit;padding:8px 16px">Unsubscribe</button></form>`);
  }
  await env.DB.prepare("UPDATE email_prefs SET news = 0, updated_at = ?2 WHERE user_id = ?1").bind(userId, now()).run();
  return page("You're unsubscribed", "<p>You won't get product news from Hams any more.</p>");
}
