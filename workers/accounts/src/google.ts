import { fromBase64url, sameText } from "./crypto.ts";
import type { Env } from "./env.ts";
import { HttpError, now } from "./http.ts";

const CERTS = "https://www.googleapis.com/oauth2/v3/certs";
const TOKEN_ENDPOINT = "https://oauth2.googleapis.com/token";
const ISSUERS = new Set(["accounts.google.com", "https://accounts.google.com"]);
const REFUSED = "Google sign-in didn't work. Try again.";

type Jwk = JsonWebKey & { kid: string };
let cache: { keys: Jwk[]; until: number; fetched: number } = { keys: [], until: 0, fetched: 0 };

export function clearKeyCache(): void {
  cache = { keys: [], until: 0, fetched: 0 };
}

async function signingKey(kid: string): Promise<Jwk> {
  const time = now();
  let key = cache.keys.find((k) => k.kid === kid);
  // An unknown key id refetches at most once a minute, so bad tokens can't hammer Google.
  if (time >= cache.until || (!key && time - cache.fetched >= 60)) {
    const response = await fetch(CERTS);
    if (!response.ok) throw new HttpError(503, "Couldn't reach Google. Try again.");
    const maxAge = Number(/max-age=(\d+)/.exec(response.headers.get("cache-control") ?? "")?.[1] ?? 3600);
    const body = (await response.json()) as { keys: Jwk[] };
    cache = { keys: body.keys, until: time + maxAge, fetched: time };
    key = cache.keys.find((k) => k.kid === kid);
  }
  if (!key) throw new HttpError(401, REFUSED);
  return key;
}

export interface GoogleUser {
  sub: string;
  email: string;
  name: string;
  expires: number;
}

function decode(part: string): Record<string, unknown> {
  return JSON.parse(new TextDecoder().decode(fromBase64url(part))) as Record<string, unknown>;
}

/** Checks the signature and claims of a Google ID token. */
export async function verifyIdToken(token: string, audience: string, nonce?: string): Promise<GoogleUser> {
  const parts = token.split(".");
  if (parts.length !== 3) throw new HttpError(401, REFUSED);
  let header: Record<string, unknown>;
  let claims: Record<string, unknown>;
  let signature: Uint8Array<ArrayBuffer>;
  try {
    header = decode(parts[0]);
    claims = decode(parts[1]);
    signature = fromBase64url(parts[2]);
  } catch {
    throw new HttpError(401, REFUSED);
  }
  // The algorithm is fixed here; the token doesn't get to choose it.
  if (header.alg !== "RS256" || typeof header.kid !== "string") throw new HttpError(401, REFUSED);
  const algorithm = { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" };
  const key = await crypto.subtle.importKey("jwk", await signingKey(header.kid), algorithm, false, ["verify"]);
  const signed = new TextEncoder().encode(`${parts[0]}.${parts[1]}`);
  if (!(await crypto.subtle.verify(algorithm, key, signature, signed))) throw new HttpError(401, REFUSED);

  const { iss, aud, exp, sub, email, email_verified, hd, name } = claims;
  if (typeof iss !== "string" || !ISSUERS.has(iss)) throw new HttpError(401, REFUSED);
  if (!audience || aud !== audience) throw new HttpError(401, REFUSED);
  if (typeof exp !== "number" || exp <= now()) throw new HttpError(401, REFUSED);
  if (nonce !== undefined && (typeof claims.nonce !== "string" || !sameText(claims.nonce, nonce))) {
    throw new HttpError(401, REFUSED);
  }
  if (typeof sub !== "string" || !sub || typeof email !== "string" || email_verified !== true) {
    throw new HttpError(401, REFUSED);
  }
  const address = email.toLowerCase();
  // Google only vouches for who owns an address on Gmail and Workspace. Linking any other
  // address could hand someone another person's account.
  if (!address.endsWith("@gmail.com") && !address.endsWith("@googlemail.com") && typeof hd !== "string") {
    throw new HttpError(403, "Use an email code for this address.");
  }
  return { sub, email: address, name: typeof name === "string" ? name : "", expires: exp };
}

/** Desktop: swaps the authorisation code here, so the client secret never ships in the app. */
export async function exchangeCode(env: Env, code: string, verifier: string, redirectUri: string): Promise<string> {
  if (!/^http:\/\/127\.0\.0\.1:\d{1,5}$/.test(redirectUri)) throw new HttpError(400, "Invalid request.");
  const response = await fetch(TOKEN_ENDPOINT, {
    method: "POST",
    headers: { "content-type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({
      grant_type: "authorization_code",
      code,
      code_verifier: verifier,
      redirect_uri: redirectUri,
      client_id: env.GOOGLE_DESKTOP_CLIENT_ID,
      client_secret: env.GOOGLE_CLIENT_SECRET,
    }),
  });
  const body = (await response.json().catch(() => ({}))) as { id_token?: unknown };
  if (!response.ok || typeof body.id_token !== "string") throw new HttpError(401, REFUSED);
  return body.id_token;
}
