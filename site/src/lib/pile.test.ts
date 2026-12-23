import { describe, expect, it } from "vitest";
import { brush, deposit, lieOn, makePile } from "./pile";

const half = () => 0.5;
const at = (x: number) => Math.round(x / 4);

describe("snow on a panel", () => {
  it("thins to nothing at both ends and never passes its depth", () => {
    const pile = makePile(400, 24, 4, half);
    expect(pile.h[0]).toBe(0);
    expect(pile.h[pile.h.length - 1]).toBe(0);
    for (let n = 0; n < 200; n++) deposit(pile, 200, 5);
    expect(pile.h[at(200)]).toBe(24);
    expect(pile.h.every((h, i) => h <= pile.max[i])).toBe(true);
  });

  it("is brushed away only where the pointer went", () => {
    const pile = makePile(400, 24, 4, half);
    const [middle, far] = [pile.h[at(200)], pile.h[at(320)]];
    expect(brush(pile, 200, 24)).toBeGreaterThan(0);
    expect(pile.h[at(200)]).toBeLessThan(middle * 0.4);
    expect(pile.h[at(320)]).toBe(far);
    expect(pile.h.every((h) => h >= 0)).toBe(true);
  });

  it("ignores a pointer beyond the panel", () => {
    const pile = makePile(400, 24, 4, half);
    expect(brush(pile, -300)).toBe(0);
    expect(brush(pile, 900)).toBe(0);
  });
});

describe("snow on letters", () => {
  const flat = (y: number, n: number) => Array<number>(n).fill(y);

  it("lies on every ledge and leaves the gaps bare", () => {
    const pile = lieOn([...flat(10, 20), null, null, ...flat(60, 20)], 12);
    expect(pile.max[10]).toBeGreaterThan(8);
    expect(pile.max[20]).toBe(0);
    expect(pile.max[32]).toBeGreaterThan(8);
  });

  it("thins at the end of a ledge and on a slope", () => {
    const pile = lieOn([...flat(10, 20), ...Array.from({ length: 20 }, (_, i) => 10 + i * 8)], 12);
    expect(pile.max[0]).toBeLessThan(pile.max[10]);
    expect(pile.max[30]).toBeLessThan(pile.max[10] / 2);
  });
});
