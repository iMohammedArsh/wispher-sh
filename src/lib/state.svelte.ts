// One app-wide store, fed by Rust events. Components read it directly.
import { platformWords } from "./platform";
import { notesToShow, markSeen, type Release } from "./whatsnew";
import { markHandsFreeSeen } from "./guide";
import { api, errorText, on, type Account, type Permissions, type Settings, type SettingsView, type Status, type StyleId, type UpdateInfo, type UpdateProgress } from "./ipc";

const idle: Status = {
  phase: "idle",
  kind: "dictate",
  locked: false,
  started_at: 0,
  message: null,
  text: null,
  app: null,
  preview: false,
  meeting: false,
  system_audio: false,
  can_retry: false,
  can_undo: false,
};

export type Route = "home" | "history" | "notes" | "dictionary" | "snippets" | "styles" | "rewrite" | "settings";
/** The three screens under "Personalise". */
export type WritingTab = "dictionary" | "snippets" | "styles";
export type SettingsArea = "account" | "general" | "shortcuts" | "speech" | "output" | "ai" | "learning" | "privacy" | "updates" | "health";

class AppStore {
  status = $state<Status>(idle);
  view = $state<SettingsView | null>(null);
  route = $state<Route>("home");
  /** Which tab "Personalise" opens on: the last one used. */
  writingTab = $state<WritingTab>("dictionary");
  /** The style Styles should open on, once: set by a link to it. */
  styleFocus: StyleId | null = null;
  /** Bumped to ask History to focus its search box. */
  searchRequest = $state(0);
  /** Who is signed in. null shows the sign-in screen (once `accountKnown`). */
  account = $state.raw<Account | null>(null);
  accountKnown = $state(false);
  googleSignIn = $state(false);
  /** Which Settings view is open. */
  settingsArea = $state<SettingsArea>("general");
  /** Learned corrections waiting for approval (the Dictionary nav count). */
  pendingSuggestions = $state(0);
  /** Bumped whenever history, stats or the dictionary change on disk. */
  dataVersion = $state(0);
  toast = $state<{ text: string; kind: "ok" | "error" } | null>(null);
  /** A newer Hams, found by the background check or "Check now". */
  update = $state<UpdateInfo | null>(null);
  /** Download progress while an update installs, 0..1 (null when the size is unknown). */
  updateProgress = $state<number | null | undefined>(undefined);
  /** OS permissions and how the shortcut listener runs; kept fresh by `refreshPermissions`. */
  permissions = $state.raw<Permissions | null>(null);
  /** Accessibility is granted but the shortcut still won't start: only a relaunch helps. */
  needsRestart = $state(false);
  /** Notes for the version Hams just updated to, shown once (null when there are none). */
  whatsNew = $state<Release | null>(null);
  #toastTimer: ReturnType<typeof setTimeout> | undefined;
  #rearmTries = 0;
  #rearming = false;

  get settings(): Settings | null {
    return this.view?.settings ?? null;
  }

  get words() {
    return platformWords(this.platform);
  }

  get platform() {
    return this.view?.platform ?? (navigator.userAgent.includes("Mac") ? "macos" : "windows");
  }

  async init() {
    await on<Status>("status", (s) => {
      // The Learn Hams guide ticks "go hands-free" from this: noted before the status
      // changes, so the guide sees it the moment it re-reads.
      if (s.locked && s.phase === "recording") markHandsFreeSeen();
      this.status = s;
    });
    await on<Account | null>("account-changed", (a) => (this.account = a));
    try {
      const { account, google } = await api.accountStatus();
      this.account = account;
      this.googleSignIn = google;
    } catch (error) {
      this.notify(errorText(error), "error");
    }
    this.accountKnown = true;
    await on("data-changed", () => {
      this.dataVersion++;
      void this.refreshSuggestions();
    });
    await on<UpdateInfo>("update-available", (u) => (this.update = u));
    await on<UpdateProgress>("update-progress", (p) => (this.updateProgress = p.total ? p.downloaded / p.total : null));
    try {
      this.view = await api.getSettings();
      this.status = await api.getStatus();
      void this.refreshSuggestions();
    } catch (error) {
      this.notify(errorText(error), "error");
    }
    try {
      const version = await api.appVersion();
      this.whatsNew = notesToShow(version, this.settings?.onboarding_done ?? false);
    } catch {
      // No notes is fine.
    }
    // People grant permissions in System Settings and come back: look again then.
    void this.refreshPermissions();
    window.addEventListener("focus", () => void this.refreshPermissions());
  }

