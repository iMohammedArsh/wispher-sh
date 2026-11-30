import { beforeEach, describe, expect, it } from "vitest";
import { cleanUp } from "../src/index.ts";
import { unsubscribeToken } from "../src/unsubscribe.ts";
import { call, device, env, outbox, setUp, signIn } from "./helpers.ts";

beforeEach(setUp);

const phone = device("device-two-0002", "android", "Test Phone");

describe("sessions", () => {
  it("needs a valid token", async () => {
    expect((await call("GET", "/v1/me")).status).toBe(401);
    expect((await call("GET", "/v1/me", { token: "made-up" })).status).toBe(401);
  });

  it("lists devices, warns about a new one and signs it out remotely", async () => {
    const mac = await signIn("a@example.com");
    const other = await signIn("a@example.com", phone);
    expect(outbox.some((m) => m.subject === "New sign-in to Hams" && m.text.includes("Test Phone"))).toBe(true);

    const me = await call("GET", "/v1/me", { token: mac.session_token, headers: { "x-hams-version": "2.1.0" } });
    expect(me.json.devices).toHaveLength(2);
    expect(me.json.devices.find((d: { current: boolean }) => d.current).app_version).toBe("2.1.0");

    const target = me.json.devices.find((d: { current: boolean }) => !d.current);
    const after = await call("DELETE", `/v1/sessions/${target.id}`, { token: mac.session_token });
    expect(after.json.devices).toHaveLength(1);
    expect((await call("GET", "/v1/me", { token: other.session_token })).status).toBe(401);
  });

  it("replaces the old session when a device signs in again", async () => {
    const first = await signIn("a@example.com");
    const second = await signIn("a@example.com");
    expect((await call("GET", "/v1/me", { token: first.session_token })).status).toBe(401);
    expect(second.account.devices).toHaveLength(1);
  });

  it("can't sign out another user's device", async () => {
    const a = await signIn("a@example.com");
    const b = await signIn("b@example.com");
    const result = await call("DELETE", `/v1/sessions/${b.account.devices[0].id}`, { token: a.session_token });
    expect(result.status).toBe(404);
    expect((await call("GET", "/v1/me", { token: b.session_token })).status).toBe(200);
  });

  it("ends on sign-out and after long disuse", async () => {
    const a = await signIn("a@example.com");
    await call("POST", "/v1/auth/signout", { token: a.session_token });
    expect((await call("GET", "/v1/me", { token: a.session_token })).status).toBe(401);

    const b = await signIn("b@example.com");
    await env.DB.prepare("UPDATE sessions SET last_used_at = unixepoch() - 181 * 86400").run();
    expect((await call("GET", "/v1/me", { token: b.session_token })).status).toBe(401);
  });
});

describe("the account", () => {
  it("saves the name and the email choice", async () => {
    const { session_token: token } = await signIn();
    const named = await call("PATCH", "/v1/me", { token, body: { name: "  Sam\n‮Tester  " } });
    expect(named.json.name).toBe("Sam  Tester");
    const prefs = await call("PUT", "/v1/me/email-prefs", { token, body: { news: true } });
    expect(prefs.json.prefs.news).toBe(true);
    expect((await call("PUT", "/v1/me/email-prefs", { token, body: { news: "yes" } })).status).toBe(400);
  });

  it("is deleted completely", async () => {
    const { session_token: token } = await signIn("gone@example.com");
    expect((await call("DELETE", "/v1/me", { token })).status).toBe(200);
    expect((await call("GET", "/v1/me", { token })).status).toBe(401);
    for (const table of ["users", "sessions", "email_prefs", "email_codes"]) {
      const row = await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table}`).first<{ n: number }>();
      expect(row!.n, table).toBe(0);
    }
    expect(outbox.at(-1)!.subject).toBe("Your Hams account is deleted");
  });

  it("unsubscribes only with a signed link, and only on POST", async () => {
    const { session_token: token, account } = await signIn();
    await call("PUT", "/v1/me/email-prefs", { token, body: { news: true } });
    const news = async () => (await call("GET", "/v1/me", { token })).json.prefs.news;
    const link = `/unsubscribe?t=${await unsubscribeToken(env.UNSUBSCRIBE_KEY, account.id)}`;

    expect((await call("GET", link)).status).toBe(200);
    expect(await news()).toBe(true);
    expect((await call("POST", `${link}x`)).status).toBe(400);
    expect((await call("POST", `/unsubscribe?t=${account.id}.forged`)).status).toBe(400);
    expect(await news()).toBe(true);
    expect((await call("POST", link)).status).toBe(200);
    expect(await news()).toBe(false);
  });
});

describe("around the edges", () => {
  it("lets only the site's origin read answers", async () => {
    const ours = await call("OPTIONS", "/v1/me", { headers: { origin: "https://hams.wusla.co" } });
    expect(ours.headers.get("access-control-allow-origin")).toBe("https://hams.wusla.co");
    const theirs = await call("OPTIONS", "/v1/me", { headers: { origin: "https://evil.example" } });
    expect(theirs.headers.get("access-control-allow-origin")).toBeNull();
  });

  it("cleans up what has expired and keeps what hasn't", async () => {
    await signIn("a@example.com");
    await call("POST", "/v1/auth/email/start", { body: { email: "b@example.com" } });
    await cleanUp(env);
    const count = async (table: string) => (await env.DB.prepare(`SELECT COUNT(*) AS n FROM ${table}`).first<{ n: number }>())!.n;
    expect([await count("email_codes"), await count("sessions")]).toEqual([1, 1]);
    await env.DB.prepare("UPDATE email_codes SET expires_at = 0").run();
    await env.DB.prepare("UPDATE sessions SET revoked_at = 0").run();
    await cleanUp(env);
    expect([await count("email_codes"), await count("sessions")]).toEqual([0, 0]);
  });
});
