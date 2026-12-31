// Typed bridge to the Rust commands in src-tauri/src/commands.rs. Command names
// and argument names are written here by hand; the data types are generated.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type * as Rust from "./bindings";

export const inTauri = "__TAURI_INTERNALS__" in window;

// Types the Rust side sends, generated from the serde structs (see bindings.ts).
// The `_Serialize` shapes are what Rust emits; they're also valid to send back.
export type Account = Rust.Account_Serialize;
export type CloudUsage = Rust.CloudUsage_Serialize;
export type AccountStatus = Rust.AccountStatus_Serialize;
export type Phase = Rust.Phase;
export type Status = Rust.Status_Serialize;
export type DeliveryMode = Rust.DeliveryMode;
export type AiProvider = Rust.AiProvider;
export type AiSettings = Rust.AiSettings_Serialize;
export type StyleId = Rust.Style;
export type StyleOverride = Rust.StyleOverride_Serialize;
export type AppRule = Rust.AppRule;
export type Settings = Rust.Settings_Serialize;
export type SettingsView = Rust.SettingsView_Serialize;
export type HistoryItem = Rust.HistoryItem;
export type Stats = Rust.Stats;
export type Wrap = Rust.Wrap;
export type Note = Rust.Note_Serialize;
export type NoteOptions = Rust.NoteOptions_Serialize;
export type Project = Rust.Project;
export type DictionaryEntry = Rust.DictionaryEntry_Serialize;
export type Snippet = Rust.Snippet;
export type Suggestion = Rust.Suggestion;
export type ModelStatus = Rust.ModelStatus;
export type ModelProgress = Rust.ModelProgress;
export type VoicesStatus = Rust.VoicesStatus;
export type StyleInfo = Rust.StyleInfo;
export type StyleView = Rust.StyleView_Serialize;
export type WritingSamples = Rust.WritingSamples_Serialize;
export type Permissions = Rust.Permissions;
export type HotkeyMode = Rust.HotkeyMode;
export type MicPermission = Rust.MicPermission;
export type RestyleResult = Rust.RestyleResult;
export type SpeechSettings = Rust.SpeechSettings;
export type SpeechStatus = Rust.SpeechStatus;
export type SpeechProbe = Rust.SpeechProbe;
export type UpdateInfo = Rust.UpdateInfo;
export type UpdateProgress = Rust.UpdateProgress_Serialize;

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri) {
    // `vite dev` in a plain browser: sample data, so screens can be designed and checked.
    if (import.meta.env.DEV) return (await import("./mock")).mockCall(command, args) as T;
    throw new Error("Hams' native core isn't running (browser preview).");
  }
  return invoke<T>(command, args);
}

