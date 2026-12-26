import { describe, expect, it } from "vitest";
import { TALKING_WPM, typingSpeed, verdict } from "./race";

describe("typing race", () => {
  it("counts five characters as a word", () => {
    expect(typingSpeed(200, 60_000)).toBe(40);
    expect(typingSpeed(55, 30_000)).toBe(22);
    expect(typingSpeed(10, 0)).toBe(0);
  });

  it("has a line for every speed, and never says talking wins when it doesn't", () => {
    for (const wpm of [10, 30, 60, 100]) expect(verdict(wpm)).not.toBe("");
    expect(verdict(TALKING_WPM + 20)).toContain("might not need me");
  });
});
