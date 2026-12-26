import { describe, expect, it } from "vitest";
import boot from "../../public/boot.js?raw";

// boot.js is a plain script that runs before the first paint, so it is tested as it ships.

function dressed(date: Date, search = "") {
  const classes = new Set<string>();
  const document = { documentElement: { classList: { add: (c: string) => classes.add(c) } } };
  const FakeDate = function () {
    return date;
  };
  new Function("document", "location", "matchMedia", "Date", boot)(document, { search }, () => ({ matches: false }), FakeDate);
  return classes.has("newyear");
}

describe("the New Year fireworks", () => {
  it("are on from New Year's Eve to 10 January", () => {
    expect(dressed(new Date(2026, 11, 31, 0, 0))).toBe(true);
    expect(dressed(new Date(2026, 11, 31))).toBe(true);
    expect(dressed(new Date(2027, 0, 10, 23, 59))).toBe(true);
  });

  it("are off the rest of the year", () => {
    expect(dressed(new Date(2026, 11, 30, 23, 59))).toBe(false);
    expect(dressed(new Date(2027, 0, 11))).toBe(false);
  });

  it("can be forced either way from the address", () => {
    expect(dressed(new Date(2027, 5, 1), "?newyear")).toBe(true);
    expect(dressed(new Date(2027, 5, 1), "?a=1&newyear=1")).toBe(true);
    expect(dressed(new Date(2026, 11, 31), "?newyear=0")).toBe(false);
    expect(dressed(new Date(2027, 5, 1), "?newyears")).toBe(false);
  });
});
