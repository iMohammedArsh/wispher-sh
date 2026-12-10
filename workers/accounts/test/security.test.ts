// Each test is an attack that once worked (security review, December 2026).
import { createExecutionContext } from "cloudflare:test";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import worker from "../src/index.ts";
import { call, device, env, fakeGoogle, lastCode, outbox, setUp, signIn } from "./helpers.ts";

beforeEach(setUp);
afterEach(() => {
  vi.useRealTimers();
});

const start = (email: string, ip?: string) => call("POST", "/v1/auth/email/start", { body: { email }, ip });
const verify = (email: string, code: string, ip?: string) =>
  call("POST", "/v1/auth/email/verify", { body: { email, code, device: device() }, ip });
const wrong = () => (lastCode() === "000000" ? "000001" : "000000");
const age = (seconds: number) => env.DB.prepare("UPDATE sessions SET created_at = created_at - ?1").bind(seconds).run();
const warnings = () => outbox.filter((mail) => mail.subject === "New sign-in to Hams");
const browser = device("browser-box-00001", "web", "Browser");

describe("no sign-in can hide", () => {
  it("announces a sign-in from a browser and lists it", async () => {
    const mac = await signIn("a@example.com");
    await signIn("a@example.com", browser);
    expect(warnings()).toHaveLength(1);
    const me = await call("GET", "/v1/me", { token: mac.session_token });
    expect(me.json.devices.map((d: { platform: string }) => d.platform).sort()).toEqual(["macos", "web"]);
  });

  it("announces a sign-in that reuses a device's id", async () => {
    await signIn("a@example.com");
    await signIn("a@example.com");
    expect(warnings()).toHaveLength(1);
  });

  it("ends a browser session after an hour, and nobody else's", async () => {
    const mac = await signIn("a@example.com");
    const web = await signIn("a@example.com", browser);
    await age(3601);
    expect((await call("GET", "/v1/me", { token: web.session_token })).status).toBe(401);
    const me = await call("GET", "/v1/me", { token: mac.session_token });
    expect(me.status).toBe(200);
    expect(me.json.devices).toHaveLength(1);
  });

  it("gives a browser session no cloud speech", async () => {
    const web = await signIn("a@example.com", browser);
    expect((await call("GET", "/v1/session", { token: web.session_token })).status).toBe(401);
  });
});

describe("deleting the account", () => {
  it("needs a sign-in made in the last ten minutes", async () => {
    const old = await signIn("a@example.com");
    await age(601);
    const refused = await call("DELETE", "/v1/me", { token: old.session_token });
    expect(refused.status).toBe(403);
    expect(refused.json.error.message).toMatch(/sign in again/i);
    expect((await call("GET", "/v1/me", { token: old.session_token })).status).toBe(200);
    const fresh = await signIn("a@example.com");
    expect((await call("DELETE", "/v1/me", { token: fresh.session_token })).status).toBe(200);
  });

  it("still lets an old session sign another device out", async () => {
    const mac = await signIn("a@example.com");
    const other = await signIn("a@example.com", device("device-two-0002", "android", "Phone"));
    await age(86400);
    const target = other.account.devices.find((d) => d.current)!;
    expect((await call("DELETE", `/v1/sessions/${target.id}`, { token: mac.session_token })).status).toBe(200);
  });
});

