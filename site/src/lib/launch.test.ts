import { describe, expect, it } from "vitest";
import { LAUNCH_BANNER_HOURS, PRODUCT_HUNT_FROM } from "./content";
import { duration, launchState } from "./launch";

const HOUR = 3_600_000;

describe("launch day", () => {
  it("writes short durations", () => {
    expect(duration(1)).toBe("1 min");
    expect(duration(45 * 60_000)).toBe("45 min");
    expect(duration(2 * HOUR)).toBe("2 h");
    expect(duration(2 * HOUR + 20 * 60_000)).toBe("2 h 20 min");
  });

  it("counts down only inside the last day", () => {
    expect(launchState(PRODUCT_HUNT_FROM - 25 * HOUR)).toEqual({ phase: "soon" });
    expect(launchState(PRODUCT_HUNT_FROM - 3 * HOUR)).toEqual({ phase: "soon", left: "3 h" });
  });

  it("is live for the day, then goes quiet, then leaves", () => {
    expect(launchState(PRODUCT_HUNT_FROM)).toEqual({ phase: "live", left: "23 h 59 min" });
    expect(launchState(PRODUCT_HUNT_FROM + 25 * HOUR)).toEqual({ phase: "live" });
    expect(launchState(PRODUCT_HUNT_FROM + (LAUNCH_BANNER_HOURS + 1) * HOUR)).toEqual({ phase: "none" });
  });
});
