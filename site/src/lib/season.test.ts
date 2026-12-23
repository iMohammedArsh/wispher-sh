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
  return classes.has("xmas");
}

describe("the Christmas dress", () => {
  it("is on from 1 December to 6 January", () => {
    expect(dressed(new Date(2026, 11, 1))).toBe(true);
    expect(dressed(new Date(2026, 11, 31))).toBe(true);
    expect(dressed(new Date(2027, 0, 6, 23, 59))).toBe(true);
  });

  it("is off the rest of the year", () => {
    expect(dressed(new Date(2026, 10, 30))).toBe(false);
    expect(dressed(new Date(2027, 0, 7))).toBe(false);
  });

  it("can be forced either way from the address", () => {
    expect(dressed(new Date(2027, 5, 1), "?xmas")).toBe(true);
    expect(dressed(new Date(2027, 5, 1), "?a=1&xmas=1")).toBe(true);
    expect(dressed(new Date(2026, 11, 25), "?xmas=0")).toBe(false);
    expect(dressed(new Date(2027, 5, 1), "?xmassy")).toBe(false);
  });
});
