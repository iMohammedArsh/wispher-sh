import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { forgetSignIns } from "./cloud.js";
import { forgetMac, readMessages } from "./polish.js";
import worker from "./index.js";

const URL_ = "https://stt.example.com";
const SIGN_IN = "a".repeat(43);
const NEWBIE = "b".repeat(43);
const STRANGER = "c".repeat(43);
const realFetch = globalThis.fetch;
const realError = console.error;
const schema = readFileSync(new URL("../migrations/0001_usage.sql", import.meta.url), "utf8");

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

const SECRET_WORDS = "my password is hunter2 and the launch is on friday";
const chat = (over = {}) => ({
  model: "gpt-9000",
  temperature: 2,
  max_tokens: 100000,
  stream: true,
  tools: [{ x: 1 }],
  messages: [
    { role: "system", content: "Clean up the dictation." },
    { role: "user", content: `<transcript>${SECRET_WORDS}</transcript>` },
  ],
  ...over,
});
function post({ token = SIGN_IN, body = chat(), raw } = {}) {
  return new Request(`${URL_}/v1/chat/completions`, {
    method: "POST",
    headers: { authorization: `Bearer ${token}`, cookie: "a=b", "content-type": "application/json" },
    body: raw ?? JSON.stringify(body),
  });
}

let seen;
/** The Hams server: records what reached it. */
function mac(status = 200, body = { choices: [{ message: { content: "From the Mac." } }] }) {
  globalThis.fetch = async (url, init) => {
    seen.push({ url: String(url?.url ?? url), headers: new Headers(init?.headers ?? url.headers), body: init?.body });
    return new Response(typeof body === "string" ? body : JSON.stringify(body), { status });
  };
}
const macDown = () => { globalThis.fetch = async () => { throw new Error("offline"); }; };

function setup(over = {}) {
  const ran = [];
  const env = {
    HAMS_TOKEN: "server-secret",
    CLOUD_POLISH: "on",
    POLISH_PER_DAY: "3",
    NEW_USER_POLISH_PER_DAY: "1",
    POLISH_BACKUP_PER_DAY: "2",
    USAGE: d1(),
    AI: { run: async (model, input) => { ran.push({ model, input }); return { response: " From Cloudflare. " }; } },
    ACCOUNTS: {
      fetch: async (_url, init) => {
        const token = new Headers(init.headers).get("authorization").slice(7);
        const now = Math.floor(Date.now() / 1000);
        const users = { [SIGN_IN]: ["user-1", now - 30 * 86400], [NEWBIE]: ["user-2", now - 60] };
        const [id, created_at] = users[token] ?? [];
        return id ? new Response(JSON.stringify({ user_id: id, created_at })) : new Response("{}", { status: 401 });
      },
    },
    ...over,
  };
  return { env, ran, used: (subject) => env.USAGE.db.prepare("SELECT seconds FROM usage WHERE subject = ?").get(subject)?.seconds ?? 0 };
}

test.beforeEach(() => { seen = []; forgetSignIns(); forgetMac(); mac(); });
test.afterEach(() => { globalThis.fetch = realFetch; console.error = realError; });

test("a signed-in user is polished by the Hams server with the server's token, not their own", async () => {
  const { env, used } = setup();
  const r = await worker.fetch(post(), env);
  assert.equal(r.status, 200);
  assert.deepEqual(await r.json(), { choices: [{ message: { role: "assistant", content: "From the Mac." } }] });
  assert.equal(seen.length, 1);
  assert.deepEqual([...seen[0].headers.keys()].sort(), ["authorization", "content-type"], "no cookie or other header of theirs travels on");
  assert.equal(seen[0].headers.get("authorization"), "Bearer server-secret");
  assert.equal(used("user-1:polish"), 1);
  assert.equal(used("*mac-polish"), 1);
});

test("the Worker, not the caller, chooses the model, the length and everything else", async () => {
  const { env } = setup();
  await worker.fetch(post(), env);
  const sent = JSON.parse(seen[0].body);
  assert.deepEqual(Object.keys(sent).sort(), ["max_tokens", "messages", "model", "stream", "temperature"]);
  assert.equal(sent.model, "hams");
  assert.equal(sent.stream, false);
  assert.equal(sent.temperature, 0.1);
  // 10 words: 3 a word and 64 to spare, nowhere near what they asked for.
  assert.equal(sent.max_tokens, 94);
  assert.equal(sent.messages.length, 2);
});

test("an unknown sign-in is refused before anything is sent or counted", async () => {
  const { env, used } = setup();
  const r = await worker.fetch(post({ token: STRANGER }), env);
  assert.equal(r.status, 401);
  assert.equal(seen.length, 0);
  assert.equal(used("user-1:polish"), 0);
});

