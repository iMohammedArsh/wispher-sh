import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { cleanUp, forgetSignIns } from "./cloud.js";
import worker from "./index.js";

const URL_ = "https://stt.example.com";
const SIGN_IN = "sign-in-token-of-a-user";
const realFetch = globalThis.fetch;
const schema = readFileSync(new URL("../migrations/0001_usage.sql", import.meta.url), "utf8");

/** D1's shape over a real SQLite, so the limit's SQL is the one that runs. */
function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec(schema);
  return {
    db,
    prepare: (sql) => ({
      bind: (...args) => ({
        first: async () => db.prepare(sql).get(...args) ?? null,
        run: async () => db.prepare(sql).run(...args),
      }),
    }),
  };
}

/** `seconds` of 16 kHz mono 16-bit silence. */
function wav(seconds, rate = 16000) {
  const data = seconds * rate * 2;
  const bytes = new Uint8Array(44 + data);
  const view = new DataView(bytes.buffer);
  const text = (at, s) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)));
  text(0, "RIFF"); view.setUint32(4, 36 + data, true); text(8, "WAVE"); text(12, "fmt ");
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true);
  view.setUint32(24, rate, true); view.setUint32(28, rate * 2, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true);
  text(36, "data"); view.setUint32(40, data, true);
  return bytes;
}

function post({ token = SIGN_IN, seconds = 2, file = wav(seconds), fields = {} } = {}) {
  const form = new FormData();
  form.set("file", new Blob([file], { type: "audio/wav" }), "audio.wav");
  for (const [k, v] of Object.entries(fields)) form.set(k, v);
  return new Request(`${URL_}/v1/audio/transcriptions`, { method: "POST", headers: { authorization: `Bearer ${token}`, cookie: "a=b" }, body: form });
}
const probe = (token = SIGN_IN) => new Request(`${URL_}/v1/hams`, { headers: { authorization: `Bearer ${token}` } });

let seen;
/** The Mac: records what reached it. */
function mac(status = 200, body = { text: "from the Mac" }) {
  globalThis.fetch = async (url, init) => {
    seen.push({ url: String(url?.url ?? url), headers: new Headers(init?.headers ?? url.headers), body: init?.body });
    return new Response(JSON.stringify(body), { status });
  };
}

function setup(over = {}) {
  const asked = [];
  const env = {
    HAMS_TOKEN: "server-secret",
    CLOUD_SPEECH: "on",
    USER_SECONDS_PER_DAY: "10",
    BACKUP_SECONDS_PER_DAY: "15",
    USAGE: d1(),
    AI: { run: async () => ({ text: " from Cloudflare " }) },
    ACCOUNTS: {
      fetch: async (url, init) => {
        asked.push(String(url));
        const token = new Headers(init.headers).get("authorization").slice(7);
        const users = { [SIGN_IN]: "user-1", "second-user-token": "user-2" };
        return users[token]
          ? new Response(JSON.stringify({ user_id: users[token], plan: "free" }))
          : new Response("{}", { status: 401 });
      },
    },
    ...over,
  };
  return { env, asked, used: (subject) => env.USAGE.db.prepare("SELECT seconds FROM usage WHERE subject = ?").get(subject)?.seconds ?? 0 };
}

test.beforeEach(() => { seen = []; forgetSignIns(); mac(); });
test.afterEach(() => { globalThis.fetch = realFetch; });

test("a signed-in user is transcribed by the Mac with the server's token, not their own", async () => {
  const { env, used } = setup();
  const r = await worker.fetch(post({ fields: { language: "en", hams_raw: "1", extra: "dropped" } }), env);
  assert.equal(r.status, 200);
  assert.equal((await r.json()).text, "from the Mac");
  assert.equal(seen.length, 1);
  assert.deepEqual([...seen[0].headers.keys()], ["authorization"], "no cookie or other header of theirs travels on");
  assert.equal(seen[0].headers.get("authorization"), "Bearer server-secret");
  assert.equal(seen[0].body.get("language"), "en");
  assert.equal(seen[0].body.get("hams_raw"), "1");
  assert.equal(seen[0].body.get("extra"), null);
  assert.equal(seen[0].body.get("file").size, 44 + 2 * 32000);
  assert.equal(used("user-1"), 2);
});

