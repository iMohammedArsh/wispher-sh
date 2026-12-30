// Hams cloud polish: a signed-in user's dictation text, cleaned up by a model we run.
//
// Same shape as Hams cloud speech (cloud.js): the app sends its Hams sign-in, the Worker asks
// the account server whether it is real, counts the request against a daily limit, then sends
// the text on with its *own* server token, to the Hams server first and to Cloudflare Workers
// AI when that can't answer. The sign-in never travels past this Worker, and the account
// server never sees any text. Nothing is saved or logged except one count per day.
//
// A meeting or note summary (`x-hams-task: summary`) is long and the Hams server's small model
// gets its facts wrong, so it goes straight to Cloudflare, with daily limits of its own so
// summaries can't use up what dictations need.
//
// This is a door to a language model, so it is narrow on purpose: exactly one system and one
// user message in, limits on both, and the Worker (not the caller) picks the model, the
// temperature and the length of the answer. Only the answer's text is sent back.
import { charge, DAY, fail, json, userFor } from "./cloud.js";

export const MAX_POLISH_BODY = 128 * 1024;
const MAX_SYSTEM = 8000; // characters; the app's longest instructions are well under this
const MAX_USER = 12000; // about 1,900 words, past the 1,500 the app sends at a time
// The app sends a summary at most 20,000 characters at a time (tags and escaping add a little).
const MAX_SUMMARY_USER = 24000;
const MAX_SUMMARY_TOKENS = 1536;
const MAX_ANSWER = 16000;
// Cloudflare retires models (error 5028), so there is a spare for when the first one fails.
const BACKUP_MODEL = "@cf/meta/llama-3.3-70b-instruct-fp8-fast";
const SPARE_MODEL = "@cf/mistralai/mistral-small-3.1-24b-instruct";
// The app only waits a few seconds, so a slow Hams server must leave time for the backup.
const MAC_WAIT_MS = 2500;
const MAC_REST_MS = 60_000;

/** Until when the Hams server is left alone after it couldn't polish. */
let macRestsUntil = 0;
export const forgetMac = () => (macRestsUntil = 0);

/** The Hams server's polish, or null. After a failure it isn't asked again for a minute. */
async function fromMac(url, env, mac, payload) {
  if (Date.now() < macRestsUntil) return null;
  // The Hams server has its own total for the day, whoever is asking.
  if (!(await charge(env, "*mac-polish", 1, Number(env.MAC_POLISH_PER_DAY ?? 2000)))) return null;
  const live = await mac(url, {
    method: "POST",
    headers: { authorization: `Bearer ${env.HAMS_TOKEN}`, "content-type": "application/json" },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(MAC_WAIT_MS),
  });
  // A server that is busy, has no model or refuses the Worker's own token: use the backup.
  const content = live?.ok ? contentOf(await live.json().catch(() => null)) : null;
  if (!content) macRestsUntil = Date.now() + MAC_REST_MS;
  return content;
}

// Workers AI starts its messages with a number (5028: model retired), which is safe to log.
const code = (error) => /^\d+/.exec(error?.message || "")?.[0] || "";

/** The first backup model that answers, or null. */
async function fromCloudflare(env, messages, limit) {
  for (const model of [env.POLISH_BACKUP_MODEL || BACKUP_MODEL, SPARE_MODEL]) {
    try {
      const result = await env.AI.run(model, { messages, temperature: 0.1, max_tokens: limit });
      const content = typeof result?.response === "string" ? result.response : contentOf(result);
      if (content?.trim()) return content;
    } catch (error) {
      // The message of an error can quote the request, so only its number is logged.
      console.error("backup polish failed:", model, error?.name || "error", code(error));
    }
  }
  return null;
}

/** The system and user text of an upload, or null when it is anything but exactly those. */
export function readMessages(body, maxUser = MAX_USER) {
  let parsed;
  try {
    parsed = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(body));
  } catch {
    return null;
  }
  const messages = parsed?.messages;
  if (!Array.isArray(messages) || messages.length !== 2) return null;
  const [system, user] = messages;
  if (system?.role !== "system" || user?.role !== "user") return null;
  if (typeof system.content !== "string" || typeof user.content !== "string") return null;
  if (!system.content.trim() || !user.content.trim()) return null;
  if (system.content.length > MAX_SYSTEM || user.content.length > maxUser) return null;
  return { system: system.content, user: user.content };
}

