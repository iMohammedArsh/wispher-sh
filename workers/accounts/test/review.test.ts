import { beforeEach, describe, expect, it } from "vitest";
import { REVIEW_TRIES } from "../src/signin.ts";
import { call, device, env, outbox, setUp } from "./helpers.ts";

beforeEach(setUp);

const email = "reviewer@example.com";
const phone = device("review-phone-0001", "android", "Review Phone");
const start = (to = email) => call("POST", "/v1/auth/email/start", { body: { email: to } });
const verify = (code: string, to = email, on = phone, ip?: string) =>
  call("POST", "/v1/auth/email/verify", { body: { email: to, code, device: on }, ip });

describe("the app store reviewer login", () => {
  it("signs in with the fixed code, again and again, and never sends email", async () => {
    expect((await start()).status).toBe(200);
    const first = await verify("424242");
    expect(first.status).toBe(200);
    expect(first.json.account.email).toBe(email);
    expect(first.json.account.plan).toBe("free");
    // A second device would normally get a "new sign-in" email.
    expect((await verify("424242", email, device("review-phone-0002", "android", "Other"))).status).toBe(200);
    expect(outbox).toHaveLength(0);
  });

  it("refuses a wrong code and caps guesses from any number of places", async () => {
    for (let i = 0; i < REVIEW_TRIES; i++) {
      expect((await verify("000000", email, phone, `198.51.100.${i}`)).status).toBe(400);
    }
    expect((await verify("424242", email, phone, "198.51.100.200")).status).toBe(429);
  });

  it("works for that address only", async () => {
    await start("someone@example.com");
    const sent = /code is (\d{6})/.exec(outbox.at(-1)!.text)![1];
    if (sent !== "424242") expect((await verify("424242", "someone@example.com")).status).toBe(400);
  });

  it("is off unless both secrets are set properly", async () => {
    const code = env.REVIEW_CODE;
    try {
      for (const unset of ["", "abc"]) {
        env.REVIEW_CODE = unset;
        expect((await verify("424242")).status).toBe(400);
      }
    } finally {
      env.REVIEW_CODE = code;
    }
  });
});
