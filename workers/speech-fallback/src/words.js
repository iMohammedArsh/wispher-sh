// Hams cloud word limits: a 5-hour session and a week, like Claude's usage meters.
//
// What counts is the words Hams cloud speech writes from a person's voice, so a person who says
// 100 words sees 100 used. The amounts are set in wrangler.toml, one set per plan, and change
// with a redeploy (no app release). Only numbers are stored (`windows`): never the words.
const DAY = 24 * 3600;

/** How long each window lasts, in seconds. */
export const WINDOW_SECONDS = { "5h": 5 * 3600, week: 7 * DAY };

/** Used when wrangler.toml doesn't say, so a missing variable never means "no limit". */
const DEFAULTS = { "5h": 3000, week: 25000 };
const FIRST_DAY_5H = 500;

const segmenter = new Intl.Segmenter(undefined, { granularity: "word" });
const MAX_COUNTED = 100_000;

/** Words in a transcript. Word-like pieces, so Malayalam, Hindi and Chinese count sensibly. */
export function countWords(text) {
  if (typeof text !== "string") return 0;
  let n = 0;
  for (const part of segmenter.segment(text.slice(0, MAX_COUNTED))) if (part.isWordLike) n++;
  return n;
}

const planKey = (plan) => String(plan || "free").toUpperCase().replace(/[^A-Z0-9]/g, "_");

function amount(env, name, fallback) {
  const n = Number(env[name]);
  return Number.isFinite(n) && n >= 0 ? Math.floor(n) : fallback;
}

/**
 * What this account may use: `{ "5h", week }` in words. The plan's amounts (`FREE_WORDS_PER_5H`),
 * else the free plan's, else built-in ones. An account made today has a smaller session.
 */
export function limitsFor(env, user, now = Date.now() / 1000) {
  const prefix = planKey(user.plan);
  const limit = (kind, suffix) => {
    const free = amount(env, `FREE_WORDS_PER_${suffix}`, DEFAULTS[kind]);
    return amount(env, `${prefix}_WORDS_PER_${suffix}`, free);
  };
  const limits = { "5h": limit("5h", "5H"), week: limit("week", "WEEK") };
  if (user.createdAt > now - DAY) limits["5h"] = Math.min(limits["5h"], amount(env, "NEW_USER_WORDS_PER_5H", FIRST_DAY_5H));
  return limits;
}

/**
 * Both windows now: `{ "5h": {used, limit, resets_at}, week: {...} }`. A window that has ended
 * counts as empty, and `resets_at` (unix seconds) is null until one starts.
 */
export async function meters(env, user, now = Date.now() / 1000) {
  const { results } = await env.USAGE.prepare("SELECT kind, started_at, words FROM windows WHERE subject = ?1").bind(user.id).all();
  const limits = limitsFor(env, user, now);
  const out = {};
  for (const kind of Object.keys(WINDOW_SECONDS)) {
    const row = (results || []).find((r) => r.kind === kind);
    const live = row && row.started_at + WINDOW_SECONDS[kind] > now;
    out[kind] = {
      used: live ? row.words : 0,
      limit: limits[kind],
      resets_at: live ? row.started_at + WINDOW_SECONDS[kind] : null,
    };
  }
  return out;
}

/** The window to tell the person about when something is full: the one that takes longest to open. */
export function fullWindow(m) {
  const full = Object.entries(m).filter(([, w]) => w.used >= w.limit);
  if (!full.length) return null;
  full.sort((a, b) => (b[1].resets_at ?? 0) - (a[1].resets_at ?? 0));
  return { kind: full[0][0], ...full[0][1] };
}

/** Adds words to both windows, starting a new one where the old one has ended. */
export async function addWords(env, subject, words, now = Date.now() / 1000) {
  if (!(words > 0)) return;
  for (const [kind, length] of Object.entries(WINDOW_SECONDS)) {
    await env.USAGE.prepare(
      `INSERT INTO windows (subject, kind, started_at, words) VALUES (?1, ?2, ?3, ?4)
       ON CONFLICT(subject, kind) DO UPDATE SET
         started_at = CASE WHEN started_at + ?5 <= ?3 THEN ?3 ELSE started_at END,
         words = CASE WHEN started_at + ?5 <= ?3 THEN ?4 ELSE words + ?4 END`,
    )
      .bind(subject, kind, Math.floor(now), Math.floor(words), length)
      .run();
  }
}

/** "2 h 10 min", "45 min", "less than a minute". */
export function waitText(seconds) {
  if (!(seconds >= 60)) return "less than a minute";
  const minutes = Math.ceil(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours < 48) return rest ? `${hours} h ${rest} min` : `${hours} h`;
  const days = Math.floor(hours / 24);
  return `${days} days`;
}

/** What to tell a person whose window is full (written here, so it holds no text of theirs). */
export function fullMessage(window, now = Date.now() / 1000) {
  const which = window.kind === "week" ? "this week's" : "this session's";
  const amountText = window.limit.toLocaleString("en-US");
  return `You've used ${which} ${amountText} Hams cloud words. More in ${waitText((window.resets_at ?? now) - now)}, or download a speech model to keep going on this phone.`;
}

/** Daily: a window that has ended is of no use (a 5-hour one after 5 hours, a week one after a week). */
export async function cleanWindows(env, now = Date.now() / 1000) {
  await env.USAGE.prepare(
    "DELETE FROM windows WHERE started_at + (CASE kind WHEN '5h' THEN ?1 ELSE ?2 END) <= ?3",
  )
    .bind(WINDOW_SECONDS["5h"], WINDOW_SECONDS.week, Math.floor(now))
    .run();
}