test("anything but one system and one user message is refused, and not counted", async () => {
  const { env, used } = setup();
  const system = { role: "system", content: "s" };
  const user = { role: "user", content: "u" };
  const bad = [
    { messages: [user] },
    { messages: [system, user, user] },
    { messages: [user, system] },
    { messages: [system, { role: "user", content: ["u"] }] },
    { messages: [system, { role: "user", content: "  " }] },
    { messages: [{ role: "system", content: "s".repeat(8001) }, user] },
    { messages: [system, { role: "user", content: "u".repeat(12001) }] },
    { messages: "hello" },
    {},
  ];
  for (const body of bad) assert.equal((await worker.fetch(post({ body }), env)).status, 400, JSON.stringify(body).slice(0, 80));
  assert.equal((await worker.fetch(post({ raw: "not json" }), env)).status, 400);
  assert.equal((await worker.fetch(post({ raw: new Uint8Array([0xff, 0xfe, 0x00]) }), env)).status, 400);
  assert.equal(seen.length, 0);
  assert.equal(used("user-1:polish"), 0);
});

test("a body past the limit is refused unread", async () => {
  const { env } = setup();
  const big = JSON.stringify(chat({ messages: [{ role: "system", content: "s" }, { role: "user", content: "u".repeat(140000) }] }));
  assert.equal((await worker.fetch(post({ raw: big }), env)).status, 413);
  assert.equal(seen.length, 0);
});

test("the off switch turns it off for everyone", async () => {
  const { env, used } = setup({ CLOUD_POLISH: "off" });
  const r = await worker.fetch(post(), env);
  assert.equal(r.status, 503);
  assert.match((await r.json()).error.message, /switched off/);
  assert.equal(seen.length, 0);
  assert.equal(used("user-1:polish"), 0);
});