test("an unknown sign-in is refused before anything is sent or counted", async () => {
  const { env, used } = setup();
  const r = await worker.fetch(post({ token: "stranger" }), env);
  assert.equal(r.status, 401);
  assert.equal(seen.length, 0);
  assert.equal(used("user-1"), 0);
});

test("the sign-in is checked once for the pieces of a long dictation", async () => {
  const { env, asked } = setup();
  await worker.fetch(post(), env);
  await worker.fetch(post(), env);
  assert.equal(asked.length, 1);
});

test("each account has its own daily limit", async () => {
  const { env, used } = setup();
  assert.equal((await worker.fetch(post({ seconds: 8 }), env)).status, 200);
  const over = await worker.fetch(post({ seconds: 3 }), env);
  assert.equal(over.status, 429);
  assert.match((await over.json()).error.message, /today/);
  assert.equal(used("user-1"), 8, "a refused recording isn't counted");
  assert.equal((await worker.fetch(post({ seconds: 2 }), env)).status, 200, "what is left can still be used");
  assert.equal((await worker.fetch(post({ token: "second-user-token", seconds: 8 }), env)).status, 200);
  assert.equal((await worker.fetch(post({ seconds: 11, token: "second-user-token" }), env)).status, 429);
});

test("with the Mac down, Cloudflare transcribes until the shared allowance is used", async () => {
  const { env, used } = setup();
  mac(530);
  const first = await worker.fetch(post({ seconds: 9 }), env);
  assert.equal((await first.json()).text, "from Cloudflare");
  assert.equal(used("*backup"), 9);
  const over = await worker.fetch(post({ token: "second-user-token", seconds: 9 }), env);
  assert.equal(over.status, 503, "503 so the app can use its own model");
});

test("the Mac does not count against the Cloudflare allowance", async () => {
  const { env, used } = setup();
  await worker.fetch(post(), env);
  assert.equal(used("*backup"), 0);
});

test("a Mac that refuses the Worker's token is not blamed on the user", async () => {
  const { env } = setup();
  mac(401);
  const r = await worker.fetch(post(), env);
  assert.equal(r.status, 200);
  assert.equal((await r.json()).text, "from Cloudflare");
});

test("only 16 kHz mono WAV is accepted, so seconds can be counted", async () => {
  const { env } = setup();
  assert.equal((await worker.fetch(post({ file: new Uint8Array(5000) }), env)).status, 415);
  assert.equal((await worker.fetch(post({ file: wav(2, 48000) }), env)).status, 415);
  assert.equal(seen.length, 0);
});

test("the off switch stops cloud speech but not the owner's token", async () => {
  const { env } = setup({ CLOUD_SPEECH: "off" });
  assert.equal((await worker.fetch(post(), env)).status, 503);
  assert.equal(seen.length, 0);
  assert.equal((await worker.fetch(post({ token: "server-secret" }), env)).status, 200);
});

test("an account server that can't answer is a 503, never a 401", async () => {
  const { env } = setup({ ACCOUNTS: { fetch: async () => new Response("{}", { status: 500 }) } });
  assert.equal((await worker.fetch(post(), env)).status, 503);
  assert.equal(seen.length, 0);
});

test("a broken usage database refuses rather than letting everyone through", async () => {
  const { env } = setup({ USAGE: { prepare: () => ({ bind: () => ({ first: async () => { throw new Error("down"); } }) }) } });
  assert.equal((await worker.fetch(post(), env)).status, 503);
  assert.equal(seen.length, 0);
});

test("the capability check asks the Mac with the server's token", async () => {
  const { env } = setup();
  mac(200, { hams_server: true, accepts_raw: true });
  const r = await worker.fetch(probe(), env);
  assert.equal((await r.json()).accepts_raw, true);
  assert.equal(seen[0].headers.get("authorization"), "Bearer server-secret");
});

test("a sign-in never reaches the Mac by another path", async () => {
  const { env } = setup();
  await worker.fetch(new Request(`${URL_}/anything`, { headers: { authorization: `Bearer ${SIGN_IN}` } }), env);
  assert.equal(seen[0].headers.get("authorization"), null);
});

test("old days are deleted", async () => {
  const { env } = setup();
  env.USAGE.db.exec("INSERT INTO usage VALUES ('user-1', '2000-01-01', 5)");
  await worker.fetch(post(), env);
  await cleanUp(env);
  assert.equal(env.USAGE.db.prepare("SELECT COUNT(*) AS n FROM usage").get().n, 1);
});
