import test from "node:test";
import assert from "node:assert/strict";
import worker, { retryIn } from "./index.js";

const URL_ = "https://stt.example.com";
const realFetch = globalThis.fetch;
const form = (extra = {}) => {
  const f = new FormData();
  f.set("file", new Blob([new Uint8Array(64)], { type: "audio/wav" }), "audio.wav");
  for (const [k, v] of Object.entries(extra)) f.set(k, v);
  return f;
};
const post = (token, extra) => new Request(`${URL_}/v1/audio/transcriptions`, { method: "POST", headers: token ? { authorization: `Bearer ${token}` } : {}, body: form(extra) });
const env = (ai) => ({ HAMS_TOKEN: "secret", AI: { run: ai ?? (async () => ({ text: " hello there " })) } });
const mac = (status, text = "from the Mac") => { globalThis.fetch = async () => new Response(JSON.stringify({ text }), { status }); };
test.afterEach(() => { globalThis.fetch = realFetch; });

test("while the Mac answers, its answer is passed through and the backup is not used", async () => {
  mac(200);
  let used = false;
  const r = await worker.fetch(post("secret"), env(async () => { used = true; return { text: "x" }; }));
  assert.equal((await r.json()).text, "from the Mac");
  assert.equal(used, false);
});
test("a refusal from the Mac is passed through, not hidden by the backup", async () => {
  mac(401);
  assert.equal((await worker.fetch(post("secret"), env())).status, 401);
});
test("with the Mac down, the right token gets the backup transcript", async () => {
  mac(530);
  const seen = [];
  const r = await worker.fetch(post("secret", { language: "en", prompt: "Hams, Wusla" }), env(async (m, i) => { seen.push([m, i]); return { text: " hello there " }; }));
  const body = await r.json();
  assert.equal(r.status, 200);
  assert.equal(body.text, "hello there");
  assert.equal(body.hams.fallback, "cloudflare");
  assert.equal(seen[0][1].language, "en");
  assert.equal(seen[0][1].initial_prompt, "Hams, Wusla");
  assert.ok(seen[0][1].audio.length > 0);
});
test("with the Mac down, a missing or wrong token is refused and nothing is transcribed", async () => {
  globalThis.fetch = async () => { throw new TypeError("connection refused"); };
  let used = false;
  const e = env(async () => { used = true; return { text: "x" }; });
  assert.equal((await worker.fetch(post(null), e)).status, 401);
  // Anything else is treated as a sign-in, and this one is nobody's.
  const accounts = { fetch: async () => new Response("{}", { status: 401 }) };
  assert.equal((await worker.fetch(post("nope"), { ...e, ACCOUNTS: accounts })).status, 401);
  assert.equal((await worker.fetch(post("secret"), { ...e, ACCOUNTS: accounts, HAMS_TOKEN: undefined })).status, 401, "no token configured means nobody gets in");
  assert.equal(used, false);
});
test("with the Mac down, a Malayalam recording is refused with a 503, not written in Hindi", async () => {
  mac(530);
  let used = false;
  const r = await worker.fetch(post("secret", { language: "ml" }), env(async () => { used = true; return { text: "x" }; }));
  assert.equal(r.status, 503);
  assert.match((await r.json()).error.message, /Malayalam needs the Mac/);
  assert.equal(used, false);
});
test("with the Mac down, a bilingual list is still answered by the backup", async () => {
  mac(530);
  const r = await worker.fetch(post("secret", { languages: "en,ml" }), env());
  assert.equal(r.status, 200);
});
test("auto language sends no language", async () => {
  mac(530);
  let input;
  await worker.fetch(post("secret", { language: "auto" }), env(async (_, i) => { input = i; return { text: "x" }; }));
  assert.equal("language" in input, false);
});
test("a backup failure is a 503 so the app can use its own model", async () => {
  mac(530);
  const r = await worker.fetch(post("secret"), env(async () => { throw new Error("quota"); }));
  assert.equal(r.status, 503);
  assert.match((await r.json()).error.message, /quota/);
});
test("the capability check is a 503, never a 404, while the Mac is down", async () => {
  mac(530);
  const r = await worker.fetch(new Request(`${URL_}/v1/hams`), env());
  assert.equal(r.status, 503);
  mac(200, "ignored");
  assert.equal((await worker.fetch(new Request(`${URL_}/v1/hams`), env())).status, 200);
});
test("an oversized recording is refused while the Mac is down", async () => {
  mac(530);
  const big = new FormData();
  big.set("file", new Blob([new Uint8Array(9 * 1024 * 1024)]), "a.wav");
  const r = await worker.fetch(new Request(`${URL_}/v1/audio/transcriptions`, { method: "POST", headers: { authorization: "Bearer secret" }, body: big }), env());
  assert.equal(r.status, 413);
});

test("a guess outside the speaker's languages is written again in their main one", async () => {
  mac(530);
  const asked = [];
  const r = await worker.fetch(post("secret", { languages: "en,ar" }), env(async (_, i) => {
    asked.push(i.language);
    return i.language ? { text: "hello" } : { text: "helo", transcription_info: { language: "ms" } };
  }));
  assert.equal((await r.json()).text, "hello");
  assert.deepEqual(asked, [undefined, "en"]);
});
test("a guess the speaker listed, or with no list, is kept", () => {
  assert.equal(retryIn("ar", "en,ar"), null);
  assert.equal(retryIn("ms", ""), null);
  assert.equal(retryIn(undefined, "en"), null);
});
test("what may be Malayalam is never forced into another language", () => {
  assert.equal(retryIn("ta", "en,ml"), null);
  assert.equal(retryIn("tr", "en,ml"), null);
  assert.equal(retryIn("ms", "ml,en"), null);
  assert.equal(retryIn("ms", "en,ml"), "en");
});
