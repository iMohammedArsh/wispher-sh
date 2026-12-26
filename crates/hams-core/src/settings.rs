//! Typed settings stored as one JSON value in SQLite. API keys never live here:
//! they go to a [`SecretStore`] (the OS keychain on desktop, Keystore/Keychain on phones).

use std::collections::BTreeMap;
use std::sync::Arc;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::input::Shortcut;
use crate::llm::styles::{AppRule, Style, StyleOverride, MAX_PROMPT_CHARS};
use crate::store::Store;

const SETTINGS_KEY: &str = "settings";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum DeliveryMode {
    /// Paste, then put the user's previous clipboard back.
    #[default]
    PasteRestore,
    /// Paste and leave the transcript on the clipboard.
    Paste,
    /// Only copy; the user pastes manually.
    CopyOnly,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum AiProvider {
    #[default]
    Off,
    Gemini,
    OpenAi,
    Groq,
    OpenRouter,
    Anthropic,
    /// Local models through Ollama's OpenAI-compatible endpoint. No key needed.
    Ollama,
    /// Any other OpenAI-compatible endpoint.
    Custom,
    /// Hams' own server, with the account's sign-in as the key (`stt::routed::cloud_url`).
    /// Opt-in: the text is sent to it. Nothing to type; the address is never configurable.
    Hams,
}

impl AiProvider {
    pub fn keychain_account(self) -> &'static str {
        match self {
            AiProvider::Off => "off",
            AiProvider::Gemini => "gemini",
            AiProvider::OpenAi => "openai",
            AiProvider::Groq => "groq",
            AiProvider::OpenRouter => "openrouter",
            AiProvider::Anthropic => "anthropic",
            AiProvider::Ollama => "ollama",
            AiProvider::Custom => "custom",
            AiProvider::Hams => "hams",
        }
    }

    /// Whether an API key must be saved for this provider. Hams cloud uses the sign-in instead.
    pub fn needs_key(self) -> bool {
        !matches!(self, AiProvider::Off | AiProvider::Ollama | AiProvider::Hams)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct AiSettings {
    pub provider: AiProvider,
    /// Empty means the provider's recommended fast model.
    pub model: String,
    /// Only used by `Custom` and `Ollama`.
    pub base_url: String,
    /// Dictations with fewer words than this skip AI polish (fast path).
    pub smart_skip_words: u32,
    pub timeout_ms: u64,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: AiProvider::Off,
            model: String::new(),
            base_url: String::new(),
            smart_skip_words: 4,
            timeout_ms: 6_000,
        }
    }
}

/// Where speech is turned into text.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum SpeechEngine {
    /// On this computer, with the model chosen in Settings. Works offline; audio never leaves.
    #[default]
    Local,
    /// On a server the user runs (or a service they pay for). Opt-in: audio is sent to it.
    Remote,
    /// On Hams' own server, with the account's sign-in as the key (`stt::routed::CLOUD_URL`).
    /// Opt-in: audio is sent to it. Nothing to download or type.
    Cloud,
    /// This computer when a downloaded model can write what the user speaks, Hams cloud
    /// when none can (audio is sent only then). Opt-in like `Cloud`: never the built-in default.
    Auto,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SpeechSettings {
    pub engine: SpeechEngine,
    /// The server's address. The token is in the keychain (`stt::remote::TOKEN_ACCOUNT`), not here.
    pub remote_url: String,
    /// The `model` field sent to the server. Empty means "whisper-1".
    pub remote_model: String,
    /// When the server can't be reached, transcribe on this computer instead (if the
    /// chosen model is downloaded). A refused token or a bad address is never hidden this way.
    pub fallback_local: bool,
    pub remote_timeout_ms: u64,
}

