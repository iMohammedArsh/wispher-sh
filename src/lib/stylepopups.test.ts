import { describe, expect, it } from "vitest";
import { nextPopup, type PopupState } from "./stylepopups";

const base: PopupState = { inApp: true, busy: false, learning: true, offer: false, introSeen: false, readySeen: false };

describe("nextPopup", () => {
  it("explains My style first, once", () => {
    expect(nextPopup(base)).toBe("intro");
    expect(nextPopup({ ...base, introSeen: true })).toBe(null);
  });

  it("waits until the person is in the app and nothing else is going on", () => {
    expect(nextPopup({ ...base, inApp: false })).toBe(null);
    expect(nextPopup({ ...base, busy: true })).toBe(null);
  });

  it("offers the style once it is ready, but never before the intro", () => {
    expect(nextPopup({ ...base, offer: true })).toBe("intro");
    expect(nextPopup({ ...base, offer: true, introSeen: true })).toBe("ready");
    expect(nextPopup({ ...base, offer: true, introSeen: true, readySeen: true })).toBe(null);
  });

  it("does not offer it to someone who turned learning off", () => {
    expect(nextPopup({ ...base, offer: true, introSeen: true, learning: false })).toBe(null);
  });
});
