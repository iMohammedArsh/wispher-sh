import { describe, expect, it } from "vitest";
import { unprotected } from "./address";

describe("unprotected", () => {
  it("flags plain http across the internet", () => {
    for (const url of ["http://example.com/v1", "http://203.0.113.7:8000", "http://100.200.1.1/v1", "http://172.32.0.1", "ftp://127.0.0.1", "example.com/v1"]) {
      expect(unprotected(url), url).toBe(true);
    }
  });

  it("allows https, this computer and your own network", () => {
    for (const url of [
      "",
      "https://example.com/v1",
      "http://127.0.0.1:11434/v1",
      "http://localhost:8080",
      "http://box.local:11434",
      "http://192.168.1.20",
      "http://10.0.0.5",
      "http://172.16.0.1",
      "http://100.101.102.103",
      "http://[::1]:8080/v1",
      "http://[fd12::1]",
    ]) {
      expect(unprotected(url), url).toBe(false);
    }
  });
});
