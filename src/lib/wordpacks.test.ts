import { describe, expect, it } from "vitest";
import { missingWords } from "./wordpacks";

describe("missingWords", () => {
  it("skips words already in the dictionary, ignoring case and either side", () => {
    const entries = [{ term: "KV", replacement: null }, { term: "s f six", replacement: "SF6" }];
    expect(missingWords(["kV", "SF6", "OLTC"], entries)).toEqual(["OLTC"]);
  });
});
