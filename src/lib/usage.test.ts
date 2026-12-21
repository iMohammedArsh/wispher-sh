import { describe, expect, it } from "vitest";
import { amount, count, isFull, isHot, isLow, left, percent, resets, started, wait } from "./usage";

describe("the Hams cloud meters in words", () => {
  const session = { used: 1240, limit: 3000, resets_at: 1_800_007_800 };

  it("counts and shares", () => {
    expect(count(1240)).toBe("1,240");
    expect(percent(session)).toBe(41);
    expect(left(session)).toBe(1760);
    expect(amount(session)).toBe("1,240 of 3,000 words");
    expect(percent({ used: 5, limit: 0 })).toBe(100);
    expect(percent({ used: 4000, limit: 3000 })).toBe(100);
  });

  it("knows low, hot and full", () => {
    expect(isLow({ used: 2760, limit: 3000, resets_at: 1 })).toBe(true);
    expect(isLow(session)).toBe(false);
    expect(isFull({ used: 3000, limit: 3000, resets_at: 1 })).toBe(true);
    expect(isLow({ used: 3000, limit: 3000, resets_at: 1 })).toBe(false);
    expect(isHot({ used: 2400, limit: 3000, resets_at: 1 })).toBe(true);
    expect(isHot(session)).toBe(false);
  });

  it("says waits the way a person does", () => {
    expect(wait(10)).toBe("less than a minute");
    expect(wait(45 * 60)).toBe("45 min");
    expect(wait(2 * 3600 + 600)).toBe("2 h 10 min");
    expect(wait(3 * 3600)).toBe("3 h");
    expect(wait(5 * 24 * 3600)).toBe("5 days");
  });

  it("says when it ends, or that it hasn't started", () => {
    const now = 1_800_000_000;
    expect(resets(session, now)).toBe("Resets in 2 h 10 min");
    expect(resets({ used: 0, limit: 25000, resets_at: null }, now)).toBe("Starts when you next use Hams cloud");
    expect(started({ used: 0, limit: 1, resets_at: null })).toBe(false);
    expect(resets({ used: 3000, limit: 3000, resets_at: now + 45 * 60 }, now)).toBe("Full · more in 45 min");
  });
});
