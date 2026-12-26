// The rules of the night sky (NightSky.svelte): what the scroll shows, and how a wish is written.

import { clean } from "./clean";

/** How far down the night's scroll midnight strikes. */
export const MIDNIGHT = 0.55;

/** The number to show at `p` (0 to 1) of the way through: 5 down to 1, then 0 for midnight. */
export const countAt = (p: number) => (p >= MIDNIGHT ? 0 : 5 - Math.floor((Math.max(0, p) / MIDNIGHT) * 5));

/** A wish as Hams would write it: ums gone, "I" and the first letter capital, a full stop. */
export function wish(said: string) {
  let text = clean(said).replace(/\bi\b/g, "I").replace(/\s+/g, " ");
  if (!text) return "";
  text = text[0].toLocaleUpperCase() + text.slice(1);
  return /[.!?…\p{Extended_Pictographic}️]$/u.test(text) ? text : `${text}.`;
}

/** Breaks `text` between words into lines of at most `most` letters, where the words allow it. */
export function wrap(text: string, most: number) {
  const lines: string[] = [];
  for (const word of text.split(" ")) {
    const line = lines.at(-1);
    if (line !== undefined && line.length + word.length < most) lines[lines.length - 1] = `${line} ${word}`;
    else lines.push(word);
  }
  return lines;
}
