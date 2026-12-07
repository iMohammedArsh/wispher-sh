// What's new: shown once after Hams updates. The notes ship inside the app, so this
// needs no network and nothing leaves the Mac. Add an entry for each release (the
// release checklist asks for it); a version with no entry shows nothing.

export type Release = { version: string; items: string[] };

export const releases: Release[] = [
  {
    version: "0.5.0",
    items: [
      "Your data is yours: choose how long history is kept, export it, or delete everything from Settings → Your data.",
      "Clearer messages when something goes wrong, with what to do next.",
      "Settings → Health → Report a problem: writes an email with a short report you can read first. Nothing is sent for you.",
      "Safer pasting: password boxes are skipped, and your clipboard is put back.",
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
