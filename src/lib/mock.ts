// Sample data for `vite dev` in a plain browser (no Tauri). Never bundled in
// production: ipc.ts only imports this behind `import.meta.env.DEV`.
// Totals are computed from the rows, so the screens show figures that add up.
import type { Account, DictionaryEntry, HistoryItem, ModelStatus, Note, NoteOptions, Project, Status, Settings, SettingsView, Snippet, Stats, StyleInfo, Suggestion, Wrap } from "./ipc";

const DAY = 86_400_000;
const now = Date.now();
const at = (daysAgo: number, hour: number, minute = 0) => {
  // Today's rows are placed as if it were 11:00 now, so they never land in the future.
  if (daysAgo === 0) return now - ((11 * 60) - (hour * 60 + minute)) * 60_000;
  const d = new Date(now - daysAgo * DAY);
  d.setHours(hour, minute, 0, 0);
  return d.getTime();
};

const settings: Settings = {
  dictate_shortcut: "RightAlt",
  command_shortcut: "Ctrl+Shift+Space",
  paste_last_shortcut: "Meta+Alt+Shift+V",
  hands_free_shortcut: "",
  note_shortcut: "",
  double_tap_lock: true,
  sounds: true,
  microphone: null,
  language: "auto",
  languages: ["en", "ml"],
  model: "small-q5_1",
  speech: { engine: "local", remote_url: "", remote_model: "", fallback_local: true, remote_timeout_ms: 20000 },
  delivery: "paste_restore",
  remove_fillers: true,
  voice_commands: true,
  live_preview: false,
  pause_pieces: null,
  type_while_speaking: false,
  app_styles: true,
  style_overrides: { messaging: { prompt: null, polish: null } },
  app_rules: [{ app: "Linear", style: "docs" }],
  learn_from_edits: true,
  learn_style: true,
  style_study: false, style_examples: false, style_auto: false, share_usage: null,
  learn_from_fields: false,
  keep_history_days: null,
  // main.html?hams shows Hams cloud polish; ?aioff shows polish off.
  ai: { provider: location.search.includes("hams") ? "hams" : location.search.includes("aioff") ? "off" : "gemini", model: "", base_url: "", smart_skip_words: 4, timeout_ms: 6000 },
  check_updates: true,
  // main.html?onboarding shows the setup flow; ?empty shows a first run with no history.
  onboarding_done: !location.search.includes("onboarding"),
};

const rows: [number, number, number, string, string, string, string][] = [
  [0, 10, 42, "Slack", "messaging", "Pushed the overlay fix, can you pull and check it on your Intel machine", "um pushed the overlay fix uh can you pull and check it on your intel machine"],
  [0, 10, 18, "Mail", "email", "Hi Maya,\n\nThanks for the notes from Tuesday. I've moved the launch review to Thursday at 3 so the design changes can land first. I'll send the build by Wednesday evening.\n\nBest,\nSam", "hi maya new paragraph thanks for the notes from tuesday i've moved the launch review to thursday at three so the design changes can land first i'll send the build by wednesday evening new paragraph best arsh"],
  [0, 9, 55, "Cursor", "code", "rename handleSubmit to commitPrompt and keep the trailing debounce at 300 ms", "rename handle submit to commit prompt and keep the trailing debounce at 300 milliseconds"],
  [0, 9, 31, "Notion", "docs", "The live preview re-transcribes the last twenty seconds once a second. It's display only, so the pasted text still comes from a single pass over the whole recording.", "so the live preview re transcribes the last twenty seconds once a second it's display only so the pasted text still comes from a single pass over the whole recording"],
  [1, 18, 4, "Messages", "messaging", "On my way, ten minutes", "on my way ten minutes"],
  [1, 16, 47, "Linear", "docs", "Overlay sometimes appears on the wrong display when the cursor sits on the menu bar of the second monitor. Repro: two displays, cursor on the secondary menu bar, start a dictation.", "overlay sometimes appears on the wrong display when the cursor sits on the menu bar of the second monitor repro two displays cursor on the secondary menu bar start a dictation"],
  [1, 11, 12, "Slack", "messaging", "Can we move standup to 10:30 tomorrow", "can we move stand up to ten thirty tomorrow"],
  [2, 15, 20, "Mail", "email", "Hi team,\n\nThe multilingual test set is in the shared drive. Small handles mixed speech well; base drops most of the English loanwords.\n\nSam", "hi team the multilingual test set is in the shared drive small handles mixed speech well base drops most of the english loan words arsh"],
  [3, 14, 2, "Safari", "default", "best mechanical keyboard with low profile switches for mac", "best mechanical keyboard with low profile switches for mac"],
  [4, 12, 40, "WhatsApp", "messaging", "Sounds good, see you at 7", "uh sounds good see you at seven"],
];
let history: HistoryItem[] = rows.filter(() => !location.search.includes("empty")).map(([days, h, m, app, style, text, raw], i) => ({
  id: rows.length - i,
  created_at: at(days, h, m),
  text,
  raw,
  app,
  style,
  delivery: i === 6 ? "copied" : "pasted",
  duration_ms: Math.round(text.split(/\s+/).length * 400),
  words: text.split(/\s+/).length,
  pinned: i === 1,
}));

