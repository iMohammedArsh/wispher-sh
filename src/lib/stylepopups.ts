// My style's two first-time notices: a card on Home saying what it is, and a pop-up saying
// "your style is ready". Each is shown once. What has been seen is remembered on this computer.

const INTRO = "hams.style.intro";
const READY = "hams.style.ready";

function read(key: string): boolean {
  try {
    return localStorage.getItem(key) === "1";
  } catch {
    return false;
  }
}

function write(key: string) {
  try {
    localStorage.setItem(key, "1");
  } catch {
    // Private window: it just comes back next time.
  }
}

export const introSeen = () => read(INTRO);
export const markIntroSeen = () => write(INTRO);
export const readySeen = () => read(READY);
export const markReadySeen = () => write(READY);

/** The card waits this long: on the first day it got in the way of the first dictation. */
export const INTRO_AFTER = 20;

export function showIntroCard(s: { learning: boolean; dictations: number; introSeen: boolean }): boolean {
  return s.learning && !s.introSeen && s.dictations >= INTRO_AFTER;
}

export type PopupState = {
  /** The person is in the app proper: signed in, past onboarding. */
  inApp: boolean;
  /** Something else is on screen that must be left alone first (an update being installed). */
  busy: boolean;
  learning: boolean;
  /** `StyleView.offer`: the style could be made now and they haven't answered yet. */
  offer: boolean;
  introSeen: boolean;
  readySeen: boolean;
};

/** Whether to show the "ready" pop-up now. Never before the person has answered the card. */
export function showReady(s: PopupState): boolean {
  return s.inApp && !s.busy && s.introSeen && s.offer && s.learning && !s.readySeen;
}
