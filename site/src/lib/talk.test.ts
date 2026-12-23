import { describe, expect, it } from "vitest";
import { CHAT, LINES } from "./talk";

const plain = (text: string) => text.toLowerCase().replace(/[^a-z ]/g, "");

describe("what the snowmen say", () => {
  it("Hams writes exactly the words that were not taken out", () => {
    for (const { heard, written } of [...LINES, ...CHAT.filter((turn) => !turn.typed).map((turn) => turn.line)]) {
      expect(plain(written)).toBe(plain(heard.filter((w) => !w.cut).map((w) => w.text).join(" ")));
      expect(heard.some((w) => w.cut)).toBe(true);
    }
  });

  it("leaves what is typed without Hams as messy as it was", () => {
    const typed = CHAT.filter((turn) => turn.typed);
    expect(typed.length).toBeGreaterThan(0);
    for (const { line, who } of typed) {
      expect(who).toBe(1);
      expect(line.written).toBe(line.heard.map((w) => w.text).join(" "));
      expect(line.heard.some((w) => w.cut)).toBe(false);
    }
  });
});
