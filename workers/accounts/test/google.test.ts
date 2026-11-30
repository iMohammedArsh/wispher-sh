import { beforeEach, describe, expect, it } from "vitest";
import { call, device, env, fakeGoogle, outside, setUp, signIn } from "./helpers.ts";

beforeEach(setUp);

const NONCE = "nonce-nonce-nonce-1";
const android = (id_token: string, nonce = NONCE) =>
  call("POST", "/v1/auth/google", { body: { id_token, nonce, device: device("device-two-0002", "android", "Phone") } });

describe("Google sign-in with an ID token", () => {
  it("creates an account once per token", async () => {
    const sign = await fakeGoogle();
    const token = await sign({});
    const first = await android(token);
    expect(first.status).toBe(200);
    expect(first.json.account).toMatchObject({ email: "someone@gmail.com", name: "Some One" });
    expect((await android(token)).status).toBe(429);
  });

  it("joins the account made with an email code", async () => {
    const byCode = await signIn("someone@gmail.com");
    const sign = await fakeGoogle();
    const byGoogle = await android(await sign({}));
    expect(byGoogle.json.account.id).toBe(byCode.account.id);
    expect(byGoogle.json.account.devices).toHaveLength(2);
  });

  it("refuses tokens that don't check out", async () => {
    const sign = await fakeGoogle();
    const bad = {
      "wrong audience": await sign({ aud: "someone-elses-app" }),
      "wrong issuer": await sign({ iss: "https://evil.example" }),
      expired: await sign({ exp: 1 }),
      "unverified email": await sign({ email_verified: false }),
      "no signature": (await sign({})).replace(/[^.]+$/, "AAAA"),
      "other algorithm": await sign({}, { alg: "none" }),
      "unknown key": await sign({}, { kid: "other" }),
    };
    for (const [why, token] of Object.entries(bad)) expect((await android(token)).status, why).toBe(401);
    expect((await android(await sign({}), "a-different-nonce-000")).status).toBe(401);
    const users = await env.DB.prepare("SELECT COUNT(*) AS n FROM users").first<{ n: number }>();
    expect(users!.n).toBe(0);
  });

  it("won't take over an address Google can't vouch for", async () => {
    await signIn("owner@example.com");
    const sign = await fakeGoogle();
    expect((await android(await sign({ email: "owner@example.com" }))).status).toBe(403);
    // A Workspace domain is one Google does vouch for.
    expect((await android(await sign({ email: "owner@example.com", hd: "example.com" }))).status).toBe(200);
  });
});

describe("Google sign-in from the desktop", () => {
  const desktop = (redirect_uri: string) =>
    call("POST", "/v1/auth/google", {
      body: { code: "auth-code", code_verifier: "v".repeat(43), redirect_uri, device: device() },
    });

  it("swaps the code on the server", async () => {
    const sign = await fakeGoogle();
    const token = await sign({ aud: "desktop-client", nonce: undefined });
    let sent = "";
    outside.set("https://oauth2.googleapis.com/token", (init) => {
      sent = String(init?.body);
      return Response.json({ id_token: token });
    });
    const result = await desktop("http://127.0.0.1:50123");
    expect(result.status).toBe(200);
    expect(sent).toContain("client_secret=test-google-secret");
    expect(sent).toContain("code_verifier=");
  });

  it("only accepts a loopback redirect", async () => {
    expect((await desktop("https://evil.example")).status).toBe(400);
    expect((await desktop("http://127.0.0.1.evil.example:80")).status).toBe(400);
  });

  it("reports a refused code", async () => {
    outside.set("https://oauth2.googleapis.com/token", () => Response.json({ error: "invalid_grant" }, { status: 400 }));
    expect((await desktop("http://127.0.0.1:50123")).status).toBe(401);
  });
});
