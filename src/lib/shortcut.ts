// Reading a shortcut from the webview's own key events. Only used when the
// native listener isn't running (no Accessibility yet, or the browser preview):
// the webview can't see the Fn key.

const SOLO: Record<string, string> = { AltRight: "RightAlt", ControlRight: "RightCtrl", MetaRight: "RightMeta", ShiftRight: "RightShift" };

/** The single key this modifier can be on its own, or null. */
export function soloKey(code: string): string | null {
  return SOLO[code] ?? null;
}

type KeyState = { code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean };

/** "Ctrl+Shift+D" for a modifier combination, "F13" for a bare F-key, else null. */
export function comboFrom(e: KeyState): string | null {
  const key = e.code === "Space" ? "Space" : /^(?:Key([A-Z])|Digit([0-9])|(F(?:[1-9]|1[0-9]|2[0-4])))$/.exec(e.code)?.slice(1).find(Boolean);
  if (!key) return null;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Meta"].filter(Boolean);
  if (!mods.length && !/^F\d+$/.test(key)) return null;
  return [...mods, key].join("+");
}
