// Hams cloud speech: a signed-in user's recording, without the server token.
//
// The app sends its Hams sign-in. The Worker asks the account server whether it is real,
// counts the seconds against a daily limit and the words it writes against a 5-hour and a
// weekly limit (words.js), then sends the recording on with its *own*
// server token. The sign-in never travels past this Worker, and the account server never
// sees any audio or text. Nothing is saved or logged except the seconds used per day and the
// number of words in each window.
//
// What the user uploads is never passed on as it came: the audio is checked and put in a
// new file, so the server can't read something different from what was counted.
import { pcm16, wavHeader } from "./audio.js";
import { addWords, countWords, fullMessage, fullWindow, meters, cleanWindows } from "./words.js";

export const MAX_CLOUD_AUDIO = 8 * 1024 * 1024; // about four minutes of 16 kHz speech
const RATE = 16000;
const BYTES_PER_SECOND = RATE * 2;
const HEADER = 4096; // far more than a WAV header
const REMEMBER_MS = 5 * 60 * 1000;
const REMEMBER_NO_MS = 60 * 1000;
const REMEMBER_MAX = 2000;
/** A sign-in is 32 random bytes in base64url. Anything else isn't worth a lookup. */
const SIGN_IN = /^[A-Za-z0-9_-]{43}$/;
export const DAY = 24 * 3600;
const FIELDS = ["model", "response_format", "temperature", "hams_raw", "languages", "language", "prompt"];

export const json = (body, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", "cache-control": "no-store" } });
export const fail = (status, message) => json({ error: { message } }, status);

/** Sign-ins checked lately, by hash, so a long dictation doesn't ask once per piece. */
const known = new Map();

async function sha256(text) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
}

function remember(key, user, ms) {
  if (known.size >= REMEMBER_MAX) known.delete(known.keys().next().value);
  known.set(key, { user, until: Date.now() + ms });
  return user;
}

/** The account for this sign-in, or null when it isn't one. Throws if that can't be told. */
export async function userFor(env, token) {
  if (!SIGN_IN.test(token)) return null;
  const key = await sha256(token);
  const hit = known.get(key);
  if (hit && hit.until > Date.now()) return hit.user;
  known.delete(key);
  const answer = await env.ACCOUNTS.fetch("https://api.wusla.co/v1/session", { headers: { authorization: `Bearer ${token}` } });
  if (answer.status === 401) return remember(key, null, REMEMBER_NO_MS);
  if (!answer.ok) throw new Error(`account server answered ${answer.status}`);
  const { user_id: id, created_at: createdAt, plan } = await answer.json();
  if (!id) throw new Error("account server sent no user");
  return remember(key, { id, createdAt, plan }, REMEMBER_MS);
}

export const today = () => new Date().toISOString().slice(0, 10);

/** Adds the seconds to today's count, unless that would pass `max`. */
export async function charge(env, subject, seconds, max) {
  if (seconds > max) return false;
  const row = await env.USAGE.prepare(
    `INSERT INTO usage (subject, day, seconds) VALUES (?1, ?2, ?3)
     ON CONFLICT(subject, day) DO UPDATE SET seconds = seconds + ?3 WHERE seconds + ?3 <= ?4
     RETURNING seconds`,
  )
    .bind(subject, today(), seconds, max)
    .first();
  return row !== null && row !== undefined;
}

/**
 * Adds the words of a transcript the server just wrote to the person's windows, and passes the
 * answer on as it was. The text is only counted: never stored, never logged. A count that fails
 * must not fail the dictation.
 */
async function countFrom(env, user, response) {
  if (!response?.ok) return response;
  try {
    const raw = await response.clone().text();
    let text = raw;
    try {
      const answer = JSON.parse(raw);
      text = typeof answer?.text === "string" ? answer.text : "";
    } catch {
      // Not JSON (plain text format): count what it is.
    }
    await addWords(env, user.id, countWords(text));
  } catch (error) {
    console.error("word count failed:", error?.message || "unknown");
  }
  return response;
}

/** Reads the upload and builds a new one with only the parts a transcription needs. */
async function readUpload(request, body) {
  let form;
  try {
    form = await new Request(request.url, { method: "POST", headers: { "content-type": request.headers.get("content-type") || "" }, body }).formData();
  } catch {
    return { error: fail(400, "Couldn't read the upload.") };
  }
  const file = form.get("file");
  if (!file || typeof file === "string") return { error: fail(400, "No audio in the upload.") };
  if (file.size > MAX_CLOUD_AUDIO) return { error: fail(413, "That recording is too long for Hams cloud. Keep it under four minutes.") };
  // The limit counts bytes, so only the one format with a fixed number of bytes a second.
  // The header says which; reading only that saves copying the whole recording.
  const found = pcm16(await file.slice(0, HEADER).arrayBuffer());
  if (found?.rate !== RATE) return { error: fail(415, "Hams cloud takes 16 kHz mono WAV audio.") };
  // A new header and the samples, nothing else of theirs. A Blob of slices copies nothing.
  const length = Math.min(found.size, file.size - found.offset) & ~1;
  const audio = new Blob([wavHeader(length, RATE), file.slice(found.offset, found.offset + length)], { type: "audio/wav" });
  const clean = new FormData();
  clean.set("file", audio, "audio.wav");
  for (const name of FIELDS) {
    const value = form.get(name);
    if (typeof value === "string") clean.set(name, value.slice(0, 2000));
  }
  return { form: clean, file: audio, seconds: Math.max(1, Math.ceil(length / BYTES_PER_SECOND)) };
}

