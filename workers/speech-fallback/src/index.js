// Free always-on backup for the Hams speech server.
//
// stt.wusla.co normally reaches the Hams server on the Mac through a Cloudflare tunnel; the
// Worker sits in front. While the Mac answers, requests pass straight through, so the
// server's own token check and quiet-speech engine do the work. When the tunnel is down
// (Mac off or asleep) the Worker checks the same token and transcribes with Cloudflare's
// Whisper instead, so the apps keep one address and need no change.
//
// A request that carries a Hams sign-in instead of the server token is Hams cloud speech
// (cloud.js) or, on /chat/completions, Hams cloud polish (polish.js): checked, limited per
// day, and sent on with the Worker's own token.
//
// What the backup lacks: the Hams engine's noise gate and voice-band trim. It only lifts
// quiet audio (audio.js). Recordings go to Cloudflare while the backup is in use.
import { boost, toBase64 } from "./audio.js";
import { cleanUp, cloud, json, resetUsage, usage } from "./cloud.js";
import { MAX_POLISH_BODY, polish } from "./polish.js";

const MODEL = "@cf/openai/whisper-large-v3-turbo";
const MAX_UPLOAD = 25 * 1024 * 1024;
const MAX_BACKUP_AUDIO = 8 * 1024 * 1024; // about four minutes of 16 kHz speech
const DOWN = new Set([502, 503, 504, 520, 521, 522, 523, 524, 525, 526, 527, 530]);

/** Compares without stopping at the first difference. */
function sameToken(given, expected) {
  if (!expected) return false;
  const a = new TextEncoder().encode(given);
  const b = new TextEncoder().encode(expected);
  let diff = a.length ^ b.length;
  for (let i = 0; i < Math.max(a.length, b.length); i++) diff |= (a[i] ?? 0) ^ (b[i] ?? 0);
  return diff === 0;
}

function bearer(request) {
  const header = request.headers.get("authorization") || "";
  return header.toLowerCase().startsWith("bearer ") ? header.slice(7).trim() : "";
}

/** Sends a request to the Mac. null when the Mac can't be reached. */
async function mac(url, init) {
  try {
    const response = await fetch(url, { ...init, redirect: "manual" });
    return DOWN.has(response.status) ? null : response;
  } catch {
    return null;
  }
}

async function backup(request, body, env) {
  if (!sameToken(bearer(request), env.HAMS_TOKEN)) {
    return json({ error: { message: "The server refused the token." } }, 401);
  }
  if (body.byteLength > MAX_BACKUP_AUDIO) {
    return json({ error: { message: "The Mac is offline and this recording is too long for the backup." } }, 413);
  }
  let form;
  try {
    form = await new Request(request.url, { method: "POST", headers: { "content-type": request.headers.get("content-type") || "" }, body }).formData();
  } catch {
    return json({ error: { message: "Couldn't read the upload." } }, 400);
  }
  const file = form.get("file");
  if (!file || typeof file === "string") return json({ error: { message: "No audio in the upload." } }, 400);
  // Cloudflare's Whisper can't write Malayalam: it answers in Hindi letters. A recording
  // that is known to be Malayalam gets an honest 503 ("the Mac is needed"), not that.
  // (A bilingual list is answered: the speaker may have used the other language, and the
  // app drops a result in the wrong script.)
  if (String(form.get("language") || "").trim() === "ml") {
    return json({ error: { message: "Malayalam needs the Mac's speech server. The backup can't write it." } }, 503);
  }
  return workersAi(form, await file.arrayBuffer(), env);
}

// Languages the backup can't write, and the ones Whisper takes Malayalam speech for. For a
// speaker of the former, a guess among the latter must not be rewritten: forced into English,
// Malayalam comes out translated.
const CANT_WRITE = ["ml", "ta", "te", "kn", "si"];
const LOOKS_LIKE_THEM = ["hi", "mr", "ne", "sa", "bn", "as", "pa", "gu", "ta", "te", "kn", "si", "ur", "tr"];

