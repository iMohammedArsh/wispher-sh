use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::mpsc::UnboundedSender;

use crate::controller::Controller;
use crate::input::{Binding, HotkeyAction, Matcher, Shortcut};
use crate::llm::{LlmClient, Polisher};
use crate::settings::{AiProvider, SecretCache, Settings, SettingsStore};
use crate::store::Store;
use crate::stt::Transcriber;
use crate::ui::TauriUi;

/// Everything the IPC commands need, managed by Tauri.
pub struct AppState {
    pub controller: Controller,
    pub store: Arc<Store>,
    pub settings: Arc<SettingsStore>,
    pub ui: Arc<TauriUi>,
    pub matcher: Arc<Mutex<Matcher>>,
    pub hotkey_error: Mutex<Option<String>>,
    /// Kept so `retry_hotkeys` can start the listener again after the user
    /// grants Accessibility, without restarting the app.
    pub recording: Arc<AtomicBool>,
    pub hotkey_tx: UnboundedSender<HotkeyAction>,
    /// Model downloads in progress, by model id, with the flag that cancels each.
    pub downloads: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub stt: Arc<dyn Transcriber>,
    /// The same engine as `stt`, kept to ask why the last dictation ran where it did.
    pub speech: Arc<crate::stt::Routed>,
    pub secrets: Arc<SecretCache>,
    pub account: Arc<crate::account::AccountState>,
}

impl AppState {
    pub fn apply_shortcuts(&self, settings: &Settings) {
        self.matcher.lock().set_bindings(bindings(settings));
    }

    pub fn warm_up(&self, model: &str) {
        let (stt, model) = (Arc::clone(&self.stt), model.to_string());
        std::thread::spawn(move || stt.warm_up(&model));
    }

    pub fn polisher_for(&self, settings: &Settings) -> Arc<dyn Polisher> {
        make_polisher(&self.secrets, settings)
    }
}

pub fn make_polisher(secrets: &SecretCache, settings: &Settings) -> Arc<dyn Polisher> {
    // Hams cloud takes the account's sign-in as its key; it is sent to Hams' own address only.
    let key = match settings.ai.provider {
        AiProvider::Hams => secrets.get_account(crate::account::SESSION_ACCOUNT),
        provider if provider.needs_key() => secrets.get(provider),
        _ => None,
    };
    Arc::new(Arc::new(LlmClient::new(settings.ai.clone(), key)))
}

pub fn bindings(settings: &Settings) -> Vec<(Binding, Shortcut)> {
    [
        (Binding::Dictate, &settings.dictate_shortcut),
        (Binding::Command, &settings.command_shortcut),
        (Binding::PasteLast, &settings.paste_last_shortcut),
        (Binding::HandsFree, &settings.hands_free_shortcut),
        (Binding::Note, &settings.note_shortcut),
    ]
    .into_iter()
    .filter_map(|(binding, text)| {
        let shortcut = Shortcut::parse(text).ok().filter(Shortcut::supported_here)?;
        Some((binding, shortcut))
    })
    .collect()
}