const words = (text) => text.split(/\s+/).filter(Boolean).length;
/** An edit is about as long as what it edits; this stops a long answer to a short question. */
const answerLimit = (user) => Math.min(1024, words(user) * 3 + 64);

const reply = (content) => json({ choices: [{ message: { role: "assistant", content: content.slice(0, MAX_ANSWER) } }] });

/** The text of an OpenAI-shaped answer, or null. */
function contentOf(answer) {
  const content = answer?.choices?.[0]?.message?.content;
  return typeof content === "string" && content.trim() ? content : null;
}

/** A summary, or one part of a long one: counted apart and written by the big model only. */
async function summarize(env, userId, isNew, messages, limit) {
  const allowance = Number(isNew ? (env.NEW_USER_SUMMARY_PER_DAY ?? 4) : (env.SUMMARY_PER_DAY ?? 12));
  if (!(await charge(env, `${userId}:summary`, 1, allowance))) {
    return fail(429, isNew
      ? "You've used today's Hams cloud summaries. New accounts get fewer on their first day; they come back at midnight UTC."
      : "You've used today's Hams cloud summaries. They come back at midnight UTC.");
  }
  if (!(await charge(env, "*summary", 1, Number(env.SUMMARY_TOTAL_PER_DAY ?? 30)))) {
    return fail(503, "Today's free Hams cloud summaries are used up.");
  }
  const content = await fromCloudflare(env, messages, limit);
  return content ? reply(content) : fail(503, "Hams cloud can't write summaries right now.");
}

/**
 * Handles a chat request that carries a sign-in. `mac` sends a request to the Hams server (null
 * when it can't be reached).
 */
export async function polish(request, body, env, token, { mac }) {
  let user;
  try {
    user = await userFor(env, token);
  } catch (error) {
    console.error("sign-in check failed:", error?.message || "unknown");
    return fail(503, "Hams cloud can't check your sign-in right now.");
  }
  if (!user) return fail(401, "The server refused the token.");
  if (env.CLOUD_POLISH !== "on" || !env.HAMS_TOKEN) return fail(503, "Hams cloud polish is switched off for now.");

  const summary = request.headers.get("x-hams-task") === "summary";
  const text = readMessages(body, summary ? MAX_SUMMARY_USER : MAX_USER);
  if (!text) return fail(400, "Hams cloud polish takes one system and one user message.");

  // Accounts are free, so a new one starts small: making many doesn't buy much.
  const isNew = user.createdAt > Date.now() / 1000 - DAY;
  const allowance = Number(isNew ? (env.NEW_USER_POLISH_PER_DAY ?? 30) : (env.POLISH_PER_DAY ?? 200));
  const limit = summary ? Math.min(MAX_SUMMARY_TOKENS, words(text.user) * 3 + 64) : answerLimit(text.user);
  const messages = [
    { role: "system", content: text.system },
    { role: "user", content: text.user },
  ];
  try {
    if (summary) return await summarize(env, user.id, isNew, messages, limit);
    if (!(await charge(env, `${user.id}:polish`, 1, allowance))) {
      return fail(429, isNew
        ? "New accounts get fewer Hams cloud polishes on their first day. They come back at midnight UTC."
        : "You've used today's Hams cloud polishes. They come back at midnight UTC.");
    }
    const local = await fromMac(request.url, env, mac, { model: "hams", messages, temperature: 0.1, max_tokens: limit, stream: false });
    if (local) return reply(local);
    // The Cloudflare allowance is shared with the speech backup, so polish gets its own small share.
    if (!(await charge(env, "*polish-backup", 1, Number(env.POLISH_BACKUP_PER_DAY ?? 100)))) {
      return fail(503, "Today's free Hams cloud polishes are used up.");
    }
    const content = await fromCloudflare(env, messages, limit);
    if (!content) return fail(503, "Hams cloud polish isn't available right now.");
    return reply(content);
  } catch (error) {
    // The message of an error can quote the request, so only that one failed is logged.
    console.error("cloud polish failed:", error?.name || "error", code(error));
    return fail(503, "Hams cloud polish isn't available right now.");
  }
}