// 20 weeks of words per day, deterministic, quieter at weekends.
const activity: [string, number][] = [];
for (let d = 0; d < (location.search.includes("empty") ? 0 : 140); d++) {
  const date = new Date(now - d * DAY);
  const weekend = date.getDay() === 0 || date.getDay() === 6;
  const seed = Math.sin(d * 12.9898) * 43758.5453;
  const r = seed - Math.floor(seed);
  const words = d === 0 ? history.filter((x) => now - x.created_at < DAY && new Date(x.created_at).getDate() === date.getDate()).reduce((a, x) => a + x.words, 0)
    : r < (weekend ? 0.55 : 0.12) ? 0 : Math.round((weekend ? 80 : 260) + r * (weekend ? 220 : 1100));
  if (words > 0) activity.push([date.toLocaleDateString("en-CA"), words]);
}

function stats(): Stats {
  const total_words = activity.reduce((a, [, w]) => a + w, 0);
  const wpm = 146;
  let current = 0;
  for (let d = 0; ; d++) {
    const key = new Date(now - d * DAY).toLocaleDateString("en-CA");
    if (activity.some(([k]) => k === key)) current++;
    else if (d > 0) break;
  }
  return {
    total_words,
    total_dictations: Math.round(total_words / 38),
    words_today: activity[0]?.[0] === new Date(now).toLocaleDateString("en-CA") ? activity[0][1] : 0,
    average_wpm: wpm,
    minutes_saved: Math.round(total_words / 40 - total_words / wpm),
    current_streak: current,
    longest_streak: Math.max(current, 23),
    activity: activity.slice(0, 120),
  };
}

function weeklyWrap(): Wrap {
  const day = (back: number) => new Date(now - back * DAY).toLocaleDateString("en-CA");
  return {
    from: day(7),
    to: day(1),
    words: 3240,
    dictations: 61,
    styles: [{ name: "default", count: 31 }, { name: "messaging", count: 18 }, { name: "mine", count: 9 }, { name: "email", count: 3 }],
    languages: [
      { codes: ["en"], times: 49, words: ["meeting", "tomorrow", "deploy", "invoice", "lunch", "weekend"] },
      { codes: ["ml"], times: 12, words: ["നാളെ", "ഓഫീസ്", "ശരി"] },
    ],
  };
}

