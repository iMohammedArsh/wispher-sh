import { describe, expect, it } from "vitest";
import { languageLabel, styleRows, timesLabel, weekRange } from "./wrap";

describe("weekly wrap words", () => {
  it("names languages, joining those the letters can't tell apart", () => {
    expect(languageLabel(["ml"])).toBe("Malayalam");
    expect(languageLabel(["en", "ms"])).toBe("English or Malay");
  });

  it("says how often in plain words", () => {
    expect(timesLabel(0)).toBe("Not used");
    expect(timesLabel(1)).toBe("Once");
    expect(timesLabel(12)).toBe("12 times");
  });

  it("puts My style first, even when it wasn't used", () => {
    expect(styleRows([{ name: "email", count: 4 }])).toEqual([{ name: "mine", count: 0 }, { name: "email", count: 4 }]);
    expect(styleRows([{ name: "email", count: 4 }, { name: "mine", count: 2 }])[0]).toEqual({ name: "mine", count: 2 });
  });

  it("writes the week it covers", () => {
    expect(weekRange("2026-12-19", "2026-12-25", "en-GB")).toMatch(/19.+25 Dec/);
  });
});
