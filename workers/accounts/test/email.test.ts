import { beforeEach, describe, expect, it } from "vitest";
import { call, device, env, lastCode, outbox, setUp, signIn, switches } from "./helpers.ts";

const start = (email: string, ip?: string) => call("POST", "/v1/auth/email/start", { body: { email }, ip });
const verify = (email: string, code: string, ip?: string) =>
  call("POST", "/v1/auth/email/verify", { body: { email, code, device: device() }, ip });
const wrong = () => (lastCode() === "000000" ? "000001" : "000000");

beforeEach(setUp);

describe("email codes", () => {
  it("signs in a new address and keeps no readable code or token", async () => {
    await start(" Someone@Example.com ");
    expect(outbox[0].to).toEqual(["someone@example.com"]);
    const code = lastCode();
    const stored = await env.DB.prepare("SELECT code_hash FROM email_codes").first<{ code_hash: string }>();
    expect(stored!.code_hash).not.toContain(code);

    const result = await verify("someone@example.com", code);
    expect(result.status).toBe(200);
    expect(result.json.account).toMatchObject({ email: "someone@example.com", plan: "free", prefs: { news: false } });
    expect(result.json.account.devices).toMatchObject([{ name: "Test Mac", platform: "macos", current: true }]);
    const session = await env.DB.prepare("SELECT token_hash FROM sessions").first<{ token_hash: string }>();
    expect(session!.token_hash).not.toBe(result.json.session_token);
    // The first sign-in needs no "new device" warning.
    expect(outbox).toHaveLength(1);
  });

  it("answers the same for known and unknown addresses", async () => {
    await signIn("known@example.com");
    const known = await start("known@example.com");
    const unknown = await start("unknown@example.com");
    expect([known.status, known.text]).toEqual([unknown.status, unknown.text]);
  });

  it("works only once", async () => {
    await start("a@example.com");
    const code = lastCode();
    expect((await verify("a@example.com", code)).status).toBe(200);
    expect((await verify("a@example.com", code)).status).toBe(400);
  });

  it("locks after five wrong tries, even for the right code", async () => {
    await start("a@example.com");
    for (let i = 0; i < 5; i++) expect((await verify("a@example.com", wrong())).status).toBe(400);
    expect((await verify("a@example.com", lastCode())).status).toBe(400);
  });

  it("expires", async () => {
    await start("a@example.com");
    await env.DB.prepare("UPDATE email_codes SET expires_at = unixepoch() - 1").run();
    expect((await verify("a@example.com", lastCode())).status).toBe(400);
  });

  it("limits codes per address and per IP", async () => {
    for (let i = 0; i < 5; i++) expect((await start("a@example.com", `198.51.100.${i}`)).status).toBe(200);
    expect((await start("a@example.com", "198.51.100.99")).status).toBe(429);
    for (let i = 0; i < 20; i++) expect((await start(`b${i}@example.com`, "192.0.2.7")).status).toBe(200);
    expect((await start("c@example.com", "192.0.2.7")).status).toBe(429);
    // Counters hold hashes, not addresses or IPs.
    const { results } = await env.DB.prepare("SELECT key FROM rate_counts").all<{ key: string }>();
    expect(results.every(({ key }) => !key.includes("@") && !key.includes("192.0.2"))).toBe(true);
  });

  it("says so when the email can't be sent", async () => {
    switches.emailStatus = 500;
    expect((await start("a@example.com")).status).toBe(503);
  });

  it("refuses bad input", async () => {
    for (const email of ["", "nope", "a@b", "a b@example.com", "a@example.com\nbcc:x@y.co"]) {
      expect((await start(email)).status).toBe(400);
    }
    const form = await call("POST", "/v1/auth/email/start", {
      body: { email: "a@example.com" },
      headers: { "content-type": "text/plain" },
    });
    expect(form.status).toBe(415);
    await start("a@example.com");
    const noDevice = await call("POST", "/v1/auth/email/verify", { body: { email: "a@example.com", code: lastCode() } });
    expect(noDevice.status).toBe(400);
    expect(outbox).toHaveLength(1);
  });
});
