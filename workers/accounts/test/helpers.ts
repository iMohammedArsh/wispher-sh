import { applyD1Migrations, createExecutionContext, waitOnExecutionContext } from "cloudflare:test";
import { env as raw } from "cloudflare:workers";
import { vi } from "vitest";
import { base64url } from "../src/crypto.ts";
import type { Env } from "../src/env.ts";
import { clearKeyCache } from "../src/google.ts";
import worker from "../src/index.ts";

export const env = raw as unknown as Env & { MIGRATIONS: Parameters<typeof applyD1Migrations>[1] };

/** Emails the fake Resend received. */
export const outbox: { to: string[]; subject: string; text: string }[] = [];
/** Answers for other outside calls, by address. */
export const outside = new Map<string, (init?: RequestInit) => Response>();
export const switches = { emailStatus: 200 };

export async function setUp(): Promise<void> {
  await applyD1Migrations(env.DB, env.MIGRATIONS);
  for (const table of ["style_profiles", "sessions", "email_prefs", "users", "email_codes", "rate_counts"]) {
    await env.DB.prepare(`DELETE FROM ${table}`).run();
  }
  outbox.length = 0;
  outside.clear();
  switches.emailStatus = 200;
  clearKeyCache();
  vi.stubGlobal("fetch", async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input instanceof Request ? input.url : input);
    if (url === "https://api.resend.com/emails") {
      if (switches.emailStatus === 200) outbox.push(JSON.parse(String(init?.body)));
      return new Response("{}", { status: switches.emailStatus });
    }
    const answer = outside.get(url);
    if (!answer) throw new Error(`unexpected outside call to ${url}`);
    return answer(init);
  });
}

export interface Options {
  body?: unknown;
  token?: string;
  ip?: string;
  headers?: Record<string, string>;
}

export async function call(method: string, path: string, options: Options = {}) {
  const headers: Record<string, string> = { "cf-connecting-ip": options.ip ?? "203.0.113.1", ...options.headers };
  if (options.body !== undefined) headers["content-type"] ??= "application/json";
  if (options.token) headers.authorization = `Bearer ${options.token}`;
  const request = new Request(`https://api.wusla.co${path}`, {
    method,
    headers,
    body: options.body === undefined ? undefined : JSON.stringify(options.body),
  });
  const ctx = createExecutionContext();
  const response = await worker.fetch!(request as Request<unknown, IncomingRequestCfProperties>, env, ctx);
  await waitOnExecutionContext(ctx);
  const text = await response.text();
  const json = response.headers.get("content-type")?.startsWith("application/json") ? JSON.parse(text) : null;
  return { status: response.status, json, text, headers: response.headers };
}

export const device = (id = "device-one-0001", platform = "macos", name = "Test Mac") => ({
  id,
  platform,
  name,
  app_version: "2.0.0",
});

export const lastCode = () => /code is (\d{6})/.exec(outbox.at(-1)!.text)![1];

export async function signIn(email = "someone@example.com", on = device()) {
  await call("POST", "/v1/auth/email/start", { body: { email } });
  const result = await call("POST", "/v1/auth/email/verify", { body: { email, code: lastCode(), device: on } });
  if (result.status !== 200) throw new Error(`sign-in failed: ${result.text}`);
  return result.json as { session_token: string; account: Account };
}

export interface Account {
  id: string;
  email: string;
  name: string;
  plan: string;
  created_at: number;
  prefs: { news: boolean };
  devices: { id: string; name: string; platform: string; app_version: string; current: boolean }[];
}

/** A stand-in for Google's signing key. */
export async function fakeGoogle() {
  const pair = (await crypto.subtle.generateKey(
    { name: "RSASSA-PKCS1-v1_5", modulusLength: 2048, publicExponent: new Uint8Array([1, 0, 1]), hash: "SHA-256" },
    true,
    ["sign", "verify"],
  )) as CryptoKeyPair;
  const jwk = (await crypto.subtle.exportKey("jwk", pair.publicKey)) as JsonWebKey;
  outside.set("https://www.googleapis.com/oauth2/v3/certs", () => Response.json({ keys: [{ ...jwk, kid: "k1" }] }));
  const part = (value: unknown) => base64url(new TextEncoder().encode(JSON.stringify(value)));
  return async (claims: Record<string, unknown>, header: Record<string, unknown> = {}) => {
    const body = `${part({ alg: "RS256", kid: "k1", ...header })}.${part({
      iss: "https://accounts.google.com",
      aud: "web-client",
      exp: Math.floor(Date.now() / 1000) + 300,
      sub: "google-1",
      email: "someone@gmail.com",
      email_verified: true,
      nonce: "nonce-nonce-nonce-1",
      name: "Some One",
      ...claims,
    })}`;
    const signature = await crypto.subtle.sign("RSASSA-PKCS1-v1_5", pair.privateKey, new TextEncoder().encode(body));
    return `${body}.${base64url(signature)}`;
  };
}
