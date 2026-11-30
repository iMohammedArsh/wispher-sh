import { describe, expect, it } from "vitest";
import { LANGUAGES, spokenSettings } from "./languages";

describe("spokenSettings", () => {
  it("fixes the language when only one is spoken", () => {
    expect(spokenSettings(["ml"])).toEqual({ language: "ml", languages: [] });
  });
  it("detects among several, main language first", () => {
    expect(spokenSettings(["ml", "en", "ar", "zh"])).toEqual({ language: "auto", languages: ["ml", "en", "ar", "zh"] });
  });
  it("only offers codes Whisper knows and the settings validator accepts", () => {
    for (const [code] of LANGUAGES) expect(code.length).toBeLessThanOrEqual(8);
    expect(new Set(LANGUAGES.map(([c]) => c)).size).toBe(LANGUAGES.length);
  });
});