export const api = {
  accountStatus: () => call<AccountStatus>("account_status"),
  accountEmailStart: (email: string) => call<void>("account_email_start", { email }),
  accountEmailVerify: (email: string, code: string) => call<Account>("account_email_verify", { email, code }),
  accountGoogle: () => call<Account>("account_google"),
  accountGoogleCancel: () => call<void>("account_google_cancel"),
  accountRefresh: () => call<void>("account_refresh"),
  accountSetName: (name: string) => call<Account>("account_set_name", { name }),
  accountSetNews: (news: boolean) => call<Account>("account_set_news", { news }),
  accountSignOutDevice: (id: string) => call<Account>("account_sign_out_device", { id }),
  accountSignOut: (clearHistory = false) => call<void>("account_sign_out", { clearHistory }),
  accountDelete: () => call<void>("account_delete"),
  getSettings: () => call<SettingsView>("get_settings"),
  saveSettings: (settings: Settings) => call<void>("save_settings", { settings }),
  /** The next key or combination arrives as a `shortcut-captured` event (null: cancelled). */
  shortcutCaptureStart: () => call<void>("shortcut_capture_start"),
  /** The dictation shortcut arrives as `shortcut-probe` (held or not); nothing is recorded. */
  shortcutProbeStart: () => call<void>("shortcut_probe_start"),
  shortcutCaptureStop: () => call<void>("shortcut_capture_stop"),
  setApiKey: (provider: AiProvider, key: string) => call<void>("set_api_key", { provider, key }),
  getStatus: () => call<Status>("get_status"),
  toggle: () => call<void>("dictation_toggle"),
  stop: () => call<void>("dictation_stop"),
  /** Starts a note or finishes the one being recorded. Without options, one like the last. */
  noteToggle: (options?: NoteOptions) => call<void>("note_toggle", { options: options ?? null }),
  /** Whether this computer can record what it plays, for meetings (macOS 14.2+). */
  systemAudioAvailable: () => call<boolean>("system_audio_available"),
  noteOptions: () => call<NoteOptions>("note_options"),
  noteSetProject: (id: number, projectId: number | null) => call<void>("note_set_project", { id, projectId }),
  noteSummarize: (id: number) => call<void>("note_summarize", { id }),
  projects: () => call<Project[]>("projects"),
  projectAdd: (name: string) => call<number>("project_add", { name }),
  projectRename: (id: number, name: string) => call<void>("project_rename", { id, name }),
  projectDelete: (id: number) => call<void>("project_delete", { id }),
  notes: (query = "") => call<Note[]>("notes", { query }),
  noteRename: (id: number, title: string) => call<void>("note_rename", { id, title }),
  noteDelete: (id: number) => call<void>("note_delete", { id }),
  /** Gives a meeting's "Voice 1" a name. Naming it as another voice joins the two. */
  noteRenameSpeaker: (id: number, from: string, to: string) => call<void>("note_rename_speaker", { id, from, to }),
  voicesStatus: () => call<VoicesStatus>("voices_status"),
  downloadVoices: () => call<void>("download_voices"),
  cancel: () => call<void>("dictation_cancel"),
  microphones: () => call<string[]>("list_microphones"),
  models: () => call<ModelStatus[]>("list_models"),
  downloadModel: (id: string) => call<void>("download_model", { id }),
  deleteModel: (id: string) => call<void>("delete_model", { id }),
  /** Stops a download. What was received is kept, so downloading again resumes. */
  cancelModelDownload: (id: string) => call<void>("cancel_model_download", { id }),
  history: (query = "", limit?: number) => call<HistoryItem[]>("history", { query, limit }),
  historyRecent: (limit: number) => call<HistoryItem[]>("history_recent", { limit }),
  historyUpdate: (id: number, text: string) => call<number>("history_update", { id, text }),
  historyRestyle: (id: number, style: StyleId) => call<RestyleResult>("history_restyle", { id, style }),
  styleTry: (style: StyleId, text: string) => call<RestyleResult>("style_try", { style, text }),
  /** Pasted text written the way they write (the Rewrite page). Nothing is saved. */
  rewritePasted: (text: string, work: boolean) => call<string>("rewrite_pasted", { text, work }),
  writingSamples: () => call<WritingSamples>("writing_samples"),
  setWritingSamples: (samples: WritingSamples) => call<void>("set_writing_samples", { samples }),
  historyPin: (id: number, pinned: boolean) => call<void>("history_pin", { id, pinned }),
  historyDelete: (id: number) => call<void>("history_delete", { id }),
  historyClear: () => call<void>("history_clear"),
  stats: () => call<Stats>("stats"),
  weeklyWrap: () => call<Wrap>("weekly_wrap"),
  setupStep: (step: string) => call<void>("setup_step", { step }),
  dictionary: () => call<DictionaryEntry[]>("dictionary"),
  dictionaryUpsert: (term: string, replacement: string | null) =>
    call<void>("dictionary_upsert", { term, replacement }),
  dictionaryDelete: (id: number) => call<void>("dictionary_delete", { id }),
  suggestions: () => call<Suggestion[]>("suggestions"),
  resolveSuggestion: (id: number, approve: boolean) => call<void>("suggestion_resolve", { id, approve }),
  snippets: () => call<Snippet[]>("snippets"),
  snippetUpsert: (trigger: string, expansion: string) => call<void>("snippet_upsert", { trigger, expansion }),
  snippetDelete: (id: number) => call<void>("snippet_delete", { id }),
  copy: (text: string) => call<void>("copy_text", { text }),
  permissions: () => call<Permissions>("permissions"),
  requestAccessibility: () => call<boolean>("request_accessibility"),
  /** Shows the macOS microphone prompt; poll `permissions` for the answer. */
  requestMicrophone: () => call<void>("request_microphone"),
  /** Starts the shortcut listener again (after Accessibility was granted). */
  retryHotkeys: () => call<HotkeyMode>("retry_hotkeys"),
  restartApp: () => call<void>("restart_app"),
  /** Plain-text state for a bug report: no dictated text, keys or log lines. */
  diagnosticReport: () => call<string>("diagnostic_report"),
  openLogsFolder: () => call<void>("open_logs_folder"),
  /** Saves a copy of history and notes to Downloads; resolves with the file's path. */
  exportData: (json: boolean) => call<string>("export_data", { json }),
  eraseEverything: () => call<void>("erase_everything"),
  reportProblem: () => call<void>("report_problem"),
  openPermissionSettings: (kind: string) => call<void>("open_permission_settings", { kind }),
  styles: () => call<StyleInfo[]>("styles"),
  /** Words used on Hams cloud in the 5-hour session and the week (the same on every device). `refresh` asks the server; otherwise the last numbers. */
  cloudUsage: (refresh: boolean) => call<CloudUsage | null>("cloud_usage", { refresh }),
  /** Empties the meters; only for the accounts the server lets (`can_reset`). */
  cloudUsageReset: () => call<CloudUsage>("cloud_usage_reset"),
  /** How far Hams has got with learning how the person writes (My style). */
  myStyle: () => call<StyleView>("my_style"),
  /** Studies the kept messages and writes the style guide. They must have agreed first. */
  studyStyle: () => call<void>("study_style"),
  useHamsForStyle: () => call<void>("use_hams_for_style"),
  editStyleGuide: (text: string) => call<void>("edit_style_guide", { text }),
  /** Forgets the kept messages, the numbers and the guide, here and with the account. */
  forgetStyle: () => call<void>("forget_style"),
  recentApps: () => call<string[]>("recent_apps"),
  defaultAiModel: (provider: AiProvider) => call<string>("default_ai_model", { provider }),
  testAi: () => call<string>("test_ai"),
  setSpeechToken: (token: string) => call<void>("set_speech_token", { token }),
  speechStatus: () => call<SpeechStatus>("speech_status"),
  testSpeechServer: (url: string, model: string, token: string | null) => call<SpeechProbe>("test_speech_server", { url, model, token }),
  /** The models a local Ollama has installed. Rejects with a readable reason when it can't be reached. */
  ollamaModels: () => call<string[]>("ollama_models"),
  autostartEnabled: () => call<boolean>("autostart_enabled"),
  setAutostart: (enabled: boolean) => call<void>("set_autostart", { enabled }),
  appVersion: () => call<string>("app_version"),
  /** The version of the writing rules in force (emoji names, voice commands, prompts). */
  rulesVersion: () => call<number>("rules_version"),
  updateCheck: () => call<UpdateInfo | null>("update_check"),
  updateInstall: () => call<void>("update_install"),
};

export function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  if (!inTauri) {
    if (import.meta.env.DEV) return import("./mock").then((m) => m.mockOn(event, handler as (payload: unknown) => void));
    return Promise.resolve(() => {});
  }
  return listen<T>(event, (e) => handler(e.payload));
}

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}
