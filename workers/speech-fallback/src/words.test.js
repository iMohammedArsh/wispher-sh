import test from "node:test";
import assert from "node:assert/strict";
import { countWords, fullMessage, fullWindow, limitsFor, waitText } from "./words.js";

test("words are counted by word, in any script", () => {
  assert.equal(countWords("Hello from Hams, this is a test."), 7);
  assert.equal(countWords("  "), 0);
  assert.equal(countWords(""), 0);
  assert.equal(countWords(undefined), 0);
  assert.equal(countWords("ഇത് ഒരു പരീക്ഷണം ആണ്"), 4);
  assert.equal(countWords("यह एक परीक्षण है"), 4);
  assert.ok(countWords("今天天气很好，我们去公园吧") >= 4);
  assert.equal(countWords("don't count punctuation... or - dashes!"), 5);
});

test("a very long transcript is bounded, not slow", () => {
  assert.ok(countWords("word ".repeat(500_000)) <= 100_000 / 5 + 1);
});

test("waits read the way a person says them", () => {
  assert.equal(waitText(10), "less than a minute");
  assert.equal(waitText(45 * 60), "45 min");
  assert.equal(waitText(2 * 3600 + 10 * 60), "2 h 10 min");
  assert.equal(waitText(3 * 3600), "3 h");
  assert.equal(waitText(5 * 24 * 3600), "5 days");
  assert.equal(waitText(-5), "less than a minute");
});

test("when both are full, the one that takes longer is named", () => {
  const m = { "5h": { used: 9, limit: 5, resets_at: 1000 }, week: { used: 30, limit: 25, resets_at: 5000 } };
  assert.equal(fullWindow(m).kind, "week");
  assert.equal(fullWindow({ "5h": { used: 1, limit: 5, resets_at: 1 }, week: { used: 0, limit: 5, resets_at: null } }), null);
  assert.equal(fullWindow({ "5h": { used: 5, limit: 5, resets_at: 1 }, week: { used: 0, limit: 5, resets_at: null } }).kind, "5h", "reaching the amount is full");
});

test("the refusal says what, how many and when", () => {
  const text = fullMessage({ kind: "5h", used: 3000, limit: 3000, resets_at: 10_000 + 2 * 3600 + 600 }, 10_000);
  assert.match(text, /this session's 3,000 Hams cloud words/);
  assert.match(text, /More in 2 h 10 min/);
  assert.match(text, /download a speech model/);
  assert.match(fullMessage({ kind: "week", used: 1, limit: 25000, resets_at: 2 * 24 * 3600 + 10_000 }, 10_000), /this week's 25,000/);
});

test("a missing or broken amount never means no limit", () => {
  assert.deepEqual(limitsFor({}, { plan: "free", createdAt: 1 }), { "5h": 3000, week: 25000 });
  assert.deepEqual(limitsFor({ FREE_WORDS_PER_5H: "oops", FREE_WORDS_PER_WEEK: "-4" }, { plan: "free", createdAt: 1 }), { "5h": 3000, week: 25000 });
  assert.deepEqual(limitsFor({}, { plan: undefined, createdAt: 1 }), { "5h": 3000, week: 25000 });
});