/**
 * The backup guesses among every language it knows. When it guesses one the speaker didn't
 * list (accented English heard as Malay, say), the language to write the recording in again:
 * their main one. null to keep the first answer.
 */
export function retryIn(heard, languages) {
  const spoken = String(languages || "").split(",").map((c) => c.trim()).filter((c) => c && c !== "auto");
  if (!heard || !spoken.length || spoken.includes(heard)) return null;
  if (CANT_WRITE.includes(spoken[0])) return null;
  if (spoken.some((c) => CANT_WRITE.includes(c)) && LOOKS_LIKE_THEM.includes(heard)) return null;
  return spoken[0];
}

/** Cloudflare's Whisper. */
async function workersAi(form, audio, env) {
  const { buffer, gainDb } = boost(audio);
  const input = { audio: toBase64(buffer) };
  const language = String(form.get("language") || "").trim();
  if (language && language !== "auto") input.language = language;
  const prompt = String(form.get("prompt") || "").trim();
  if (prompt) input.initial_prompt = prompt;

  try {
    let result = await env.AI.run(MODEL, input);
    if (!input.language) {
      const again = retryIn(result?.transcription_info?.language, form.get("languages"));
      if (again) result = await env.AI.run(MODEL, { ...input, language: again });
    }
    return json({ text: String(result?.text ?? "").trim(), hams: { fallback: "cloudflare", model: MODEL, gain_db: gainDb } });
  } catch (error) {
    // 503 so the apps treat it as "server unavailable" and use the model on the device.
    return json({ error: { message: `The backup engine failed (${error?.message || "unknown"}). The free daily allowance may be used up.` } }, 503);
  }
}

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    const probe = request.method === "GET" && path === "/v1/hams";
    const transcription = request.method === "POST" && /\/audio\/transcriptions$/.test(path);
    const chat = request.method === "POST" && /\/chat\/completions$/.test(path);
    const token = bearer(request);
    // No token, or the server's own: the Mac decides, as it always has.
    const direct = !token || sameToken(token, env.HAMS_TOKEN);

    // The meters in the apps: words used in this session and this week. A sign-in only.
    if (request.method === "GET" && path === "/v1/usage") {
      if (!token || direct) return json({ error: { message: "Sign in to see your Hams cloud usage." } }, 401);
      return usage(env, token);
    }

    // For the accounts that test Hams: empty their own meters.
    if (request.method === "POST" && path === "/v1/usage/reset") {
      if (!token || direct) return json({ error: { message: "Sign in to reset your Hams cloud usage." } }, 401);
      return resetUsage(env, token);
    }

    // Hams cloud polish: a sign-in on a chat request. The server's own token passes through below.
    if (chat && !direct) {
      if (Number(request.headers.get("content-length") || 0) > MAX_POLISH_BODY) return json({ error: { message: "Upload too large." } }, 413);
      const body = await request.arrayBuffer();
      if (body.byteLength > MAX_POLISH_BODY) return json({ error: { message: "Upload too large." } }, 413);
      return polish(request, body, env, token, { mac });
    }

    if (!probe && !transcription) {
      if (direct) return fetch(request);
      // A sign-in must not reach the Mac by any path.
      const headers = new Headers(request.headers);
      headers.delete("authorization");
      return fetch(new Request(request, { headers }));
    }

    let body;
    if (transcription) {
      if (Number(request.headers.get("content-length") || 0) > MAX_UPLOAD) return json({ error: { message: "Upload too large." } }, 413);
      body = await request.arrayBuffer();
      if (body.byteLength > MAX_UPLOAD) return json({ error: { message: "Upload too large." } }, 413);
    }
    if (!direct) return cloud(request, body, env, token, { mac, workersAi });

    const live = await mac(request.url, { method: request.method, headers: request.headers, body });
    if (live) return live;
    // Not a definite "no": clients remember a 200 or 404 for good, and the Mac will be back.
    if (probe) return json({ hams_server: false, fallback: "cloudflare" }, 503);
    return backup(request, body, env);
  },

  async scheduled(_controller, env) {
    await cleanUp(env);
  },
};
