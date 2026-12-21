import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Dictation, TAP_MS, WORD_MS, WRITE_MS } from "./dictation.svelte";

const samples = [
  { raw: "um see you at eight", text: "See you at eight." },
  { raw: "bring milk", text: "Bring milk." },
];
const all = () => samples[0].raw.split(" ").length * WORD_MS;

beforeEach(() => vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "performance"] }));
afterEach(() => vi.useRealTimers());

describe("the demo dictation", () => {
  it("starts with the first sample already written", () => {
    const d = new Dictation(samples);
    expect(d.written).toBe("See you at eight.");
    expect(d.phase).toBe("done");
  });

  it("writes the whole sentence after a hold, then moves to the next sample", () => {
    const d = new Dictation(samples);
    d.press();
    vi.advanceTimersByTime(all());
    d.release();
    vi.advanceTimersByTime(WRITE_MS);
    expect(d.written).toBe("See you at eight.");
    d.press();
    expect(d.index).toBe(1);
  });

  it("cleans up only what was said when let go early", () => {
    const d = new Dictation(samples);
    d.press();
    vi.advanceTimersByTime(WORD_MS * 3);
    d.release();
    vi.advanceTimersByTime(WRITE_MS);
    expect(d.heard).toBe("um see you");
    expect(d.written).toBe("See you");
  });

  it("goes hands-free on a tap and stops on the next press", () => {
    const d = new Dictation(samples);
    d.press();
    d.release();
    expect(d.handsFree).toBe(true);
    vi.advanceTimersByTime(WORD_MS * 2);
    d.press();
    expect(d.phase).toBe("working");
  });

  it("records nothing on a tap of the space bar", () => {
    const d = new Dictation(samples, { tapLocks: false });
    d.press();
    vi.advanceTimersByTime(TAP_MS - 1);
    expect(d.release()).toBe(true);
    expect(d.phase).toBe("done");
    expect(d.written).toBe("See you at eight.");
  });

  it("leaves the text alone on a tap after a dictation", () => {
    const d = new Dictation(samples, { tapLocks: false });
    d.play();
    vi.advanceTimersByTime(all() + WRITE_MS);
    d.press();
    d.release();
    expect(d.index).toBe(0);
    expect(d.written).toBe("See you at eight.");
  });

  it("puts back a half-said sentence after a cancel", () => {
    const d = new Dictation(samples);
    d.press();
    vi.advanceTimersByTime(WORD_MS * 3);
    d.release();
    vi.advanceTimersByTime(WRITE_MS);
    d.press();
    vi.advanceTimersByTime(WORD_MS);
    d.cancel();
    expect(d.written).toBe("See you");
    expect(d.heard).toBe("um see you");
    expect(d.index).toBe(0);
  });

  it("plays a sample through by itself", () => {
    const d = new Dictation(samples);
    d.play();
    vi.advanceTimersByTime(all() + WRITE_MS);
    expect(d.phase).toBe("done");
    expect(d.written).toBe("See you at eight.");
  });
});
