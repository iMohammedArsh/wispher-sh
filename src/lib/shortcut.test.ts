import { describe, expect, it } from "vitest";
import { comboFrom, soloKey } from "./shortcut";

const key = (code: string, mods: Partial<Record<"ctrlKey" | "altKey" | "shiftKey" | "metaKey", boolean>> = {}) => ({
  code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods,
});

describe("reading a shortcut in the webview", () => {
  it("takes only right-hand modifiers on their own", () => {
    expect(soloKey("AltRight")).toBe("RightAlt");
    expect(soloKey("AltLeft")).toBeNull();
  });

  it("needs a modifier unless it is an F-key", () => {
    expect(comboFrom(key("KeyD", { metaKey: true, shiftKey: true }))).toBe("Shift+Meta+D");
    expect(comboFrom(key("Space", { ctrlKey: true }))).toBe("Ctrl+Space");
    expect(comboFrom(key("F13"))).toBe("F13");
    expect(comboFrom(key("KeyD"))).toBeNull();
    expect(comboFrom(key("Enter", { ctrlKey: true }))).toBeNull();
  });
});
