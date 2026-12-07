import { beforeEach, describe, expect, it } from "vitest";
import { markSeen, notesToShow, releases } from "./whatsnew";

const store = new Map<string, string>();
beforeEach(() => {
  store.clear();
  (globalThis as { localStorage?: unknown }).localStorage = {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => void store.set(k, v),
  };
});

describe("what's new", () => {
  const version = releases[0].version;

  it("shows the notes once to someone who already uses Hams", () => {
    expect(notesToShow(version, true)?.version).toBe(version);
    markSeen(version);
    expect(notesToShow(version, true)).toBeNull();
  });

  it("shows nothing on a first run", () => {
    expect(notesToShow(version, false)).toBeNull();
    expect(notesToShow(version, true)).toBeNull(); // recorded, so not "new" later either
  });

  it("shows nothing for a version without notes", () => {
    expect(notesToShow("9.9.9", true)).toBeNull();
  });
});