  dismissWhatsNew() {
    if (this.whatsNew) markSeen(this.whatsNew.version);
    this.whatsNew = null;
  }

  /**
   * Read the OS permissions. If Accessibility is allowed but the shortcut
   * listener is still the listen-only fallback (or off), start it again so the
   * shortcut works without relaunching Hams. After three failed tries it asks
   * for a relaunch instead of looping.
   */
  async refreshPermissions() {
    try {
      const p = await api.permissions();
      this.permissions = p;
      if (p.applicable && p.accessibility && p.hotkeys !== "active") {
        await this.#rearmHotkeys();
      } else {
        this.#rearmTries = 0;
        this.needsRestart = false;
      }
    } catch {
      // Not fatal: the next check tries again.
    }
  }

  async #rearmHotkeys() {
    if (this.#rearming) return;
    if (this.#rearmTries >= 3) {
      this.needsRestart = true;
      return;
    }
    this.#rearming = true;
    this.#rearmTries++;
    try {
      const mode = await api.retryHotkeys();
      this.permissions = await api.permissions();
      if (mode === "active") {
        this.#rearmTries = 0;
        this.needsRestart = false;
        await this.reloadSettings(); // clears the stale hotkey_error
      }
    } catch {
      // Counted above; after three tries the UI offers a restart.
    } finally {
      this.#rearming = false;
    }
  }

  /** After the sign-in screen succeeds. The news choice is only ever turned on here. */
  signedIn(account: Account, news: boolean) {
    this.account = account;
    this.route = "home";
    if (news) void api.accountSetNews(true).then((a) => (this.account = a), (e) => this.notify(errorText(e), "error"));
  }

  signedOut() {
    this.account = null;
    this.route = "home";
    this.settingsArea = "general";
  }

  openWriting(tab: WritingTab = this.writingTab) {
    this.writingTab = tab;
    this.route = tab;
  }

  searchHistory() {
    this.route = "history";
    this.searchRequest++;
  }

  openSettings(area: SettingsArea) {
    this.settingsArea = area;
    this.route = "settings";
  }

  async refreshSuggestions() {
    try {
      this.pendingSuggestions = (await api.suggestions()).length;
    } catch {
      // Not fatal: the count just stays as it was.
    }
  }

  async reloadSettings() {
    this.view = await api.getSettings();
  }

  /** Save a partial settings change. Returns false (and shows why) if Rust rejects it. */
  async save(patch: Partial<Settings>): Promise<boolean> {
    if (!this.view) return false;
    const next = { ...this.view.settings, ...patch };
    try {
      await api.saveSettings(next);
      this.view = { ...this.view, settings: next };
      return true;
    } catch (error) {
      this.notify(errorText(error), "error");
      return false;
    }
  }

  /** Download, verify and install the update; Hams restarts when it's done. */
  async installUpdate() {
    this.updateProgress = 0;
    try {
      await api.updateInstall();
    } catch (error) {
      this.updateProgress = undefined;
      this.notify(errorText(error), "error");
    }
  }

  notify(text: string, kind: "ok" | "error" = "ok") {
    this.toast = { text, kind };
    clearTimeout(this.#toastTimer);
    this.#toastTimer = setTimeout(() => (this.toast = null), kind === "error" ? 6000 : 2500);
  }

  async run(action: () => Promise<unknown>, success?: string) {
    try {
      await action();
      if (success) this.notify(success);
    } catch (error) {
      this.notify(errorText(error), "error");
    }
  }
}

export const app = new AppStore();
