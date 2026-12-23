import type { ModelStatus, Settings } from "./ipc";

/** Set once someone has been shown the Automatic choice, so Home doesn't offer it again. */
export const AUTO_ENGINE_SEEN = "hams-auto-engine";

export function markAutoEngineSeen() {
  try {
    localStorage.setItem(AUTO_ENGINE_SEEN, "1");
  } catch {
    // Private window: the card just comes back next time.
  }
}

export function autoEngineSeen(): boolean {
  try {
    return localStorage.getItem(AUTO_ENGINE_SEEN) === "1";
  } catch {
    return false;
  }
}

/**
 * Whether dictation has something to run on: Hams cloud (also behind Automatic), a server that has an address,
 * or the downloaded model. While the model list is still loading, assume it is there.
 */
export function speechReady(settings: Pick<Settings, "model" | "speech"> | null | undefined, models: Pick<ModelStatus, "id" | "installed">[]): boolean {
  const engine = settings?.speech.engine;
  if (engine === "cloud" || engine === "auto" || (engine === "remote" && settings!.speech.remote_url.trim())) return true;
  return models.length === 0 || models.some((m) => m.id === settings?.model && m.installed);
}