let notes: Note[] = [
  {
    id: 3,
    created_at: at(0, 8, 30),
    duration_ms: 23 * 60_000 + 14_000,
    title: "Launch review prep",
    transcript:
      "Voice 1: Okay, so the main thing for Thursday is that the overlay has to feel finished. Right now the pill jumps when the preview turns on, and that's the first thing people will notice.\n\nMaya: And the onboarding. The permissions step is confusing because macOS only asks for the microphone on first use, so the screen looks stuck. We should say that in words.\n\nVoice 3: Is pricing part of this release?\n\nVoice 1: No. We keep it free while it's local only. I'll write the release notes tonight and send the build to the testers on Wednesday.",
    summary:
      "Overview\nWhat has to be finished before Thursday's launch review.\nDecisions\n- Pricing stays out of this release; Hams stays free while it's local only\nAction items\n- Voice 1: write the release notes tonight\n- Voice 1: send the build to testers on Wednesday\n- Maya: reword the permissions step\nOpen questions\n- How should onboarding explain that macOS asks for the microphone on first use?",
    words: 98,
    project_id: 1,
    kind: "meeting",
    suggested_project: "",
    audio_sources: "mic+system",
    speakers: ["Voice 1", "Maya", "Voice 3"],
  },
  {
    id: 2,
    created_at: at(2, 17, 5),
    duration_ms: 51 * 60_000 + 40_000,
    title: "Signals and systems, lecture 9",
    transcript:
      "Today we look at the Fourier transform as the limit of the Fourier series when the period goes to infinity. The spectrum stops being a set of lines and becomes a continuous function.\n\nWe proved the convolution property: convolution in time is multiplication in frequency. That's why filtering is so much cheaper in the frequency domain for long signals.",
    summary:
      "- The Fourier transform is the limit of the Fourier series as the period goes to infinity\n- The spectrum becomes continuous instead of discrete lines\n- Convolution in time equals multiplication in frequency\n- So filtering long signals is cheaper in the frequency domain",
    words: 64,
    project_id: null,
    kind: "voice",
    suggested_project: "Signals course",
    audio_sources: "mic",
    speakers: [],
  },
  {
    id: 1,
    created_at: at(6, 21, 40),
    duration_ms: 4 * 60_000 + 2_000,
    title: "Ideas for the dictionary screen",
    transcript: "Maybe the dictionary should show where each word came from, like whether I added it or it was learned from an edit. And the suggestions should be the first thing on the screen because they need a decision.",
    summary: "",
    words: 41,
    project_id: null,
    kind: "voice",
    suggested_project: "",
    audio_sources: "mic",
    speakers: [],
  },
];

let projectRows: { id: number; name: string }[] = [{ id: 1, name: "Hams launch" }, { id: 2, name: "Hiring" }];
const projectList = (): Project[] => projectRows.map((p) => ({ ...p, notes: notes.filter((n) => n.project_id === p.id).length }));
function addProject(name: string) {
  const found = projectRows.find((p) => p.name.toLowerCase() === name.trim().toLowerCase());
  if (found) return found.id;
  const id = Date.now();
  projectRows = [...projectRows, { id, name: name.trim() }].sort((a, b) => a.name.localeCompare(b.name));
  return id;
}

// Events, so a recording can be watched in the browser.
const listeners = new Map<string, Set<(payload: unknown) => void>>();
export function mockOn(event: string, handler: (payload: unknown) => void): () => void {
  const set = listeners.get(event) ?? new Set();
  listeners.set(event, set.add(handler));
  return () => void set.delete(handler);
}
const emit = (event: string, payload?: unknown) => listeners.get(event)?.forEach((h) => h(payload));

let options: NoteOptions = { project_id: null, meeting: true, system_audio: true, voices: true };
let voicesInstalled = !location.search.includes("empty");
let recording: { started: number; timer: ReturnType<typeof setInterval> } | null = null;
const SAID = [
  "Voice 1: Okay, let's start with where the release stands.",
  "Voice 2: The build is ready for testers. I'll send it on Wednesday.",
  "Voice 1: We decided to keep pricing out of this one.",
];
const status = (phase: Status["phase"], started_at = 0): Status => ({
  phase, kind: "note", locked: true, started_at, message: null, text: null, app: null, preview: false,
  meeting: options.meeting, system_audio: options.system_audio, can_retry: false, can_undo: false,
});

