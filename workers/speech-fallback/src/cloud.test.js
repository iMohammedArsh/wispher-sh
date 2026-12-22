import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { cleanUp, forgetSignIns } from "./cloud.js";
import worker from "./index.js";

const URL_ = "https://stt.example.com";
// Real sign-ins are 32 random bytes in base64url: 43 characters.
const SIGN_IN = "a".repeat(43);
const SECOND = "b".repeat(43);
const STRANGER = "c".repeat(43);
const realFetch = globalThis.fetch;
const schema = ["0001_usage.sql", "0002_word_windows.sql"]
  .map((name) => readFileSync(new URL(`../migrations/${name}`, import.meta.url), "utf8"))
  .join("\n");

/** D1's shape over a real SQLite, so the limit's SQL is the one that runs. */
function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec(schema);
  return {
    db,
    prepare: (sql) => ({
      bind: (...args) => ({
        first: async () => db.prepare(sql).get(...args) ?? null,
        all: async () => ({ results: db.prepare(sql).all(...args) }),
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
        const users = { [SIGN_IN]: "user-1", [SECOND]: "user-2" };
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
  const r = await worker.fetch(post({ token: STRANGER }), env);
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
  assert.equal((await worker.fetch(post({ token: SECOND, seconds: 8 }), env)).status, 200);
  assert.equal((await worker.fetch(post({ seconds: 11, token: SECOND }), env)).status, 429);
});

test("with the Mac down, Cloudflare transcribes until the shared allowance is used", async () => {
  const { env, used } = setup();
  mac(530);
  const first = await worker.fetch(post({ seconds: 9 }), env);
  assert.equal((await first.json()).text, "from Cloudflare");
  assert.equal(used("*backup"), 9);
  const over = await worker.fetch(post({ token: SECOND, seconds: 9 }), env);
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
  const { env } = setup({ USAGE: { prepare: () => ({ bind: () => ({ all: async () => ({ results: [] }), first: async () => { throw new Error("down"); } }) }) } });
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
  const days = env.USAGE.db.prepare("SELECT DISTINCT day FROM usage").all().map((row) => row.day);
  assert.deepEqual(days, [new Date().toISOString().slice(0, 10)]);
});

/** A WAV with a second, different format block after the audio, and junk after that. */
function twoFormats(seconds) {
  const honest = wav(seconds);
  const extra = new Uint8Array(24 + 5000);
  extra.set(honest.subarray(12, 36), 0);
  new DataView(extra.buffer).setUint32(12, 10, true); // 10 Hz
  const file = new Uint8Array(honest.length + extra.length);
  file.set(honest);
  file.set(extra, honest.length);
  return file;
}
const fmtBlocks = (bytes) => Buffer.from(bytes).toString("latin1").split("fmt ").length - 1;

test("only the checked audio is passed on, to the Mac and to Cloudflare", async () => {
  let heard;
  const { env, used } = setup({ AI: { run: async (_, input) => { heard = Buffer.from(input.audio, "base64"); return { text: "x" }; } } });
  assert.equal((await worker.fetch(post({ file: twoFormats(2) }), env)).status, 200);
  const sent = new Uint8Array(await seen[0].body.get("file").arrayBuffer());
  assert.deepEqual(sent, wav(2), "a clean file: one format block, the audio, nothing else");
  assert.equal(used("user-1"), 2);
  mac(530);
  await worker.fetch(post({ file: twoFormats(2) }), env);
  assert.equal(fmtBlocks(heard), 1);
  assert.equal(heard.length, 44 + 2 * 32000);
});

test("something that can't be a sign-in costs no lookup", async () => {
  const { env, asked } = setup();
  for (const token of ["stranger", "x".repeat(200), "no.dots.".repeat(6).slice(0, 43)]) {
    assert.equal((await worker.fetch(post({ token }), env)).status, 401);
  }
  assert.equal(asked.length, 0);
});

test("a refused sign-in is remembered for a moment", async () => {
  const { env, asked } = setup();
  await worker.fetch(post({ token: STRANGER }), env);
  await worker.fetch(post({ token: STRANGER }), env);
  assert.equal(asked.length, 1);
});

test("the Mac has a daily total; after it, Cloudflare takes over within its own", async () => {
  const { env, used } = setup({ MAC_SECONDS_PER_DAY: "3" });
  assert.equal((await (await worker.fetch(post(), env)).json()).text, "from the Mac");
  assert.equal((await (await worker.fetch(post(), env)).json()).text, "from Cloudflare");
  assert.equal(seen.length, 1);
  assert.equal(used("*mac"), 2);
  assert.equal(used("*backup"), 2);
});

test("an account made today gets a smaller allowance", async () => {
  const account = (created_at) => ({ fetch: async () => new Response(JSON.stringify({ user_id: "user-1", plan: "free", created_at })) });
  const now = Math.floor(Date.now() / 1000);
  const fresh = setup({ ACCOUNTS: account(now - 60), NEW_USER_SECONDS_PER_DAY: "3" });
  assert.equal((await worker.fetch(post(), fresh.env)).status, 200);
  const over = await worker.fetch(post(), fresh.env);
  assert.equal(over.status, 429);
  assert.match((await over.json()).error.message, /first day/);
  forgetSignIns();
  const older = setup({ ACCOUNTS: account(now - 2 * 24 * 3600), NEW_USER_SECONDS_PER_DAY: "3" });
  await worker.fetch(post(), older.env);
  assert.equal((await worker.fetch(post(), older.env)).status, 200);
});

// ---- word limits: a 5-hour session and a week -----------------------------------------------

const words = (env, subject) =>
  Object.fromEntries(env.USAGE.db.prepare("SELECT kind, words FROM windows WHERE subject = ?").all(subject).map((r) => [r.kind, r.words]));
const usageRequest = (token = SIGN_IN) => new Request(`${URL_}/v1/usage`, { headers: { authorization: `Bearer ${token}` } });

test("the words a dictation writes are counted in both windows, and the answer is passed on unchanged", async () => {
  const { env } = setup();
  mac(200, { text: "one two three four five" });
  const r = await worker.fetch(post(), env);
  assert.equal((await r.json()).text, "one two three four five");
  assert.deepEqual(words(env, "user-1"), { "5h": 5, week: 5 });
  await worker.fetch(post(), env);
  assert.deepEqual(words(env, "user-1"), { "5h": 10, week: 10 });
});

test("the Cloudflare backup's words count too, and Malayalam and Chinese count by word", async () => {
  const { env } = setup({ AI: { run: async () => ({ text: "ഇത് ഒരു പരീക്ഷണം ആണ്" }) } });
  mac(530);
  await worker.fetch(post(), env);
  assert.equal(words(env, "user-1")["5h"], 4);
  mac(200, { text: "今天天气很好" });
  await worker.fetch(post(), env);
  assert.ok(words(env, "user-1")["5h"] > 4, "Chinese text is counted, not as one word and not as nothing");
});

test("a full session refuses the next recording with when more comes, and counts nothing", async () => {
  const { env, used } = setup({ FREE_WORDS_PER_5H: "5" });
  mac(200, { text: "one two three four five six" });
  assert.equal((await worker.fetch(post(), env)).status, 200, "one dictation may pass the line");
  const over = await worker.fetch(post(), env);
  assert.equal(over.status, 429);
  const body = (await over.json()).error;
  assert.match(body.message, /this session's 5 Hams cloud words/);
  assert.match(body.message, /More in 4 h 5\d min|More in 5 h/);
  assert.equal(body.code, "words");
  assert.equal(body.window, "5h");
  assert.equal(seen.length, 1, "nothing was sent on");
  assert.equal(used("user-1"), 2, "a refused recording isn't counted as seconds either");
});

test("the week can be full while the session is not, and says so", async () => {
  const { env } = setup({ FREE_WORDS_PER_5H: "100", FREE_WORDS_PER_WEEK: "3" });
  mac(200, { text: "one two three four" });
  await worker.fetch(post(), env);
  const over = await worker.fetch(post(), env);
  assert.equal(over.status, 429);
  assert.match((await over.json()).error.message, /this week's 3 Hams cloud words/);
});

test("a window that has ended opens again", async () => {
  const { env } = setup({ FREE_WORDS_PER_5H: "5" });
  const long = Math.floor(Date.now() / 1000) - 6 * 3600;
  env.USAGE.db.prepare("INSERT INTO windows VALUES ('user-1', '5h', ?, 99)").run(long);
  mac(200, { text: "fresh start" });
  assert.equal((await worker.fetch(post(), env)).status, 200);
  assert.equal(words(env, "user-1")["5h"], 2, "the old count is gone and the window began again");
});

test("an account made today starts with a smaller session; the week is the same", async () => {
  const now = Math.floor(Date.now() / 1000);
  const account = (created_at) => ({ fetch: async () => new Response(JSON.stringify({ user_id: "user-1", plan: "free", created_at })) });
  const fresh = setup({ ACCOUNTS: account(now - 60), NEW_USER_WORDS_PER_5H: "3" });
  const m = await (await worker.fetch(usageRequest(), fresh.env)).json();
  assert.equal(m.session.limit, 3);
  assert.equal(m.week.limit, 25000);
  forgetSignIns();
  const older = setup({ ACCOUNTS: account(now - 3 * 24 * 3600), NEW_USER_WORDS_PER_5H: "3" });
  assert.equal((await (await worker.fetch(usageRequest(), older.env)).json()).session.limit, 3000);
});

test("amounts follow the plan, and an unknown plan gets the free amounts", async () => {
  const account = (plan) => ({ fetch: async () => new Response(JSON.stringify({ user_id: "user-1", plan, created_at: 1 })) });
  const extra = { FREE_WORDS_PER_5H: "100", PRO_WORDS_PER_5H: "900", PRO_WORDS_PER_WEEK: "9000" };
  const pro = await (await worker.fetch(usageRequest(), setup({ ACCOUNTS: account("pro"), ...extra }).env)).json();
  assert.deepEqual([pro.session.limit, pro.week.limit], [900, 9000]);
  forgetSignIns();
  const odd = await (await worker.fetch(usageRequest(), setup({ ACCOUNTS: account("weird plan!"), ...extra }).env)).json();
  assert.deepEqual([odd.session.limit, odd.week.limit], [100, 25000]);
});

test("GET /v1/usage shows numbers for a sign-in and nothing for anyone else", async () => {
  const { env } = setup();
  mac(200, { text: "a b c" });
  await worker.fetch(post(), env);
  const r = await worker.fetch(usageRequest(), env);
  assert.equal(r.status, 200);
  const body = await r.json();
  assert.equal(body.plan, "free");
  assert.equal(body.session.used, 3);
  assert.equal(body.session.limit, 3000);
  assert.ok(body.session.resets_at > Date.now() / 1000 + 4 * 3600);
  assert.equal(body.week.used, 3);
  assert.deepEqual(Object.keys(body).sort(), ["can_reset", "plan", "session", "week"]);
  assert.equal((await worker.fetch(usageRequest(STRANGER), env)).status, 401);
  assert.equal((await worker.fetch(new Request(`${URL_}/v1/usage`), env)).status, 401);
  assert.equal((await worker.fetch(usageRequest("server-secret"), env)).status, 401, "the owner's token has no meter");
  const other = await (await worker.fetch(usageRequest(SECOND), env)).json();
  assert.equal(other.session.used, 0, "each account has its own");
  assert.equal(other.session.resets_at, null, "a window that hasn't started has no end");
});

test("a window nobody has used yet has no end time", async () => {
  const { env } = setup();
  const body = await (await worker.fetch(usageRequest(), env)).json();
  assert.deepEqual(body.session, { used: 0, limit: 3000, resets_at: null });
});

test("the words themselves are never stored or logged", async () => {
  const logs = [];
  const log = console.error;
  console.error = (...a) => logs.push(a.join(" "));
  try {
    const { env } = setup({ USAGE: { ...d1(), } });
    mac(200, { text: "my secret sentence about Bob" });
    await worker.fetch(post(), env);
    const everything = JSON.stringify([
      env.USAGE.db.prepare("SELECT * FROM windows").all(),
      env.USAGE.db.prepare("SELECT * FROM usage").all(),
      logs,
    ]);
    assert.doesNotMatch(everything, /secret|Bob/);
  } finally {
    console.error = log;
  }
});

test("a count that can't be saved doesn't fail the dictation", async () => {
  const { env } = setup();
  const real = env.USAGE.prepare;
  env.USAGE.prepare = (sql) => {
    if (/INSERT INTO windows/.test(sql)) return { bind: () => ({ run: async () => { throw new Error("down"); } }) };
    return real(sql);
  };
  mac(200, { text: "still arrives" });
  const r = await worker.fetch(post(), env);
  assert.equal(r.status, 200);
  assert.equal((await r.json()).text, "still arrives");
});

test("the daily clean-up removes windows that have ended, and only those", async () => {
  const { env } = setup();
  const now = Math.floor(Date.now() / 1000);
  const put = env.USAGE.db.prepare("INSERT INTO windows VALUES (?, ?, ?, 1)");
  put.run("old5h", "5h", now - 6 * 3600);
  put.run("live5h", "5h", now - 3600);
  put.run("oldweek", "week", now - 8 * 24 * 3600);
  put.run("liveweek", "week", now - 6 * 24 * 3600);
  await cleanUp(env);
  const left = env.USAGE.db.prepare("SELECT subject FROM windows ORDER BY subject").all().map((r) => r.subject);
  assert.deepEqual(left, ["live5h", "liveweek"]);
});

test("only a listed account can empty its meters", async () => {
  forgetSignIns();
  const db = d1();
  const env = {
    USAGE: db,
    HAMS_TOKEN: "server-token",
    RESET_ACCOUNTS: "other, tester",
    ACCOUNTS: {
      fetch: async (_url, init) => {
        const id = init.headers.authorization.endsWith(SIGN_IN) ? "tester" : "someone";
        return Response.json({ user_id: id, created_at: 0, plan: "free" });
      },
    },
  };
  const day = new Date().toISOString().slice(0, 10);
  const now = Math.floor(Date.now() / 1000);
  for (const id of ["tester", "someone"]) {
    db.db.prepare("INSERT INTO windows VALUES (?, '5h', ?, 900)").run(id, now);
    db.db.prepare("INSERT INTO usage VALUES (?, ?, 50)").run(id, day);
    db.db.prepare("INSERT INTO usage VALUES (?, ?, 5)").run(`${id}:polish`, day);
  }
  db.db.prepare("INSERT INTO usage VALUES ('*mac', ?, 70)").run(day);
  const call = (path, method, token) =>
    worker.fetch(new Request(`${URL_}${path}`, { method, headers: { authorization: `Bearer ${token}` } }), env);

  assert.equal((await (await call("/v1/usage", "GET", SIGN_IN)).json()).can_reset, true);
  assert.equal((await (await call("/v1/usage", "GET", SECOND)).json()).can_reset, false);
  assert.equal((await call("/v1/usage/reset", "POST", SECOND)).status, 403);
  assert.equal((await call("/v1/usage/reset", "POST", "server-token")).status, 401);

  const after = await call("/v1/usage/reset", "POST", SIGN_IN);
  assert.equal(after.status, 200);
  assert.equal((await after.json()).session.used, 0);
  const left = db.db.prepare("SELECT subject FROM usage ORDER BY subject").all().map((r) => r.subject);
  assert.deepEqual(left, ["*mac", "someone", "someone:polish"]);
  assert.equal(db.db.prepare("SELECT COUNT(*) AS n FROM windows WHERE subject = 'someone'").get().n, 1);
});

test("a Mac that answers with an error hands the recording to the backup", async () => {
  forgetSignIns();
  mac(500, { error: { message: "Model: the model isn't downloaded yet." } });
  const env = {
    USAGE: d1(),
    HAMS_TOKEN: "server-token",
    CLOUD_SPEECH: "on",
    USER_SECONDS_PER_DAY: "3600",
    BACKUP_SECONDS_PER_DAY: "12000",
    ACCOUNTS: { fetch: async () => Response.json({ user_id: "tester", created_at: 0, plan: "free" }) },
    AI: { run: async () => ({ text: "from the backup" }) },
  };
  const answer = await worker.fetch(post(), env);
  assert.equal(answer.status, 200);
  assert.equal((await answer.json()).text, "from the backup");
});