impl Default for SpeechSettings {
    fn default() -> Self {
        Self { engine: SpeechEngine::Local, remote_url: String::new(), remote_model: String::new(), fallback_local: true, remote_timeout_ms: 20_000 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Settings {
    pub dictate_shortcut: String,
    pub command_shortcut: String,
    /// Empty disables it.
    pub paste_last_shortcut: String,
    /// A key that starts and stops hands-free dictation. Empty disables it.
    pub hands_free_shortcut: String,
    /// A key that starts and finishes a note. Empty disables it.
    pub note_shortcut: String,
    /// Tap the dictate shortcut twice quickly to keep recording hands-free.
    pub double_tap_lock: bool,
    /// Desktop: a soft sound when Hams starts and stops listening.
    pub sounds: bool,
    /// None = system default input.
    pub microphone: Option<String>,
    /// "auto", or a Whisper language code such as "en" or "ml".
    pub language: String,
    /// With "auto": the languages detection may choose from, main language
    /// first (used when detection is unsure). Empty means any language.
    pub languages: Vec<String>,
    /// Model id from the catalog in `stt::models`.
    pub model: String,
    pub speech: SpeechSettings,
    pub delivery: DeliveryMode,
    pub remove_fillers: bool,
    pub voice_commands: bool,
    /// Show a live transcript in the overlay while recording (uses extra CPU/GPU).
    pub live_preview: bool,
    /// Transcribe each sentence when the speaker pauses and show it in the overlay,
    /// so little is left to do after release. The text is still pasted once. `None`
    /// is automatic: on when speech goes to a Hams server (where it measured better
    /// on long dictations), off otherwise (more passes for little gain).
    pub pause_pieces: Option<bool>,
    /// Phones, opt-in: type each finished sentence into the field while you are still talking
    /// (needs Hams cloud or a Hams server, since sentences are cut at pauses). When you stop,
    /// the text is corrected in place: the cleaned, polished version replaces what was typed.
    pub type_while_speaking: bool,
    pub app_styles: bool,
    /// Per-style edits to the built-in prompt and AI on/off.
    pub style_overrides: BTreeMap<Style, StyleOverride>,
    /// Apps pinned to a style, checked before automatic detection.
    pub app_rules: Vec<AppRule>,
    pub learn_from_edits: bool,
    /// Keep finished messages on this device so Hams can learn how the person writes (see
    /// `mystyle`). On by default; nothing leaves the device because of it.
    pub learn_style: bool,
    /// The person agreed that Hams may show a handful of their messages to their AI, once in a
    /// while, to write their style guide. Off until they say yes.
    pub style_study: bool,
    /// The person agreed that a few of their messages go along when they ask for something in
    /// their style, as examples to copy (see `mystyle::add_examples`). Off until they say yes.
    pub style_examples: bool,
    /// The person agreed that their style may be studied again by itself as they write
    /// (`mystyle::take_auto_study`). Off until they say yes.
    pub style_auto: bool,
    /// Send anonymous usage counts (see `analytics`). `None` until the person answers; nothing
    /// is sent unless it is `Some(true)`.
    pub share_usage: Option<bool>,
    /// Opt-in: re-read the field Hams pasted into and learn from corrections made there.
    pub learn_from_fields: bool,
    /// How long dictations stay in History: `None` keeps them, `Some(0)` saves none, `Some(n)`
    /// deletes them after `n` days (pinned ones stay). Notes are never removed by this.
    pub keep_history_days: Option<u32>,
    pub ai: AiSettings,
    /// Look for a new version of Hams every few hours.
    pub check_updates: bool,
    pub onboarding_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mac = cfg!(target_os = "macos");
        Self {
            // One key on a Mac. Not on Windows, where AltGr reports Ctrl with Right Alt.
            dictate_shortcut: if mac { "RightAlt" } else { "Ctrl+Shift+Space" }.into(),
            command_shortcut: if mac { "Ctrl+Shift+Space" } else { "Ctrl+Alt+Space" }.into(),
            paste_last_shortcut: if mac { "Meta+Alt+Shift+V" } else { "Ctrl+Alt+Shift+V" }.into(),
            hands_free_shortcut: String::new(),
            note_shortcut: String::new(),
            double_tap_lock: true,
            sounds: true,
            microphone: None,
            language: "auto".into(),
            languages: Vec::new(),
            model: crate::stt::models::DESKTOP_DEFAULT.into(),
            speech: SpeechSettings::default(),
            delivery: DeliveryMode::PasteRestore,
            remove_fillers: true,
            voice_commands: true,
            live_preview: false,
            pause_pieces: None,
            type_while_speaking: false,
            app_styles: true,
            style_overrides: BTreeMap::new(),
            app_rules: Vec::new(),
            learn_from_edits: true,
            learn_style: true,
            style_study: false,
            style_examples: false,
            style_auto: false,
            share_usage: None,
            learn_from_fields: false,
            keep_history_days: None,
            ai: AiSettings::default(),
            check_updates: true,
            onboarding_done: false,
        }
    }
}

impl Settings {
    /// (label, shortcut text, whether it may be left empty), in priority order.
    fn shortcuts(&self) -> [(&'static str, &str, bool); 5] {
        [
            ("Dictation", &self.dictate_shortcut, false),
            ("Command mode", &self.command_shortcut, false),
            ("Paste last", &self.paste_last_shortcut, true),
            ("Hands-free", &self.hands_free_shortcut, true),
            ("Note", &self.note_shortcut, true),
        ]
    }

    fn validate_shortcuts(&self) -> AppResult<()> {
        let mut taken: Vec<(&str, Shortcut)> = Vec::new();
        for (label, text, optional) in self.shortcuts() {
            if optional && text.trim().is_empty() {
                continue;
            }
            let shortcut = Shortcut::parse(text).map_err(|e| AppError::Settings(format!("{label} shortcut: {e}")))?;
            if !shortcut.supported_here() {
                return Err(AppError::Settings(format!("{label} shortcut: the Fn key only works on a Mac.")));
            }
            if let Some((other, _)) = taken.iter().find(|(_, s)| *s == shortcut) {
                return Err(AppError::Settings(format!("{label} and {other} need different shortcuts.")));
            }
            taken.push((label, shortcut));
        }
        Ok(())
    }

    /// Settings saved by an older version may break a newer shortcut rule. Fix
    /// the shortcuts alone, so everything else the user chose survives.
    pub fn repair_shortcuts(&mut self) {
        if self.validate_shortcuts().is_ok() {
            return;
        }
        let optional = [
            std::mem::take(&mut self.paste_last_shortcut),
            std::mem::take(&mut self.hands_free_shortcut),
            std::mem::take(&mut self.note_shortcut),
        ];
        if self.validate_shortcuts().is_err() {
            let defaults = Settings::default();
            self.dictate_shortcut = defaults.dictate_shortcut;
            self.command_shortcut = defaults.command_shortcut;
        }
        // Put back each optional shortcut that still fits.
        let fields: [fn(&mut Settings) -> &mut String; 3] =
            [|s| &mut s.paste_last_shortcut, |s| &mut s.hands_free_shortcut, |s| &mut s.note_shortcut];
        for (field, text) in fields.into_iter().zip(optional) {
            *field(self) = text;
            if self.validate_shortcuts().is_err() {
                field(self).clear();
            }
        }
    }

    pub fn validate(&self) -> AppResult<()> {
        self.validate_shortcuts()?;
        for (style, edit) in &self.style_overrides {
            if edit.prompt.as_ref().is_some_and(|p| p.chars().count() > MAX_PROMPT_CHARS) {
                return Err(AppError::Settings(format!(
                    "The {} style prompt is too long (max {MAX_PROMPT_CHARS} characters).",
                    style.label()
                )));
            }
        }
        if self.app_rules.iter().any(|r| r.app.trim().is_empty()) {
            return Err(AppError::Settings("Each app rule needs an app name.".into()));
        }
        if self.languages.len() > 12 || self.languages.iter().any(|l| l.trim().is_empty() || l == "auto" || l.len() > 8) {
            return Err(AppError::Settings("Pick up to 12 languages from the list.".into()));
        }
        // An empty address is allowed: choosing "Hosted server" has to save before the
        // address can be typed. A dictation with no address fails with "Enter the server's address."
        if self.speech.engine == SpeechEngine::Remote && !self.speech.remote_url.trim().is_empty() {
            crate::stt::remote::endpoint(&self.speech.remote_url).map_err(|e| AppError::Settings(format!("Speech server: {e}")))?;
        }
        if self.speech.remote_timeout_ms < 2_000 || self.speech.remote_timeout_ms > 120_000 {
            return Err(AppError::Settings("The speech server timeout must be between 2 and 120 seconds.".into()));
        }
        if self.keep_history_days.is_some_and(|days| days > 3650) {
            return Err(AppError::Settings("History can be kept for at most ten years.".into()));
        }
        if self.ai.timeout_ms < 1_000 || self.ai.timeout_ms > 60_000 {
            return Err(AppError::Settings("AI timeout must be between 1 and 60 seconds.".into()));
        }
        Ok(())
    }
}

/// Shared, cheap-to-read settings with write-through persistence.
pub struct SettingsStore {
    current: RwLock<Settings>,
    store: Arc<Store>,
}

impl SettingsStore {
    /// Whether nothing has been saved yet: a first run, which takes the platform's defaults.
    pub fn is_first_run(store: &Store) -> bool {
        matches!(store.get_json::<Settings>(SETTINGS_KEY), Ok(None))
    }

    pub fn load(store: Arc<Store>) -> Self {
        let stored = store.get_json::<Settings>(SETTINGS_KEY).map(|found| {
            found.map(|mut settings| {
                settings.repair_shortcuts();
                settings
            })
        });
        let current = match stored {
            Ok(Some(settings)) if settings.validate().is_ok() => settings,
            Ok(Some(_)) => {
                tracing::warn!("Stored settings were invalid; using defaults");
                Settings::default()
            }
            Ok(None) => Settings::default(),
            Err(error) => {
                tracing::error!("Could not read settings: {error}");
                Settings::default()
            }
        };
        let loaded = Self { current: RwLock::new(current), store };
        loaded.apply_retention();
        loaded
    }

    /// Delete the dictations the "keep history" choice says are too old. Runs at start, when
    /// the choice is saved, and daily on the desktop. A failure is logged, never fatal.
    pub fn apply_retention(&self) {
        let Some(days) = self.current.read().keep_history_days else { return };
        // "Don't keep" (0) means nothing is saved, so anything older than now goes.
        match self.store.prune_history(days) {
            Ok(0) => {}
            Ok(removed) => tracing::info!("Removed {removed} dictations older than {days} days"),
            Err(error) => tracing::warn!("Could not remove old dictations: {error}"),
        }
    }

    pub fn get(&self) -> Settings {
        self.current.read().clone()
    }

    pub fn save(&self, settings: Settings) -> AppResult<()> {
        settings.validate()?;
        self.store.set_json(SETTINGS_KEY, &settings)?;
        // A changed My style guide is waiting to be sent to the account (see `mystyle::sync`).
        if crate::mystyle::guide(&self.current.read()) != crate::mystyle::guide(&settings) {
            self.store.set_json(crate::mystyle::DIRTY_KEY, &true)?;
        }
        *self.current.write() = settings;
        self.apply_retention();
        Ok(())
    }
}

// ---- secrets ---------------------------------------------------------------

/// Where API keys live: the OS keychain on desktop, the Android Keystore or the
/// iOS Keychain on phones. Accounts are [`AiProvider::keychain_account`] names.
pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Option<String>;
    /// An empty `value` deletes the key.
    fn set(&self, account: &str, value: &str) -> AppResult<()>;
    /// Whether a key is stored. Implementations should avoid reading the secret
    /// itself when the platform can answer from attributes alone.
    fn has(&self, account: &str) -> bool {
        self.get(account).is_some()
    }
}

/// Keeps nothing. For tests and builds with no secure storage.
pub struct NoSecrets;

impl SecretStore for NoSecrets {
    fn get(&self, _account: &str) -> Option<String> {
        None
    }
    fn set(&self, _account: &str, _value: &str) -> AppResult<()> {
        Err(AppError::Settings("this build can't store API keys".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        Settings::default().validate().unwrap();
    }

    #[test]
    fn unknown_fields_and_missing_fields_still_load() {
        let settings: Settings = serde_json::from_str(r#"{"language":"ml","future_field":1}"#).unwrap();
        assert_eq!(settings.language, "ml");
        assert_eq!(settings.model, "small-q5_1");
    }

    #[test]
    fn same_shortcut_twice_is_rejected() {
        let mut settings = Settings::default();
        settings.command_shortcut = settings.dictate_shortcut.clone();
        assert!(settings.validate().is_err());
    }

    #[test]
    fn a_clashing_optional_shortcut_is_dropped_not_the_whole_settings() {
        let mut settings = Settings {
            language: "ml".into(),
            dictate_shortcut: "Meta+Shift+Space".into(),
            paste_last_shortcut: "Meta+Shift+Space".into(),
            note_shortcut: "F14".into(),
            ..Settings::default()
        };
        assert!(settings.validate().is_err());
        settings.repair_shortcuts();
        settings.validate().unwrap();
        assert_eq!(settings.dictate_shortcut, "Meta+Shift+Space");
        assert_eq!((settings.paste_last_shortcut.as_str(), settings.note_shortcut.as_str()), ("", "F14"));
        assert_eq!(settings.language, "ml");
    }

    #[test]
    fn save_and_reload() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let settings = SettingsStore::load(store.clone());
        let mut changed = settings.get();
        changed.language = "en".into();
        settings.save(changed).unwrap();
        assert_eq!(SettingsStore::load(store).get().language, "en");
    }
}

/// Keychain reads can be slow (and on macOS may prompt after a rebuild), so keys
/// are read once and cached in memory.
pub struct SecretCache {
    store: Arc<dyn SecretStore>,
    cache: parking_lot::Mutex<std::collections::HashMap<&'static str, Option<String>>>,
}

impl SecretCache {
    pub fn new(store: Arc<dyn SecretStore>) -> Self {
        Self { store, cache: Default::default() }
    }

    pub fn get(&self, provider: AiProvider) -> Option<String> {
        let account = provider.keychain_account();
        self.cache.lock().entry(account).or_insert_with(|| self.store.get(account)).clone()
    }

    /// Whether a key is stored, without reading (or caching) it.
    pub fn has(&self, provider: AiProvider) -> bool {
        self.store.has(provider.keychain_account())
    }

    /// Store (or, with an empty value, delete) the key and drop the cached copy.
    pub fn set(&self, provider: AiProvider, value: &str) -> AppResult<()> {
        self.store.set(provider.keychain_account(), value)?;
        self.forget(provider);
        Ok(())
    }

    pub fn forget(&self, provider: AiProvider) {
        self.cache.lock().remove(provider.keychain_account());
    }

    /// Same as [`get`](Self::get) for a secret that isn't an AI provider's (the speech server token).
    pub fn get_account(&self, account: &'static str) -> Option<String> {
        self.cache.lock().entry(account).or_insert_with(|| self.store.get(account)).clone()
    }

    pub fn has_account(&self, account: &'static str) -> bool {
        self.store.has(account)
    }

    pub fn set_account(&self, account: &'static str, value: &str) -> AppResult<()> {
        self.store.set(account, value)?;
        self.cache.lock().remove(account);
        Ok(())
    }
}