function finishMockNote(save: boolean) {
  if (!recording) return;
  clearInterval(recording.timer);
  const length = Date.now() - recording.started;
  recording = null;
  if (save) {
    const labelled = options.meeting && options.voices && voicesInstalled;
    const transcript = SAID.map((line) => (labelled ? line : line.replace(/^Voice \d: /, ""))).join("\n\n");
    notes = [{
      id: Date.now(), created_at: Date.now(), duration_ms: length, title: "Release check-in", transcript,
      summary: "Decisions\n- Pricing stays out of this release\nAction items\n- Send the build to testers on Wednesday",
      words: transcript.split(/\s+/).length, project_id: options.project_id, kind: options.meeting ? "meeting" : "voice",
      suggested_project: options.project_id === null ? "Hams launch" : "", audio_sources: options.system_audio ? "mic+system" : "mic", speakers: labelled ? ["Voice 1", "Voice 2"] : [],
    }, ...notes];
  }
  emit("status", status(save ? "done" : "idle"));
  emit("data-changed");
}

function toggleMockNote(next: NoteOptions | null) {
  if (recording) return finishMockNote(true);
  options = next ?? options;
  const started = Date.now();
  let ticks = 0;
  const timer = setInterval(() => {
    ticks++;
    emit("level", 0.25 + Math.random() * 0.5);
    if (options.system_audio) emit("system-level", Math.random() * 0.6);
    if (ticks % 20 === 0) emit("note-progress", SAID.slice(0, ticks / 20).join("\n\n"));
  }, 150);
  recording = { started, timer };
  emit("status", status("recording", started));
}

let dictionary: DictionaryEntry[] = [
  { id: 1, term: "Hams", replacement: null, source: "user" },
  { id: 2, term: "Tauri", replacement: null, source: "user" },
  { id: 3, term: "whisper cpp", replacement: "whisper.cpp", source: "user" },
  { id: 4, term: "maya", replacement: "Maya", source: "learned" },
  { id: 5, term: "Svelte", replacement: null, source: "imported" },
  { id: 6, term: "cursor ai", replacement: "Cursor", source: "learned" },
];
let suggestions: Suggestion[] = [
  { id: 1, heard: "hams app", correct: "Hams app", count: 3 },
  { id: 2, heard: "mala yalam", correct: "Malayalam", count: 1 },
];
let snippets: Snippet[] = [
  { id: 1, trigger: "my email", expansion: "wuslateam@gmail.com" },
  { id: 2, trigger: "meeting link", expansion: "https://meet.google.com/kfx-hqrd-pna" },
  { id: 3, trigger: "sign off", expansion: "Thanks,\nSam" },
];

const models: ModelStatus[] = [
  { id: "base", file: "ggml-base.bin", label: "Base", size_mb: 148, multilingual: true, note: "Fastest. Good for clear English.", mobile: false, installed: false },
  { id: "small-q5_1", file: "ggml-small-q5_1.bin", label: "Small", size_mb: 181, multilingual: true, note: "Recommended. Handles Malayalam and mixed speech. As accurate as the full-size model in our tests, at 181 MB.", mobile: true, installed: !location.search.includes("empty") },
  { id: "small", file: "ggml-small.bin", label: "Small · full size", size_mb: 466, multilingual: true, note: "The same model without compression. No more accurate than Small in our tests, and a bigger download.", mobile: false, installed: false },
  { id: "large-v3-turbo-q5", file: "ggml-large-v3-turbo-q5_0.bin", label: "Large v3 Turbo", size_mb: 574, multilingual: true, note: "Most accurate. Needs Apple Silicon or a fast CPU.", mobile: false, installed: false },
];

const styles: StyleInfo[] = [
  { id: "messaging", label: "Messaging", polish: true, prompt: "Casual chat message. Keep it short and conversational, sentence case, no sign-off. Omit the final period of a single-sentence message." },
  { id: "email", label: "Email", polish: true, prompt: "Professional email tone with proper paragraphs. Do not invent a greeting or sign-off that wasn't spoken." },
  { id: "code", label: "Code & terminal", polish: false, prompt: "Developer context. Preserve code identifiers, file names, CLI commands and symbols exactly; spoken symbols like 'dash dash' or 'dot' become characters when clearly part of code. Minimal punctuation changes." },
  { id: "docs", label: "Documents", polish: true, prompt: "Well-structured document prose with complete sentences and paragraphs." },
  { id: "default", label: "Default", polish: true, prompt: "Clear, natural writing." },
  { id: "shift_log", label: "Shift log", polish: true, prompt: "Power-sector shift log and handover, with set headings." },
  { id: "inspection", label: "Inspection report", polish: true, prompt: "Power-sector inspection report, with set headings." },
  { id: "incident", label: "Incident report", polish: true, prompt: "Power-sector incident and outage report, with set headings." },
  { id: "mine", label: "My style", polish: true, prompt: "" },
];

