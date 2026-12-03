import { beforeEach, describe, expect, it } from "vitest";
import { call, env, setUp, signIn } from "./helpers.ts";

beforeEach(setUp);

const lastUsed = async () => (await env.DB.prepare("SELECT last_used_at FROM sessions").first<{ last_used_at: number }>())!.last_used_at;

describe("the speech server's session check", () => {
  it("answers who a signed-in token belongs to, and nothing else", async () => {
    const { session_token, account } = await signIn();
    const result = await call("GET", "/v1/session", { token: session_token });
    expect(result.status).toBe(200);
    expect(result.json).toEqual({ user_id: account.id, plan: "free", created_at: account.created_at });
  });

  it("writes nothing", async () => {
    const { session_token } = await signIn();
    await env.DB.prepare("UPDATE sessions SET last_used_at = last_used_at - 1000").run();
    const before = await lastUsed();
    await call("GET", "/v1/session", { token: session_token });
    expect(await lastUsed()).toBe(before);
  });

  it("refuses no token, a made-up one and a signed-out one", async () => {
    const { session_token } = await signIn();
    expect((await call("GET", "/v1/session")).status).toBe(401);
    expect((await call("GET", "/v1/session", { token: "made-up" })).status).toBe(401);
    await call("POST", "/v1/auth/signout", { token: session_token });
    expect((await call("GET", "/v1/session", { token: session_token })).status).toBe(401);
  });
});
