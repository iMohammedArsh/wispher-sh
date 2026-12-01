// Hams' local clean-up, ported from crates/hams-core/src/text/mod.rs (`text::clean` with
// fillers and voice commands on). It runs on every dictation before the optional
// AI polish. clean.test.ts holds the same cases as the Rust tests; keep them in step.

import { text as rules } from "../../../rules/rules.json";

// The words come from rules/rules.json, the same file the apps are built with.
// The patterns below are built the way crates/hams-core/src/rules.rs builds them.
const escape = (phrase: string) => phrase.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const longestFirst = (list: string[]) => [...list].sort((a, b) => b.length - a.length || a.localeCompare(b));
const anyOf = (list: string[], one = escape) => longestFirst(list).map(one).join("|");

// The last letter of a filler may repeat, so "um" also takes "ummm".
const FILLERS = new RegExp(`\\b(?:${anyOf(rules.fillers, (w) => escape(w) + "+")})\\b[,.]?\\s*`, "gi");
const SCRATCH = new RegExp(`[,.!?]?\\s*\\b(?:${anyOf(rules.scratch_that)})\\b[,.!?]?\\s*`, "i");
const NEW_PARAGRAPH = new RegExp(`\\s*\\b(?:${anyOf(rules.new_paragraph)})\\b[,.]?\\s*`, "gi");
const NEW_LINE = new RegExp(`\\s*\\b(?:${anyOf(rules.new_line)})\\b[,.]?\\s*`, "gi");

const MAX_REPEAT = 5;
const capitalizeFirst = (text: string) => (text ? text[0].toLocaleUpperCase() + text.slice(1) : "");

/** Drop everything after the last sentence end ("Send it. Tomorrow" → "Send it."). */
function dropLastSentence(text: string): string {
  const trimmed = text.trimEnd();
  const index = Math.max(...[".", "!", "?", "\n"].map((c) => trimmed.lastIndexOf(c)));
  return index < 0 ? "" : trimmed.slice(0, index + 1).trimEnd();
}

/** "Send it tomorrow. Scratch that. Send it Friday." → "Send it Friday." */
function applyScratchThat(text: string): string {
  const [first = "", ...rest] = text.split(SCRATCH);
  let result = first;
  for (const part of rest) {
    result = dropLastSentence(result);
    if (!result || /[.!?\n]$/.test(result)) {
      if (result && part) result += " ";
      result += capitalizeFirst(part);
    } else {
      result += " " + part;
    }
  }
  return result;
}

const tidySpaces = (text: string) =>
  text
    .split("\n")
    .map((line) => line.split(/\s+/).filter(Boolean).join(" "))
    .join("\n")
    .trim();

/** Spoken emoji: "fire emoji" → 🔥, ported from crates/hams-core/src/text/emoji.rs. */
const LOOKUP = new Map(rules.emoji.flatMap(({ emoji, names }) => names.map((name) => [name.toLowerCase(), emoji] as const)));
const COUNTS: Record<string, number> = { one: 1, two: 2, three: 3, four: 4, five: MAX_REPEAT };

// Longest first, so "red heart" is tried before "heart".
const NAMES = [...LOOKUP.keys()]
  .sort((a, b) => b.length - a.length || a.localeCompare(b))
  .map((name) => name.split(" ").map(escape).join("[ \\t-]+"))
  .join("|");

const PATTERN = new RegExp(
  `([,.!?])?[ \\t]*(?:\\b(one|two|three|four|five|[1-5])[ \\t-]+)?\\b(${NAMES})(?:[ \\t-]+face)?[ \\t-]+emoji(?:'s|s)?\\b([,.])?`,
  "gi",
);

function applyEmoji(text: string): string {
  let out = "";
  let last = 0;
  for (const found of text.matchAll(PATTERN)) {
    const [whole, lead, count, spoken] = found;
    const name = spoken.toLowerCase().split(/[\s-]+/).filter(Boolean).join(" ");
    const emoji = LOOKUP.get(name) ?? LOOKUP.get(name.replaceAll(" ", "-"));
    if (!emoji) continue;
    out += text.slice(last, found.index);
    last = found.index + whole.length;
    const rest = text.slice(last);
    const more = rest.replace(/^[ \t]+/, "") !== "" && !rest.startsWith("\n");
    if (lead === "!" || lead === "?" || (lead === "." && more)) out += lead;
    if (out && !/\s$/.test(out)) out += " ";
    out += emoji.repeat(count ? (COUNTS[count.toLowerCase()] ?? Math.min(Number(count), MAX_REPEAT)) : 1);
    if (/^[\p{L}\p{N}]/u.test(rest)) out += " ";
  }
  return out + text.slice(last);
}

export function clean(raw: string): string {
  let text = raw.trim();
  const first = text.match(/\p{L}/u)?.[0];
  const startedUpper = !!first && first !== first.toLocaleLowerCase();
  text = text.replace(FILLERS, "");
  text = applyScratchThat(text);
  text = text.replace(NEW_PARAGRAPH, "\n\n").replace(NEW_LINE, "\n");
  text = text.split("\n").map(capitalizeFirst).join("\n");
  text = applyEmoji(text);
  text = tidySpaces(text);
  return startedUpper ? capitalizeFirst(text) : text;
}
