// Free always-on backup for the Hams speech server.
//
// stt.wusla.co normally reaches the Hams server on the Mac through a Cloudflare tunnel; the
// Worker sits in front. While the Mac answers, requests pass straight through, so the
// server's own token check and quiet-speech engine do the work. When the tunnel is down
// (Mac off or asleep) the Worker checks the same token and transcribes with Cloudflare's
// Whisper instead, so the apps keep one address and need no change.
//
// What the backup lacks: the Hams engine's noise gate and voice-band trim. It only lifts
// quiet audio (audio.js). Recordings go to Cloudflare while the backup is in use.
import { boost, toBase64 } from "./audio.js";

const MODEL = "@cf/openai/whisper-large-v3-turbo";
const MAX_UPLOAD = 25 * 1024 * 1024;
const MAX_BACKUP_AUDIO = 8 * 1024 * 1024; // about four minutes of 16 kHz speech
const DOWN = new Set([502, 503, 504, 520, 521, 522, 523, 524, 525, 526, 527, 530]);

const json = (body, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", "cache-control": "no-store" } });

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

/** Sends the request to the Mac. null when the Mac can't be reached. */
async function origin(request, body) {
  try {
    const response = await fetch(request.url, { method: request.method, headers: request.headers, body, redirect: "manual" });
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

  const { buffer, gainDb } = boost(await file.arrayBuffer());
  const input = { audio: toBase64(buffer) };
  const language = String(form.get("language") || "").trim();
  if (language && language !== "auto") input.language = language;
  const prompt = String(form.get("prompt") || "").trim();
  if (prompt) input.initial_prompt = prompt;

  try {
    const result = await env.AI.run(MODEL, input);
    return json({ text: String(result?.text ?? "").trim(), hams: { fallback: "cloudflare", model: MODEL, gain_db: gainDb } });
  } catch (error) {
    // 503 so the apps treat it as "server unavailable" and use the model on the device.
    return json({ error: { message: `The backup engine failed (${error?.message || "unknown"}). The free daily allowance may be used up.` } }, 503);
  }
}

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname;

    if (request.method === "GET" && path === "/v1/hams") {
      const live = await origin(request, undefined);
      // Not a definite "no": clients remember a 200 or 404 for good, and the Mac will be back.
      return live ?? json({ hams_server: false, fallback: "cloudflare" }, 503);
    }

    if (request.method === "POST" && /\/audio\/transcriptions$/.test(path)) {
      if (Number(request.headers.get("content-length") || 0) > MAX_UPLOAD) return json({ error: { message: "Upload too large." } }, 413);
      const body = await request.arrayBuffer();
      if (body.byteLength > MAX_UPLOAD) return json({ error: { message: "Upload too large." } }, 413);
      return (await origin(request, body)) ?? backup(request, body, env);
    }

    return fetch(request);
  },
};
