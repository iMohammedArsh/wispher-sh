import type { ModelStatus, Settings } from "./ipc";

/**
 * Whether dictation has something to run on: Hams cloud, a server that has an address,
 * or the downloaded model. While the model list is still loading, assume it is there.
 */
export function speechReady(settings: Pick<Settings, "model" | "speech"> | null | undefined, models: Pick<ModelStatus, "id" | "installed">[]): boolean {
  const engine = settings?.speech.engine;
  if (engine === "cloud" || (engine === "remote" && settings!.speech.remote_url.trim())) return true;
  return models.length === 0 || models.some((m) => m.id === settings?.model && m.installed);
}
