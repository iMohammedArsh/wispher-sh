import { describe, expect, it } from "vitest";
import { countdown, EVERY, joke, newYear, scrolled } from "./fireworks";

describe("scrolling", () => {
  it("lights a rocket for every stretch scrolled, either way", () => {
    const first = scrolled(0, EVERY - 1);
    expect(first.rockets).toBe(0);
    expect(scrolled(first.saved, -1)).toEqual({ rockets: 1, saved: 0 });
  });

  it("never lights more than three at once", () => {
    expect(scrolled(0, EVERY * 20).rockets).toBe(3);
  });
});

describe("the countdown", () => {
  it("counts to the coming year", () => {
    expect(countdown(new Date(2026, 11, 26, 12, 0, 0))).toBe("2027 in 5d 12h 00m 00s");
    expect(countdown(new Date(2026, 11, 31, 23, 59, 59))).toBe("2027 in 00h 00m 01s");
  });

  it("wishes it once it has come", () => {
    expect(countdown(new Date(2027, 0, 1))).toBe("Happy 2027!");
    expect(newYear(new Date(2027, 0, 9))).toBe(2027);
  });
});

it("jokes only at some counts", () => {
  expect(joke(1)).toBeTruthy();
  expect(joke(2)).toBeNull();
});