describe("limits", () => {
  const sent = async (attempts: number, one: (i: number) => Promise<{ status: number }>) => {
    let ok = 0;
    for (let i = 0; i < attempts; i++) if ((await one(i)).status === 200) ok++;
    return ok;
  };

  it("counts an IPv6 network once, however many addresses it uses", async () => {
    expect(await sent(40, (i) => start(`a${i}@example.com`, `2001:db8:1:2::${(i + 1).toString(16)}`))).toBe(20);
  });

  it("counts a whole IPv6 block too", async () => {
    expect(await sent(120, (i) => start(`a${i}@example.com`, `2001:db8:7:${Math.floor(i / 20)}::1`))).toBe(100);
  });

  it("counts a mailbox once, however it is spelled", async () => {
    const spellings = (i: number) => (i % 2 ? `one.person+${i}@gmail.com` : `onep.erson+${i}@googlemail.com`);
    expect(await sent(20, (i) => start(spellings(i), `198.51.100.${i}`))).toBe(15);
  });

  it("doesn't let one network use up a person's codes", async () => {
    expect(await sent(20, () => start("target@example.com", "192.0.2.66"))).toBe(5);
    expect((await start("target@example.com", "203.0.113.50")).status).toBe(200);
  });

  /** `codes` fresh codes from one network, five wrong guesses at each. */
  async function guess(email: string, ip: string, codes: number): Promise<number[]> {
    const statuses: number[] = [];
    for (let c = 0; c < codes; c++) {
      expect((await start(email, ip)).status).toBe(200);
      for (let i = 0; i < 5; i++) statuses.push((await verify(email, wrong(), ip)).status);
    }
    return statuses;
  }

  it("stops one network after ten wrong guesses a day, even for the right code", async () => {
    expect(await guess("a@example.com", "192.0.2.1", 2)).toEqual(Array(10).fill(400));
    await start("a@example.com", "192.0.2.1");
    expect((await verify("a@example.com", lastCode(), "192.0.2.1")).status).toBe(429);
  });

  it("stops everyone after thirty wrong guesses a day at one address", async () => {
    for (let n = 1; n <= 3; n++) await guess("a@example.com", `192.0.2.${n}`, 2);
    await start("a@example.com", "192.0.2.4");
    expect((await verify("a@example.com", wrong(), "192.0.2.4")).status).toBe(429);
  });

  it("counts neither right codes nor guesses when no code is waiting", async () => {
    for (let i = 0; i < 20; i++) expect((await verify("a@example.com", "123456")).status).toBe(400);
    for (let i = 0; i < 3; i++) {
      await start("a@example.com");
      expect((await verify("a@example.com", lastCode())).status).toBe(200);
    }
    expect(await guess("a@example.com", "203.0.113.1", 2)).toEqual(Array(10).fill(400));
  });

  it("keeps part of the day's email for people who already have an account", async () => {
    const max = env.EMAIL_DAILY_MAX;
    try {
      await signIn("old@example.com");
      env.EMAIL_DAILY_MAX = "10";
      outbox.length = 0;
      // One was spent signing up; strangers get 7 of 10 in all.
      for (let i = 0; i < 9; i++) {
        const answer = await start(`new${i}@example.com`, `198.51.100.${i}`);
        expect([answer.status, answer.json]).toEqual([200, { ok: true }]);
      }
      expect(outbox).toHaveLength(6);
      expect((await start("old@example.com")).status).toBe(200);
      expect(outbox.at(-1)!.to).toEqual(["old@example.com"]);
      for (let i = 0; i < 2; i++) await start("old@example.com");
      const spent = await start("old@example.com");
      expect(spent.status).toBe(503);
      // Everyone gets this answer once the day's budget is gone, and it points to Google.
      expect(JSON.stringify(spent.json)).toContain("Google");
    } finally {
      env.EMAIL_DAILY_MAX = max;
    }
  });
});

describe("a Google ID token", () => {
  const nonce = "nonce-nonce-nonce-1";
  const android = (id_token: string) =>
    call("POST", "/v1/auth/google", { body: { id_token, nonce, device: device("device-two-0002", "android", "Phone") } });

  it("can't be used again by spelling its signature differently", async () => {
    const token = await (await fakeGoogle())({});
    expect((await android(token)).status).toBe(200);
    for (const variant of [`${token}=`, `${token}==`, `${token} `]) {
      expect((await android(variant)).status, JSON.stringify(variant.slice(-3))).not.toBe(200);
    }
  });

  it("stays used after midnight", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-01T23:59:00Z"));
    const token = await (await fakeGoogle())({});
    expect((await android(token)).status).toBe(200);
    vi.setSystemTime(new Date("2026-12-02T00:01:00Z"));
    expect((await android(token)).status).toBe(429);
  });
});

describe("the connection", () => {
  it("refuses plain http", async () => {
    const request = new Request("http://api.wusla.co/v1/me");
    const response = await worker.fetch!(request as Request<unknown, IncomingRequestCfProperties>, env, createExecutionContext());
    expect(response.status).toBe(403);
  });

  it("tells browsers to stay on https and not to guess content types", async () => {
    for (const path of ["/", "/v1/me", "/unsubscribe", "/nothing"]) {
      const { headers } = await call("GET", path);
      expect(headers.get("strict-transport-security"), path).toContain("max-age=");
      expect(headers.get("x-content-type-options"), path).toBe("nosniff");
    }
  });
});