/**
 * Handles a request that carries a sign-in. `mac` sends a request to the Hams server (null
 * when it can't be reached); `workersAi` transcribes with Cloudflare.
 */
export async function cloud(request, body, env, token, { mac, workersAi }) {
  let user;
  try {
    user = await userFor(env, token);
  } catch (error) {
    console.error("sign-in check failed:", error?.message || "unknown");
    return fail(503, "Hams cloud can't check your sign-in right now.");
  }
  if (!user) return fail(401, "The server refused the token.");
  if (env.CLOUD_SPEECH !== "on" || !env.HAMS_TOKEN) return fail(503, "Hams cloud speech is switched off for now.");

  const authorization = { authorization: `Bearer ${env.HAMS_TOKEN}` };
  // A server that refuses the Worker's own token is our fault, not the user's: use the backup.
  const send = async (init) => {
    const response = await mac(request.url, { ...init, headers: authorization });
    if (response && (response.status === 401 || response.status === 403)) {
      console.error("the Hams server refused the Worker's token");
      return null;
    }
    // A server that is up but failing (a model file missing, the engine stopped) is no use either.
    if (response && response.status === 500) {
      console.error("the Hams server failed");
      return null;
    }
    return response;
  };

  if (request.method === "GET") {
    return (await send({ method: "GET" })) ?? json({ hams_server: false, fallback: "cloudflare" }, 503);
  }

  const upload = await readUpload(request, body);
  if (upload.error) return upload.error;
  // Accounts are free, so a new one starts small: making many doesn't buy much.
  const isNew = user.createdAt > Date.now() / 1000 - DAY;
  const allowance = Number(isNew ? (env.NEW_USER_SECONDS_PER_DAY ?? 120) : env.USER_SECONDS_PER_DAY);
  try {
    // Words first: a recording that is refused is not counted as seconds either.
    const full = fullWindow(await meters(env, user));
    if (full) {
      return json({ error: { message: fullMessage(full), code: "words", window: full.kind, resets_at: full.resets_at } }, 429);
    }
    if (!(await charge(env, user.id, upload.seconds, allowance))) {
      return fail(429, isNew
        ? "New accounts get fewer Hams cloud minutes on their first day. Download a speech model to keep going."
        : "You've used today's Hams cloud minutes. They come back at midnight UTC.");
    }
    // The Mac has its own total for the day, whoever is asking.
    if (await charge(env, "*mac", upload.seconds, Number(env.MAC_SECONDS_PER_DAY ?? 14400))) {
      const live = await send({ method: "POST", body: upload.form });
      if (live) return countFrom(env, user, live);
    }
    if (!(await charge(env, "*backup", upload.seconds, Number(env.BACKUP_SECONDS_PER_DAY)))) {
      return fail(503, "Today's free Hams cloud allowance is used up.");
    }
  } catch (error) {
    console.error("cloud request failed:", error?.message || "unknown");
    return fail(503, "Hams cloud isn't available right now.");
  }
  return countFrom(env, user, await workersAi(upload.form, await upload.file.arrayBuffer(), env));
}

/**
 * `GET /v1/usage`: how many Hams cloud words this account has used in its session and its week,
 * for the meters in the apps. Needs a sign-in; shows numbers only.
 */
export async function usage(env, token) {
  let user;
  try {
    user = await userFor(env, token);
  } catch (error) {
    console.error("sign-in check failed:", error?.message || "unknown");
    return fail(503, "Hams cloud can't check your sign-in right now.");
  }
  if (!user) return fail(401, "The server refused the token.");
  try {
    const m = await meters(env, user);
    return json({ plan: String(user.plan || "free"), session: m["5h"], week: m.week, can_reset: canReset(env, user) });
  } catch (error) {
    console.error("usage read failed:", error?.message || "unknown");
    return fail(503, "Hams cloud can't show your usage right now.");
  }
}

/**
 * Accounts that may empty their own meters, for testing Hams. A secret (`RESET_ACCOUNTS`, account
 * ids separated by commas), so who they are is not in the repo. Unset means nobody.
 */
function canReset(env, user) {
  return String(env.RESET_ACCOUNTS || "").split(",").some((id) => id.trim() === user.id);
}

/**
 * `POST /v1/usage/reset`: empties this account's own words, seconds and polish counts, then answers
 * like `GET /v1/usage`. The totals for everyone together are not touched.
 */
export async function resetUsage(env, token) {
  let user;
  try {
    user = await userFor(env, token);
  } catch (error) {
    console.error("sign-in check failed:", error?.message || "unknown");
    return fail(503, "Hams cloud can't check your sign-in right now.");
  }
  if (!user) return fail(401, "The server refused the token.");
  if (!canReset(env, user)) return fail(403, "This account can't reset its Hams cloud usage.");
  try {
    await env.USAGE.prepare("DELETE FROM windows WHERE subject = ?1").bind(user.id).run();
    await env.USAGE.prepare("DELETE FROM usage WHERE subject IN (?1, ?2)").bind(user.id, `${user.id}:polish`).run();
  } catch (error) {
    console.error("usage reset failed:", error?.message || "unknown");
    return fail(503, "Hams cloud couldn't reset your usage right now.");
  }
  return usage(env, token);
}

/** Daily: only today's counts matter. */
export async function cleanUp(env) {
  await env.USAGE.prepare("DELETE FROM usage WHERE day < ?1").bind(today()).run();
  await cleanWindows(env);
}

/** For tests. */
export const forgetSignIns = () => known.clear();
