import { describe, expect, it } from "vitest";
import { countAt, MIDNIGHT, wish, wrap } from "./night";

describe("the countdown in the night sky", () => {
  it("runs from five to midnight as the page is scrolled", () => {
    expect([0, 0.12, 0.23, 0.34, 0.45].map(countAt)).toEqual([5, 4, 3, 2, 1]);
    expect(countAt(MIDNIGHT)).toBe(0);
    expect(countAt(1)).toBe(0);
  });
});

describe("a wish", () => {
  it("loses its ums and gains its capitals and full stop", () => {
    expect(wish("um this year i want to uh travel more")).toBe("This year I want to travel more.");
    expect(wish("call mum!")).toBe("Call mum!");
  });

  it("can be empty, or end in an emoji", () => {
    expect(wish("um uh")).toBe("");
    expect(wish("more cake fire emoji")).toBe("More cake 🔥");
  });
});

it("breaks a long wish between words", () => {
  expect(wrap("This year I want to travel more.", 16)).toEqual(["This year I want", "to travel more."]);
});
