// The two first-time pop-ups about My style: what it is, and "your style is ready".
// Each is shown once. What has been seen is remembered on this computer.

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

/** Which pop-up to show now, if any. The intro always comes before the "ready" one. */
export function nextPopup(s: PopupState): "intro" | "ready" | null {
  if (!s.inApp || s.busy) return null;
  if (!s.introSeen) return "intro";
  if (s.offer && s.learning && !s.readySeen) return "ready";
  return null;
}
