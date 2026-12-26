import { describe, expect, it } from "vitest";
import { INTRO_AFTER, showIntroCard, showReady, type PopupState } from "./stylepopups";

const card = { learning: true, dictations: INTRO_AFTER, introSeen: false };
const ready: PopupState = { inApp: true, busy: false, learning: true, offer: true, introSeen: true, readySeen: false };

describe("showIntroCard", () => {
  it("waits for enough dictations, and shows until answered", () => {
    expect(showIntroCard({ ...card, dictations: INTRO_AFTER - 1 })).toBe(false);
    expect(showIntroCard(card)).toBe(true);
    expect(showIntroCard({ ...card, introSeen: true })).toBe(false);
  });

  it("is not shown to someone who turned learning off", () => {
    expect(showIntroCard({ ...card, learning: false })).toBe(false);
  });
});

describe("showReady", () => {
  it("offers the style once it is ready, but never before the card was answered", () => {
    expect(showReady(ready)).toBe(true);
    expect(showReady({ ...ready, offer: false })).toBe(false);
    expect(showReady({ ...ready, introSeen: false })).toBe(false);
    expect(showReady({ ...ready, readySeen: true })).toBe(false);
  });

  it("waits until the person is in the app and nothing else is going on", () => {
    expect(showReady({ ...ready, inApp: false })).toBe(false);
    expect(showReady({ ...ready, busy: true })).toBe(false);
  });

  it("does not offer it to someone who turned learning off", () => {
    expect(showReady({ ...ready, learning: false })).toBe(false);
  });
});
