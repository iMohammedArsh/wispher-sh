import { describe, expect, it } from "vitest";
import { grown, landing, type Placed } from "./snowman";

const ground = () => 200;
const at = (x: number, r: number, stack = 1, level = 0, y = 200 - r): Placed => ({ x, y, r, stack, level });

describe("a rolling snowball", () => {
  it("grows only by rolling, and slower as it gets big", () => {
    expect(grown(10, 0, 12, 40)).toBe(10);
    const first = grown(10, 100, 12, 40) - 10;
    const later = grown(30, 100, 12, 40) - 30;
    expect(first).toBeGreaterThan(later);
    expect(later).toBeGreaterThan(0);
    expect(grown(39, 10_000, 12, 40)).toBe(40);
  });
});

describe("letting a ball go", () => {
  it("sits it on a ball that can carry it", () => {
    const spot = landing([at(100, 30)], 110, 22, ground);
    expect(spot).toMatchObject({ x: 100, level: 1, stack: 1 });
    expect(spot.y).toBeLessThan(170);
  });

  it("will not balance a big ball on a small one", () => {
    const spot = landing([at(100, 16)], 104, 30, ground);
    expect(spot.level).toBe(0);
    expect(spot.x).toBeGreaterThan(116 + 20);
  });

  it("stops at three high", () => {
    const tower = [at(100, 30), at(100, 24, 1, 1, 130), at(100, 18, 1, 2, 100)];
    expect(landing(tower, 100, 12, ground).level).toBe(0);
  });

  it("rests where it is put on open snow", () => {
    expect(landing([at(100, 30)], 400, 20, ground)).toMatchObject({ x: 400, level: 0 });
  });
});
