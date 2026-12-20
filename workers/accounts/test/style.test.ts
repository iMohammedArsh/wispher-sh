import { beforeEach, describe, expect, it } from "vitest";
import { call, device, env, setUp, signIn } from "./helpers.ts";

beforeEach(setUp);

const style = { guide: "Writes short, relaxed messages with no capitals.", stats: { messages: 80, emoji_pct: 12 }, studied_at: 1_800_000_000_000 };

describe("my style", () => {
  it("is empty until a device saves one, then follows the person to another device", async () => {
    const phone = await signIn("a@example.com", device("device-phone-0001", "android", "Phone"));
    const mac = await signIn("a@example.com", device("device-mac-000001", "macos", "Mac"));
    expect((await call("GET", "/v1/me/style", { token: mac.session_token })).json).toEqual({ style: null });

    const saved = await call("PUT", "/v1/me/style", { token: phone.session_token, body: style });
    expect(saved.status).toBe(200);
    const seen = await call("GET", "/v1/me/style", { token: mac.session_token });
    expect(seen.json.style).toMatchObject(style);
    expect(seen.json.style.updated_at).toBeGreaterThan(0);

    // Saving again replaces it; there is one per person.
    await call("PUT", "/v1/me/style", { token: mac.session_token, body: { ...style, guide: "Writes in full sentences." } });
    expect((await call("GET", "/v1/me/style", { token: phone.session_token })).json.style.guide).toBe("Writes in full sentences.");
    const rows = await env.DB.prepare("SELECT COUNT(*) AS n FROM style_profiles").first<{ n: number }>();
    expect(rows!.n).toBe(1);
  });

  it("is private to its owner and needs a sign-in", async () => {
    const a = await signIn("a@example.com");
    const b = await signIn("b@example.com");
    await call("PUT", "/v1/me/style", { token: a.session_token, body: style });
    expect((await call("GET", "/v1/me/style", { token: b.session_token })).json).toEqual({ style: null });
    expect((await call("GET", "/v1/me/style")).status).toBe(401);
    expect((await call("PUT", "/v1/me/style", { body: style })).status).toBe(401);
    expect((await call("DELETE", "/v1/me/style", { token: b.session_token })).status).toBe(200);
    expect((await call("GET", "/v1/me/style", { token: a.session_token })).json.style.guide).toBe(style.guide);
  });

  it("refuses anything but a short plain guide and plain counts", async () => {
    const { session_token: token } = await signIn();
    const put = (body: unknown) => call("PUT", "/v1/me/style", { token, body });
    expect((await put({ ...style, guide: "" })).status).toBe(400);
    expect((await put({ ...style, guide: "x".repeat(1001) })).status).toBe(400);
    expect((await put({ ...style, guide: "bell\u0007 character" })).status).toBe(400);
    expect((await put({ ...style, guide: 42 })).status).toBe(400);
    expect((await put({ ...style, stats: [1, 2] })).status).toBe(400);
    expect((await put({ ...style, stats: { text: "y".repeat(2100) } })).status).toBe(413);
    expect((await put({ ...style, studied_at: "yesterday" })).status).toBe(400);
    expect((await put({ guide: style.guide })).status).toBe(400);
    expect((await put({ ...style, guide: "Two lines.\nSecond line." })).status).toBe(200);
  });

  it("can be forgotten, and goes with the account", async () => {
    const { session_token: token } = await signIn();
    await call("PUT", "/v1/me/style", { token, body: style });
    expect((await call("DELETE", "/v1/me/style", { token })).json).toEqual({ style: null });
    expect((await call("GET", "/v1/me/style", { token })).json).toEqual({ style: null });

    await call("PUT", "/v1/me/style", { token, body: style });
    expect((await call("DELETE", "/v1/me", { token })).status).toBe(200);
    const rows = await env.DB.prepare("SELECT COUNT(*) AS n FROM style_profiles").first<{ n: number }>();
    expect(rows!.n).toBe(0);
  });

  it("is not for the website's sign-in", async () => {
    const web = await signIn("a@example.com", device("device-web-000001", "web", "Browser"));
    expect((await call("GET", "/v1/me/style", { token: web.session_token })).status).toBe(403);
  });

  it("is rate limited", async () => {
    const { session_token: token } = await signIn();
    let last = 200;
    for (let i = 0; i < 62; i++) last = (await call("GET", "/v1/me/style", { token })).status;
    expect(last).toBe(429);
  });
});
