import { describe, expect, it } from "vitest";
import { guideProgress, usedOtherApp, usedSpokenCommand, type Evidence } from "./guide";

const none: Evidence = { dictations: 0, handsFreeUsed: false, texts: [], apps: [], dictionaryCount: 0, doubleTapLock: true };
const ids = (e: Evidence) => guideProgress(e, "Right ⌥").lessons.filter((l) => l.done).map((l) => l.id);

describe("guideProgress", () => {
  it("starts with nothing ticked", () => {
    const g = guideProgress(none, "Right ⌥");
    expect(g.done).toBe(0);
    expect(g.total).toBe(5);
    expect(g.finished).toBe(false);
  });

  it("ticks talk after any dictation", () => {
    expect(ids({ ...none, dictations: 1 })).toEqual(["talk"]);
  });

  it("ticks hands-free only once a locked recording was seen", () => {
    expect(ids({ ...none, handsFreeUsed: true })).toEqual(["handsfree"]);
  });

  it("leaves the hands-free lesson out when double-tap is off", () => {
    const g = guideProgress({ ...none, doubleTapLock: false }, "Right ⌥");
    expect(g.total).toBe(4);
    expect(g.lessons.map((l) => l.id)).not.toContain("handsfree");
  });

  it("ticks teach when the dictionary has an entry", () => {
    expect(ids({ ...none, dictionaryCount: 2 })).toEqual(["teach"]);
  });

  it("puts the shortcut into the wording", () => {
    expect(guideProgress(none, "Right ⌥").lessons[0].how).toContain("Right ⌥");
  });

  it("is finished when every lesson is done", () => {
    const all: Evidence = { dictations: 9, handsFreeUsed: true, texts: ["Hi\nthere"], apps: ["Mail"], dictionaryCount: 1, doubleTapLock: true };
    const g = guideProgress(all, "Right ⌥");
    expect(g.finished).toBe(true);
    expect(g.done).toBe(5);
  });

  it("finishes at four when double-tap is off", () => {
    const all: Evidence = { dictations: 9, handsFreeUsed: false, texts: ["🔥"], apps: ["Mail"], dictionaryCount: 1, doubleTapLock: false };
    expect(guideProgress(all, "Right ⌥").finished).toBe(true);
  });
});

describe("usedSpokenCommand", () => {
  it("sees a line break or an emoji", () => {
    expect(usedSpokenCommand(["First line\nSecond line"])).toBe(true);
    expect(usedSpokenCommand(["Ship it 🔥"])).toBe(true);
    expect(usedSpokenCommand(["Ship it ✅"])).toBe(true);
  });

  it("ignores plain text, symbols that are not emoji and digits", () => {
    expect(usedSpokenCommand(["Just a sentence, with 123 and © 2026™."])).toBe(false);
    expect(usedSpokenCommand([])).toBe(false);
  });
});

describe("usedOtherApp", () => {
  it("counts any app but Hams itself and blanks", () => {
    expect(usedOtherApp(["Slack"])).toBe(true);
    expect(usedOtherApp(["Hams", " ", ""])).toBe(false);
    expect(usedOtherApp(["hams", "Notes"])).toBe(true);
  });
});
