import { beforeEach, describe, expect, it } from "vitest";
import { call, env, setUp } from "./helpers.ts";

const publish = (schema: number, version: number, body: string) =>
  env.DB.prepare("INSERT INTO rules(schema, version, body, signature, published_at) VALUES (?1, ?2, ?3, ?4, 0)")
    .bind(schema, version, body, `sig-${version}`)
    .run();

describe("rules", () => {
  beforeEach(async () => {
    await setUp();
    await env.DB.prepare("DELETE FROM rules").run();
  });

  it("gives the newest version of the schema asked for, exactly as published", async () => {
    await publish(1, 2026120101, `{"version":2026120101}`);
    await publish(1, 2026120102, `{"version":2026120102, "emoji":"🔥"}`);
    await publish(2, 2026120199, `{"later":"format"}`);

    const answer = await call("GET", "/v1/rules?schema=1");
    expect(answer.status).toBe(200);
    expect(answer.text).toBe(`{"version":2026120102, "emoji":"🔥"}`);
    expect(answer.headers.get("x-hams-signature")).toBe("sig-2026120102");
    expect(answer.headers.get("etag")).toBe(`"1-2026120102"`);
    expect(answer.headers.get("cache-control")).toBe("public, max-age=300");
  });

  it("says nothing changed when the app already has it", async () => {
    await publish(1, 2026120101, "{}");
    for (const etag of [`"1-2026120101"`, `W/"1-2026120101"`]) {
      const answer = await call("GET", "/v1/rules?schema=1", { headers: { "if-none-match": etag } });
      expect(answer.status).toBe(304);
      expect(answer.text).toBe("");
    }
    expect((await call("GET", "/v1/rules?schema=1", { headers: { "if-none-match": `"1-2000010101"` } })).status).toBe(200);
  });

  it("answers 404 before anything is published and for a schema it doesn't have", async () => {
    expect((await call("GET", "/v1/rules?schema=1")).status).toBe(404);
    await publish(1, 1, "{}");
    expect((await call("GET", "/v1/rules?schema=9")).status).toBe(404);
    expect((await call("GET", "/v1/rules")).status).toBe(400);
  });
});