// Hams cloud meters: main.html?cloudlow shows nearly used up, ?cloudfull a full session; otherwise about a third.
function cloudUsageView() {
  const now = Math.floor(Date.now() / 1000);
  const used = location.search.includes("cloudfull") ? 3000 : location.search.includes("cloudlow") ? 2760 : 1240;
  return {
    can_reset: location.search.includes("tester"),
    plan: "free",
    session: { used, limit: 3000, resets_at: now + 2 * 3600 + 600 },
    week: { used: 5000 + used, limit: 25000, resets_at: now + 4 * 24 * 3600 },
    fetched_at: now,
  };
}

// My style: main.html?styleready shows it ready to study, ?styled shows a learned style; otherwise it is still learning.
let mineGuide: string | null = location.search.includes("styled") ? "Writes short, relaxed messages in small letters, with few full stops. Uses contractions and the odd emoji." : null;
const mineReady = location.search.includes("styleready") || mineGuide !== null;
let writing = { work: "", chat: "" };

function myStyleView() {
  return {
    learning: true,
    agreed: mineGuide !== null,
    own_backup: false,
    auto: false,
    edited: false,
    rewrites: 0,
    kept: 0,
    added: [],
    needs_yes: false,
    offer: mineReady && mineGuide === null,
    can_study: false,
    guide: mineGuide,
    stats: { messages: mineReady ? 84 : 23, words: mineReady ? 1900 : 410, avg_words: 11, avg_sentence_words: 9, capital_start_pct: 12, final_period_pct: 8, exclaim_pct: 18, question_pct: 22, emoji_pct: 14, contraction_pct: 61, other_script_pct: 0, spoken_pct: 100, top_emoji: [], top_openers: ["hey"] },
    facts: ["Your messages are about 11 words long.", "You mostly start with a small letter.", "You rarely end with a full stop.", "You often start with \"hey\"."],
    studied_at: mineGuide ? Date.now() - 2 * DAY : null,
    new_messages: 6,
    readiness: mineReady
      ? { ready: true, days_left: 0, samples: 84, words: 1900, need_samples: 0, need_words: 0, percent: 100 }
      : { ready: false, days_left: 4, samples: 23, words: 410, need_samples: 37, need_words: 1090, percent: 41 },
  };
}

let view: SettingsView = { settings, has_api_key: true, platform: location.search.includes("windows") ? "windows" : "macos", hotkey_error: null, hotkey_mode: "active", usage_available: true };

// Permissions start ungranted on a first run (`?empty`); the Allow buttons flip them.
let access = !location.search.includes("empty");
let mic: "granted" | "denied" | "undetermined" = location.search.includes("empty") ? "undetermined" : "granted";

// main.html?signedout shows the sign-in screen; the code there is 123456.
const person: Account = {
  id: "u1",
  email: "sam@example.com",
  name: "Sam",
  plan: "free",
  prefs: { news: false },
  devices: [
    { id: "s1", platform: "macos", name: "Mac (Mac15,3)", app_version: "0.2.0", last_used_at: Math.floor(now / 1000), current: true },
    { id: "s2", platform: "android", name: "Pixel 8", app_version: "0.0.3", last_used_at: Math.floor((now - 3 * DAY) / 1000), current: false },
  ],
};
let account: Account | null = location.search.includes("signedout") ? null : person;

function mockAccount(command: string, args: Record<string, unknown>): unknown {
  switch (command) {
    case "account_status": return { account, google: true };
    case "account_email_verify":
      if (args.code !== "123456") return Promise.reject("That code is wrong or has expired.");
      return (account = { ...person, email: String(args.email) });
    case "account_google": return (account = person);
    case "account_set_name": return (account = { ...account!, name: String(args.name) });
    case "account_set_news": return (account = { ...account!, prefs: { news: Boolean(args.news) } });
    case "account_sign_out_device": return (account = { ...account!, devices: account!.devices.filter((d) => d.id !== args.id) });
    case "account_sign_out":
    case "account_delete": account = null; return;
    default: return;
  }
}

