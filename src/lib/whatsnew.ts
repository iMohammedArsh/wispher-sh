// What's new: shown once after Hams updates. The notes ship inside the app, so this
// needs no network and nothing leaves the Mac. Add an entry for each release (the
// release checklist asks for it); a version with no entry shows nothing.

export type Release = { version: string; items: string[] };

export const releases: Release[] = [
  {
    version: "0.5.0",
    items: [
      "Meeting notes: record a long conversation and keep it as a note with its transcript, grouped in projects. On macOS 14.2 or later it can also capture the other side of a call.",
      "Your words show up in the overlay while you speak, and finished sentences are tidied in place if AI polish is on.",
      "AI polish without an API key: choose Hams cloud in Settings → AI and your dictations are tidied on our server. It is off until you pick it, and your own provider still works as before.",
      "My style: Hams learns how you write from your dictations, and from what you type on the Android keyboard, then writes the way you do instead of in generic English. It is on by default, kept on your device, and you can turn it off or forget it in Styles. Hams only shows a few of your messages to your AI, with your say-so, to write a short description of your style.",
      "Hams cloud now shows how many words you have left: a 5-hour session and a week, the same on your phone and your Mac. See it in Settings, under Speech and AI polish, whenever you use Hams cloud.",
      "Say “fire emoji” and get 🔥. Over a hundred emoji can be dictated by name.",
      "New installs start with the Right ⌥ key: hold it, talk, let go. Your current shortcut stays as it is, and you can change it in Settings.",
      "If speech can’t be turned into text, Hams stops and says so instead of pasting half of it. Malayalam is never written in the wrong script.",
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
