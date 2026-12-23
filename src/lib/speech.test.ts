import { describe, expect, it } from "vitest";
import { speechReady } from "./speech";

const settings = (engine: "local" | "remote" | "cloud" | "auto", remote_url = "") => ({
  model: "small",
  speech: { engine, remote_url, remote_model: "", fallback_local: true, remote_timeout_ms: 20000 },
});
const missing = [{ id: "small", installed: false }];

describe("speechReady", () => {
  it("needs the download only on this computer", () => {
    expect(speechReady(settings("local"), missing)).toBe(false);
    expect(speechReady(settings("local"), [{ id: "small", installed: true }])).toBe(true);
  });
  it("needs nothing downloaded on Hams cloud or a server with an address", () => {
    expect(speechReady(settings("cloud"), missing)).toBe(true);
    expect(speechReady(settings("auto"), missing)).toBe(true);
    expect(speechReady(settings("remote", "https://stt.example.com"), missing)).toBe(true);
    expect(speechReady(settings("remote", "  "), missing)).toBe(false);
  });
});