export function mockCall(command: string, args: Record<string, unknown> = {}): unknown {
  if (command.startsWith("account_")) return mockAccount(command, args);
  switch (command) {
    case "get_settings": return structuredClone(view);
    case "save_settings": view = { ...view, settings: args.settings as Settings }; return;
    case "get_status": return { phase: "idle", kind: "dictate", locked: false, started_at: 0, message: null, text: history[0]?.text ?? null, app: null, preview: false, meeting: false, system_audio: false, can_retry: false, can_undo: false };
    case "stats": return stats();
    case "weekly_wrap": return weeklyWrap();
    case "history": {
      const q = String(args.query ?? "").toLowerCase();
      const list = history.filter((h) => !q || h.text.toLowerCase().includes(q));
      return list.sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.created_at - a.created_at).slice(0, Number(args.limit ?? 300));
    }
    case "history_recent": return [...history].sort((a, b) => b.created_at - a.created_at).slice(0, Number(args.limit ?? 5));
    case "writing_samples": return writing;
    case "set_writing_samples": writing = args.samples as typeof writing; return;
    case "rewrite_pasted": {
      const text = String(args.text).replaceAll("**", "").replace(/\b(Moreover|Furthermore), /g, "").trim();
      return new Promise<string>((done) => setTimeout(() => done(args.work ? text : text.toLowerCase()), 700));
    }
    case "style_try": {
      const said = String(args.text ?? "").replace(/\b(um|uh)\b\s*/g, "").trim();
      const text = said.charAt(0).toUpperCase() + said.slice(1) + (args.style === "messaging" || args.style === "code" ? "" : ".");
      return { text, polished: args.style !== "code" };
    }
    case "history_pin": history = history.map((h) => (h.id === args.id ? { ...h, pinned: Boolean(args.pinned) } : h)); return;
    case "history_delete": history = history.filter((h) => h.id !== args.id); return;
    case "history_update": history = history.map((h) => (h.id === args.id ? { ...h, text: String(args.text) } : h)); return 0;
    case "history_clear": history = history.filter((h) => h.pinned); return;
    case "notes": {
      const q = String(args.query ?? "").toLowerCase();
      return notes.filter((n) => !q || `${n.title} ${n.transcript} ${n.summary}`.toLowerCase().includes(q));
    }
    case "note_toggle": return toggleMockNote(args.options as NoteOptions | null);
    case "dictation_cancel": return finishMockNote(false);
    case "note_options": return options;
    case "voices_status": return { installed: voicesInstalled, download_mb: 34 };
    case "download_voices": {
      voicesInstalled = true;
      return;
    }
    case "note_rename_speaker": {
      const { id, from, to } = args as { id: number; from: string; to: string };
      notes = notes.map((n) => n.id !== id ? n : {
        ...n,
        transcript: n.transcript.split("\n\n").map((p) => (p.startsWith(`${from}: `) ? `${to}: ${p.slice(from.length + 2)}` : p)).join("\n\n"),
        summary: n.summary.replaceAll(`${from}:`, `${to}:`),
        speakers: [...new Set(n.speakers.map((s) => (s === from ? to : s)))],
      });
      emit("data-changed");
      return;
    }
    case "system_audio_available": return !location.search.includes("windows");
    case "note_set_project": notes = notes.map((n) => (n.id === args.id ? { ...n, project_id: args.projectId as number | null, suggested_project: "" } : n)); return;
    case "note_summarize": notes = notes.map((n) => (n.id === args.id ? { ...n, summary: "- A fresh summary of this note", suggested_project: "" } : n)); return;
    case "projects": return projectList();
    case "project_add": return addProject(String(args.name));
    case "project_rename": projectRows = projectRows.map((p) => (p.id === args.id ? { ...p, name: String(args.name).trim() } : p)); return;
    case "project_delete": projectRows = projectRows.filter((p) => p.id !== args.id); notes = notes.map((n) => (n.project_id === args.id ? { ...n, project_id: null } : n)); return;
    case "note_rename": notes = notes.map((n) => (n.id === args.id ? { ...n, title: String(args.title) } : n)); return;
    case "note_delete": notes = notes.filter((n) => n.id !== args.id); return;
    case "dictionary": return dictionary;
    case "dictionary_delete": dictionary = dictionary.filter((d) => d.id !== args.id); return;
    case "dictionary_upsert": dictionary = [...dictionary, { id: Date.now(), term: String(args.term), replacement: (args.replacement as string) ?? null, source: "user" }]; return;
    case "suggestions": return suggestions;
    case "suggestion_resolve": suggestions = suggestions.filter((s) => s.id !== args.id); return;
    case "snippets": return snippets;
    case "snippet_delete": snippets = snippets.filter((s) => s.id !== args.id); return;
    case "snippet_upsert": snippets = [...snippets, { id: Date.now(), trigger: String(args.trigger), expansion: String(args.expansion) }]; return;
    case "list_models": return models;
    case "list_microphones": return ["MacBook Pro Microphone", "AirPods Pro"];
    case "permissions": return location.search.includes("windows")
      ? { accessibility: true, microphone: mic === "denied" ? "denied" : "unknown", hotkeys: "active", applicable: false, system_audio: false }
      : { accessibility: access, microphone: mic, hotkeys: access ? "active" : "listen_only", applicable: true, system_audio: true };
    case "request_accessibility": access = true; return true;
    case "request_microphone": mic = "granted"; return;
    case "download_model": return new Promise<void>((done) => setTimeout(() => { const m = models.find((x) => x.id === args.id); if (m) m.installed = true; done(); }, 800));
    case "cancel_model_download": return;
    case "diagnostic_report": return "Hams 0.2.0 on macos (aarch64)\nSpeech model: small (downloaded: yes)\nShortcut listener: Active";
    case "retry_hotkeys": return access ? "active" : "listen_only";
    case "styles": return styles;
    case "my_style": return myStyleView();
    case "cloud_usage": return cloudUsageView();
    case "cloud_usage_reset": return { ...cloudUsageView(), session: { used: 0, limit: 3000, resets_at: null }, week: { used: 0, limit: 25000, resets_at: null } };
    case "use_hams_for_style": return undefined;
    case "study_style": return new Promise<void>((done) => setTimeout(() => { mineGuide = "Writes short, relaxed messages in small letters, with few full stops. Uses contractions and the odd emoji."; done(); }, 900));
    case "edit_style_guide": mineGuide = String(args.text).trim() || null; return;
    case "forget_style": mineGuide = null; return;
    case "recent_apps": return ["Slack", "Mail", "Cursor", "Notion", "Linear", "Messages", "Safari"];
    case "default_ai_model": return "gemini-3.1-flash-lite";
    case "speech_status": return { has_token: false, fallback_note: null };
    case "set_speech_token": return;
    case "test_speech_server": return new Promise((done, fail) => setTimeout(() => (String(args.url).startsWith("https://") ? done({ millis: 412, endpoint: `${args.url}/v1/audio/transcriptions` }) : fail("Use https:// unless the server is on this computer or your own network.")), 600));
    case "ollama_models": return ["llama3.2:latest", "qwen2.5:7b"];
    case "autostart_enabled": return true;
    // main.html?whatsnew shows the tour someone sees after updating.
    case "app_version": return location.search.includes("whatsnew") ? "0.6.0" : "0.2.0";
    case "rules_version": return 2026120100;
    case "update_check": return { version: "0.3.0", current_version: "0.2.0", notes: "Rewrite past dictations in another style." };
    case "history_restyle": {
      const item = history.find((h) => h.id === args.id);
      const text = String(args.style) === "messaging" ? (item?.text ?? "").replace(/\.$/, "") : (item?.text ?? "");
      history = history.map((h) => (h.id === args.id ? { ...h, text, style: String(args.style) } : h));
      return { text, polished: true };
    }
    default: return;
  }
}
