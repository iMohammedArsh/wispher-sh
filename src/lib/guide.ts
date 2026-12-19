// "Learn Hams": a short list of things to try once setup is done. Every lesson ticks
// itself when the person has really done it, judged only from what is already on this
// computer (dictation history, the dictionary and one local flag). Nothing here is sent
// anywhere or logged. The Android app has the same five lessons (ui/GuideLogic.kt).

export type LessonId = "talk" | "handsfree" | "say" | "anywhere" | "teach";

/** What the device already knows about what the person has done. */
export type Evidence = {
  /** Dictations in history (any number counts). */
  dictations: number;
  /** A hands-free (locked) recording has been seen on this computer. */
  handsFreeUsed: boolean;
  /** The written text of recent dictations. */
  texts: string[];
  /** The app each recent dictation went into ("" when unknown). */
  apps: string[];
  dictionaryCount: number;
  /** Double-tap for hands-free is switched on. Without it the hands-free lesson is left out. */
  doubleTapLock: boolean;
};

export type Lesson = {
  id: LessonId;
  title: string;
  how: string;
  done: boolean;
  /** Where the button goes, when there is one. */
  go?: { label: string; route: "dictionary" };
};

export type Guide = { lessons: Lesson[]; done: number; total: number; finished: boolean };

const EMOJI = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}]/u;

/** A line break or an emoji in what Hams wrote: the person used a spoken command. */
export function usedSpokenCommand(texts: string[]): boolean {
  return texts.some((t) => t.includes("\n") || EMOJI.test(t));
}

/** Dictated into some other app than Hams itself. */
export function usedOtherApp(apps: string[]): boolean {
  return apps.some((a) => a.trim() !== "" && a.trim().toLowerCase() !== "hams");
}

/** `key` is the shortcut as it should be shown ("Right ⌥"). */
export function guideProgress(e: Evidence, key: string): Guide {
  const lessons: Lesson[] = [
    { id: "talk", title: "Talk and let go", how: `Hold ${key} in any app, say a sentence, let go.`, done: e.dictations > 0 },
  ];
  if (e.doubleTapLock) {
    lessons.push({
      id: "handsfree",
      title: "Go hands-free",
      how: `Press ${key} twice quickly, talk as long as you like, then press it once to finish.`,
      done: e.handsFreeUsed,
    });
  }
  lessons.push(
    {
      id: "say",
      title: "Say punctuation and emoji",
      how: "Say “new line”, “question mark” or “fire emoji” in the middle of a sentence.",
      done: usedSpokenCommand(e.texts),
    },
    {
      id: "anywhere",
      title: "Use it in another app",
      how: "Click into Mail, Slack or Notes and dictate there. Hams writes where your cursor is.",
      done: usedOtherApp(e.apps),
    },
    {
      id: "teach",
      title: "Teach it a name",
      how: "Add a name or a word Hams gets wrong, so it is right every time.",
      done: e.dictionaryCount > 0,
      go: { label: "Open Dictionary", route: "dictionary" },
    },
  );
  const done = lessons.filter((l) => l.done).length;
  return { lessons, done, total: lessons.length, finished: done === lessons.length };
}

// ---- what is remembered on this computer -------------------------------------------

const HANDS_FREE = "hams.guide.hands-free";
const HIDDEN = "hams.guide.hidden";

function read(key: string): boolean {
  try {
    return localStorage.getItem(key) === "1";
  } catch {
    return false;
  }
}

function write(key: string, on: boolean) {
  try {
    if (on) localStorage.setItem(key, "1");
    else localStorage.removeItem(key);
  } catch {
    // Private window: the guide just forgets this next time.
  }
}

export const handsFreeSeen = () => read(HANDS_FREE);
export const markHandsFreeSeen = () => write(HANDS_FREE, true);
export const guideHidden = () => read(HIDDEN);
export const setGuideHidden = (hidden: boolean) => write(HIDDEN, hidden);
