import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createReveal } from "./reveal";

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

function setup(animate = true) {
  const seen: string[] = [];
  const reveal = createReveal((t) => seen.push(t), animate);
  return { seen, reveal };
}

describe("reveal", () => {
  it("shows a sentence one word at a time", () => {
    const { seen, reveal } = setup();
    reveal.set("send me the report");
    expect(seen).toEqual([]);
    vi.advanceTimersByTime(500);
    expect(seen).toEqual(["send ", "send me ", "send me the ", "send me the report"]);
  });

  it("goes on from what is shown when the engine adds more", () => {
    const { seen, reveal } = setup();
    reveal.set("hello there");
    vi.advanceTimersByTime(500);
    reveal.set("hello there and welcome");
    vi.advanceTimersByTime(500);
    expect(seen.at(-1)).toBe("hello there and welcome");
    expect(seen.filter((t) => t === "hello ")).toHaveLength(1);
  });

  it("swaps a rewrite in place at once and goes on typing after it", () => {
    const { seen, reveal } = setup();
    reveal.set("meet me at noon");
    vi.advanceTimersByTime(500);
    reveal.set("Meet me at none, today");
    // The same four words, replaced in one step: nothing is deleted and typed again.
    expect(seen.at(-1)).toBe("Meet me at none, ");
    vi.advanceTimersByTime(500);
    expect(seen.at(-1)).toBe("Meet me at none, today");
  });

  it("says when words already shown were replaced", () => {
    const flags: (boolean | undefined)[] = [];
    const reveal = createReveal((_t, rewrote) => flags.push(rewrote), true);
    reveal.set("one two");
    vi.advanceTimersByTime(500);
    reveal.set("One, two.");
    expect(flags.at(-1)).toBe(true);
    expect(flags.slice(0, -1).every((f) => f === false)).toBe(true);
  });

  it("keeps the words that are being said untouched while earlier ones are rewritten", () => {
    const { seen, reveal } = setup();
    reveal.set("so i think we should go");
    vi.advanceTimersByTime(500);
    // The first sentence comes back polished, and two more words were said meanwhile.
    reveal.set("So, I think we should go to the park now");
    expect(seen.at(-1)).toBe("So, I think we should go ");
    vi.advanceTimersByTime(500);
    expect(seen.at(-1)).toBe("So, I think we should go to the park now");
  });

  it("catches up quickly when a lot of text arrives at once", () => {
    const { seen, reveal } = setup();
    reveal.set(Array.from({ length: 200 }, (_, i) => `w${i}`).join(" "));
    vi.advanceTimersByTime(1400);
    expect(seen.at(-1)?.endsWith("w199")).toBe(true);
  });

  it("clears at once and stops showing the old text", () => {
    const { seen, reveal } = setup();
    reveal.set("one two three");
    vi.advanceTimersByTime(40);
    reveal.clear();
    vi.advanceTimersByTime(500);
    expect(seen.at(-1)).toBe("");
    expect(seen.filter((t) => t.includes("three"))).toEqual([]);
  });

  it("shows everything immediately when animation is off", () => {
    const { seen, reveal } = setup(false);
    reveal.set("all of it at once");
    expect(seen).toEqual(["all of it at once"]);
  });
});