test("each account has a daily number of polishes, and a new one has fewer", async () => {
  const { env } = setup();
  for (let i = 0; i < 3; i++) assert.equal((await worker.fetch(post(), env)).status, 200);
  const over = await worker.fetch(post(), env);
  assert.equal(over.status, 429);
  assert.match((await over.json()).error.message, /today's Hams cloud polishes/);

  assert.equal((await worker.fetch(post({ token: NEWBIE }), env)).status, 200);
  const newOver = await worker.fetch(post({ token: NEWBIE }), env);
  assert.equal(newOver.status, 429);
  assert.match((await newOver.json()).error.message, /New accounts/);
});

test("with the Hams server down, Cloudflare polishes, with the same limits", async () => {
  macDown();
  const { env, ran, used } = setup();
  const r = await worker.fetch(post(), env);
  assert.equal(r.status, 200);
  assert.equal((await r.json()).choices[0].message.content, " From Cloudflare. ");
  assert.equal(ran.length, 1);
  assert.equal(ran[0].model, "@cf/meta/llama-3.3-70b-instruct-fp8-fast");
  assert.deepEqual(Object.keys(ran[0].input).sort(), ["max_tokens", "messages", "temperature"]);
  assert.equal(ran[0].input.max_tokens, 94);
  assert.equal(used("*polish-backup"), 1);
});

test("a Hams server that answers badly is the same as one that is down", async () => {
  for (const [status, body] of [[500, { error: "no" }], [401, {}], [200, "not json"], [200, { choices: [] }], [200, { choices: [{ message: { content: "  " } }] }]]) {
    forgetMac();
    mac(status, body);
    const { env, ran } = setup();
    const r = await worker.fetch(post(), env);
    assert.equal(r.status, 200, `${status}`);
    assert.equal(ran.length, 1, `${status}`);
  }
});

test("a Hams server that can't polish is left alone for a minute", async () => {
  mac(503, {});
  const { env, ran, used } = setup();
  await worker.fetch(post(), env);
  await worker.fetch(post(), env);
  assert.equal(seen.length, 1);
  assert.equal(ran.length, 2);
  assert.equal(used("*mac-polish"), 1);
});

test("when the first backup model fails, the spare one answers", async () => {
  macDown();
  const logged = [];
  console.error = (...args) => logged.push(args.join(" "));
  const tried = [];
  const AI = {
    run: async (model) => {
      tried.push(model);
      if (tried.length === 1) throw new Error(`5028: ${SECRET_WORDS}`);
      return { choices: [{ message: { content: "From the spare." } }] };
    },
  };
  const { env } = setup({ AI });
  const r = await worker.fetch(post(), env);
  assert.equal((await r.json()).choices[0].message.content, "From the spare.");
  assert.equal(new Set(tried).size, 2);
  assert.match(logged.join(), /5028/);
  assert.doesNotMatch(logged.join(), /hunter2/);
});

test("when the day's Cloudflare share is used up the answer is a 503 the app can live with", async () => {
  macDown();
  const { env } = setup({ POLISH_BACKUP_PER_DAY: "1", POLISH_PER_DAY: "10" });
  assert.equal((await worker.fetch(post(), env)).status, 200);
  const r = await worker.fetch(post(), env);
  assert.equal(r.status, 503);
  assert.match((await r.json()).error.message, /used up/);
});

test("the Hams server's total for the day is its own limit", async () => {
  const { env, ran } = setup({ MAC_POLISH_PER_DAY: "1", POLISH_PER_DAY: "10" });
  await worker.fetch(post(), env);
  assert.equal(seen.length, 1);
  await worker.fetch(post(), env);
  assert.equal(seen.length, 1, "the second went to the backup, not the Mac");
  assert.equal(ran.length, 1);
});

test("the server's own token on the same path goes to the Mac as it always did", async () => {
  const { env, used } = setup();
  const r = await worker.fetch(post({ token: "server-secret", raw: "anything" }), env);
  assert.equal(r.status, 200);
  assert.equal(seen.length, 1);
  assert.equal(seen[0].headers.get("authorization"), "Bearer server-secret");
  assert.equal(used("user-1:polish"), 0);
});

test("what was said is not written to any log, even when a failure quotes it", async () => {
  const logged = [];
  console.error = (...args) => logged.push(args.join(" "));
  macDown();
  const { env } = setup({ AI: { run: async () => { throw new Error(`bad input: ${SECRET_WORDS}`); } } });
  const r = await worker.fetch(post(), env);
  assert.equal(r.status, 503);
  assert.ok(!JSON.stringify(await r.clone().json()).includes("hunter2"));
  assert.ok(logged.length > 0);
  for (const line of logged) assert.ok(!line.includes("hunter2") && !line.includes("friday"), line);
});

test("a sign-in that can't be checked is a 503, not a free pass", async () => {
  const { env } = setup({ ACCOUNTS: { fetch: async () => new Response("", { status: 500 }) } });
  const r = await worker.fetch(post(), env);
  assert.equal(r.status, 503);
  assert.equal(seen.length, 0);
});

test("readMessages takes exactly a system and a user message", () => {
  const enc = (v) => new TextEncoder().encode(JSON.stringify(v));
  assert.deepEqual(readMessages(enc(chat())), { system: "Clean up the dictation.", user: `<transcript>${SECRET_WORDS}</transcript>` });
  assert.equal(readMessages(enc({ messages: [] })), null);
  assert.equal(readMessages(new Uint8Array()), null);
});

const summaryPost = ({ token, user = `<transcript>${SECRET_WORDS}</transcript>` } = {}) => {
  const body = chat({ messages: [{ role: "system", content: "Summarise." }, { role: "user", content: user }] });
  const request = post({ token, body });
  request.headers.set("x-hams-task", "summary");
  return request;
};

test("a summary goes straight to the big model and is counted apart from dictations", async () => {
  const { env, ran, used } = setup();
  const r = await worker.fetch(summaryPost(), env);
  assert.equal(r.status, 200);
  assert.equal((await r.json()).choices[0].message.content, " From Cloudflare. ");
  assert.equal(seen.length, 0, "the Hams server is not asked");
  assert.match(ran[0].model, /llama-3\.3-70b/);
  assert.equal(used("user-1:summary"), 1);
  assert.equal(used("*summary"), 1);
  assert.equal(used("user-1:polish"), 0);
  assert.equal(used("*polish-backup"), 0);
});

test("a summary may be much longer than a dictation, but not without end", async () => {
  const { env } = setup();
  assert.equal((await worker.fetch(summaryPost({ user: "word ".repeat(4000) }), env)).status, 200);
  assert.equal((await worker.fetch(summaryPost({ user: "x".repeat(24001) }), env)).status, 400);
  const dictation = chat({ messages: [{ role: "system", content: "Clean." }, { role: "user", content: "x".repeat(12001) }] });
  assert.equal((await worker.fetch(post({ body: dictation }), env)).status, 400);
});

test("each account has its own summary limit, smaller on the first day", async () => {
  const { env, ran } = setup({ SUMMARY_PER_DAY: "2", NEW_USER_SUMMARY_PER_DAY: "1" });
  assert.equal((await worker.fetch(summaryPost(), env)).status, 200);
  assert.equal((await worker.fetch(summaryPost(), env)).status, 200);
  const r = await worker.fetch(summaryPost(), env);
  assert.equal(r.status, 429);
  assert.match((await r.json()).error.message, /used today's Hams cloud summaries/);
  assert.equal((await worker.fetch(summaryPost({ token: NEWBIE }), env)).status, 200);
  assert.equal((await worker.fetch(summaryPost({ token: NEWBIE }), env)).status, 429);
  assert.equal(ran.length, 3);
});

test("everyone together has a summary limit, and dictations are still polished after it", async () => {
  const { env } = setup({ SUMMARY_TOTAL_PER_DAY: "1" });
  assert.equal((await worker.fetch(summaryPost(), env)).status, 200);
  const r = await worker.fetch(summaryPost(), env);
  assert.equal(r.status, 503);
  assert.match((await r.json()).error.message, /summaries are used up/);
  assert.equal((await worker.fetch(post(), env)).status, 200);
});
