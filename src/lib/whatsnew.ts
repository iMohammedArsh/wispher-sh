// What's new: shown once after Hams updates. The notes ship inside the app, so this
// needs no network and nothing leaves the Mac. Add an entry for each release (the
// release checklist asks for it); a version with no entry shows nothing.
// It is always a popup of a few short slides, never a list: keep it to what people will notice.

import type { Pose } from "../components/Buddy.svelte";

export type Release = {
  version: string;
  slides: { pose: Pose; title: string; text: string; show?: "dictionary" | "history" | "notes" | "settings" }[];
};

export const releases: Release[] = [
  {
    version: "0.6.0",
    slides: [
      { pose: "hello", title: "A cleaner Hams", text: "Home is calmer. Hide the sidebar with the button at its top, then rest your mouse on the left edge to bring it back." },
      { pose: "you", title: "Make it write your way", text: "Dictionary, Snippets and Styles now sit together under Personalise, each with what it does.", show: "dictionary" },
      { pose: "listen", title: "Hear when it listens", text: "A soft sound at the start and the end. Turn it off in Settings → General.", show: "settings" },
      { pose: "talk", title: "Cancelled by mistake?", text: "Press Undo on the pill within a few seconds and your words are written after all." },
      { pose: "party", title: "Easier to find things", text: "Search in the sidebar finds everything you've dictated. Notes and your word list are easier to read.", show: "history" },
    ],
  },
];

const KEY = "hams.seen-version";

function seen(): string | null {
  try {
    return localStorage.getItem(KEY);
  } catch {
    return null;
  }
}

/** Remember that this version's notes were handled. */
export function markSeen(version: string) {
  try {
    localStorage.setItem(KEY, version);
  } catch {
    // Private mode or blocked storage: the card may show again, which is harmless.
  }
}

/**
 * The notes to show now, or null. A first run only records the version (nothing is
 * "new" to someone who just installed Hams); an existing user sees the card once.
 */
export function notesToShow(version: string, onboardingDone: boolean): Release | null {
  const last = seen();
  if (last === version) return null;
  if (!onboardingDone) {
    markSeen(version);
    return null;
  }
  return releases.find((r) => r.version === version) ?? null;
}
