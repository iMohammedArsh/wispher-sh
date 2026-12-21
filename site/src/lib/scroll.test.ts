import { describe, expect, it } from "vitest";
import { clean } from "./clean";
import { CLEANUP } from "./content";
import { entering, leaving, passing, pinned } from "./scroll";

describe("scroll progress", () => {
  it("runs from 0 to 1 and stays there", () => {
    expect(entering(900, 900)).toBe(0);
    expect(entering(180, 900)).toBe(1);
    expect(entering(-500, 900)).toBe(1);
    expect(pinned(0, 3000, 900)).toBe(0);
    expect(pinned(-1050, 3000, 900)).toBe(0.5);
    expect(pinned(-9000, 3000, 900)).toBe(1);
    expect(passing(900, 300, 900)).toBe(0);
    expect(passing(-300, 300, 900)).toBe(1);
    expect(leaving(0, 800)).toBe(0);
    expect(leaving(-400, 800)).toBe(0.5);
  });
});

describe("the scrolling scene", () => {
  it("keeps exactly what the clean-up writes", () => {
    const said = CLEANUP.map((c) => c.text).join(" ");
    const kept = CLEANUP.filter((c) => !c.cut).map((c) => c.text).join(" ");
    expect(clean(said)).toBe(kept);
  });
});
