//! IPC commands for the main window. Thin wrappers: real logic lives in the
//! store, settings, controller and platform modules.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::controller::{Input, Status};
use crate::insights::Wrap;
use hams_core::analytics::{self, Event, Feature};
use crate::error::{AppError, AppResult};
use crate::llm::styles::Style;
use crate::llm::{self, Backed, LlmClient, Polisher, Task};
use crate::mystyle;
use crate::rewrite;
use hams_core::voices;
use crate::notes::{self, NoteOptions};
use crate::settings::{AiProvider, Settings};
use crate::state::AppState;
use crate::store::{DictionaryEntry, HistoryItem, Note, Project, Snippet, Stats, Suggestion};
use crate::stt;
use crate::stt::models::{self, ModelStatus};
use crate::{platform, text};

#[derive(Serialize)]
#[cfg_attr(test, derive(specta::Type))]
pub struct SettingsView {
    settings: Settings,
    has_api_key: bool,
    platform: Platform,
    hotkey_error: Option<String>,
    hotkey_mode: platform::HotkeyMode,
    /// This build can send anonymous usage counts, so it is worth asking.
    usage_available: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(specta::Type))]
pub enum Platform {
    Macos,
    Windows,
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> SettingsView {
    let settings = state.settings.get();
    let has_api_key = state.secrets.has(settings.ai.provider);
    SettingsView {
        settings,
        has_api_key,
        platform: if cfg!(target_os = "macos") { Platform::Macos } else { Platform::Windows },
        hotkey_error: state.hotkey_error.lock().clone(),
        hotkey_mode: platform::hotkey_mode(),
        usage_available: hams_core::analytics::configured(),
    }
}

#[tauri::command]
pub fn save_settings(state: State<AppState>, settings: Settings) -> AppResult<()> {
    let previous = state.settings.get();
    let model_changed = previous.model != settings.model;
    state.settings.save(settings.clone())?;
    state.apply_shortcuts(&settings);
    if model_changed {
        state.warm_up(&settings.model);
    }
    Ok(())
}

/// The shortcut recorder: the next key or combination arrives as `shortcut-captured`.
#[tauri::command]
pub fn shortcut_capture_start(state: State<AppState>) {
    state.matcher.lock().begin_capture();
}

/// "Try your key": the dictation shortcut arrives as `shortcut-probe`, nothing is recorded.
#[tauri::command]
pub fn shortcut_probe_start(state: State<AppState>) {
    state.matcher.lock().begin_probe();
}

#[tauri::command]
pub fn shortcut_capture_stop(state: State<AppState>) {
    state.matcher.lock().end_capture();
}

#[tauri::command]
pub fn set_api_key(state: State<AppState>, provider: AiProvider, key: String) -> AppResult<()> {
    state.secrets.set(provider, &key)
}

#[tauri::command]
pub fn get_status(state: State<AppState>) -> Status {
    state.ui.last()
}

#[tauri::command]
pub fn dictation_toggle(state: State<AppState>) {
    state.controller.send(Input::Toggle);
}

/// Start a note, or finish the one being recorded. Without options, one like the last.
#[tauri::command]
pub fn note_toggle(state: State<AppState>, options: Option<NoteOptions>) {
    state.controller.send(Input::Note(options));
}

#[tauri::command]
pub fn system_audio_available() -> bool {
    platform::system_audio_supported()
}

/// What the last note was started with, for the start controls.
#[tauri::command]
pub fn note_options(state: State<'_, AppState>) -> AppResult<NoteOptions> {
    Ok(state.store.get_json(notes::OPTIONS_KEY)?.unwrap_or_default())
}

#[tauri::command]
pub fn note_set_project(app: AppHandle, state: State<'_, AppState>, id: i64, project_id: Option<i64>) -> AppResult<()> {
    state.store.set_note_project(id, project_id)?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

/// Write the summary again (or for the first time, for a note made with AI off).
#[tauri::command]
pub async fn note_summarize(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let note = state.store.note(id)?.ok_or_else(|| AppError::Other("that note is gone".into()))?;
    let polisher = state.polisher_for(&state.settings.get());
    if !polisher.enabled() {
        return Err(AppError::Polish("choose an AI provider in Settings → AI polish first".into()));
    }
    if !polisher.writes_summaries() {
        return Err(AppError::Polish("Hams cloud polish writes dictations and rewrites. Summaries and reports need your own AI provider in Settings → AI.".into()));
    }
    let projects: Option<Vec<String>> = note
        .project_id
        .is_none()
        .then(|| state.store.projects().map(|all| all.into_iter().map(|p| p.name).collect()))
        .transpose()?;
    let vocabulary = text::vocabulary(&state.store.dictionary()?);
    let summary = notes::summarize(
        polisher.as_ref(),
        &note.transcript,
        note.kind == "meeting",
        projects.as_deref(),
        &vocabulary,
    )
    .await?;
    let title = if summary.title.is_empty() { note.title } else { summary.title };
    state.store.set_note_summary(id, &title, &summary.body, &summary.project)?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

#[tauri::command]
pub fn projects(state: State<'_, AppState>) -> AppResult<Vec<Project>> {
    state.store.projects()
}

#[tauri::command]
pub fn project_add(app: AppHandle, state: State<'_, AppState>, name: String) -> AppResult<i64> {
    let id = state.store.add_project(&name)?;
    let _ = app.emit("data-changed", ());
    Ok(id)
}

#[tauri::command]
pub fn project_rename(app: AppHandle, state: State<'_, AppState>, id: i64, name: String) -> AppResult<()> {
    state.store.rename_project(id, &name)?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

#[tauri::command]
pub fn project_delete(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.store.delete_project(id)?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

#[tauri::command]
pub fn notes(state: State<'_, AppState>, query: Option<String>) -> AppResult<Vec<Note>> {
    state.store.notes(query.as_deref().unwrap_or(""))
}

#[tauri::command]
pub fn note_rename(app: AppHandle, state: State<'_, AppState>, id: i64, title: String) -> AppResult<()> {
    state.store.rename_note(id, &title)?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

/// Give a meeting's "Voice 1" a name.
#[tauri::command]
pub fn note_rename_speaker(app: AppHandle, state: State<'_, AppState>, id: i64, from: String, to: String) -> AppResult<()> {
    state.store.rename_speaker(id, &from, &to)?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

/// Whether meetings can be labelled by who speaks.
#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(specta::Type))]
pub struct VoicesStatus {
    pub installed: bool,
    pub download_mb: u32,
}

#[tauri::command]
pub fn voices_status() -> VoicesStatus {
    VoicesStatus { installed: voices::installed(), download_mb: voices::DOWNLOAD_MB }
}

/// The key of the voice models among the downloads, for [`cancel_model_download`].
const VOICES_DOWNLOAD: &str = "voices";

/// Fetch the two small models that tell voices apart. Progress comes as `model-progress`.
#[tauri::command]
pub async fn download_voices(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let mut downloads = state.downloads.lock();
        if downloads.contains_key(VOICES_DOWNLOAD) {
            return Err(AppError::Model("this model is already downloading".into()));
        }
        downloads.insert(VOICES_DOWNLOAD.into(), Arc::clone(&cancel));
    }
    let result = voices::download(cancel, |progress| {
        let _ = app.emit("model-progress", ModelProgress { id: VOICES_DOWNLOAD, progress });
    })
    .await;
    state.downloads.lock().remove(VOICES_DOWNLOAD);
    match result {
        Err(error) if models::was_cancelled(&error) => Ok(()),
        other => other,
    }
}

#[tauri::command]
pub fn note_delete(app: AppHandle, state: State<'_, AppState>, id: i64) -> AppResult<()> {
    state.store.delete_note(id)?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

#[tauri::command]
pub fn dictation_stop(state: State<AppState>) {
    state.controller.send(Input::Stop);
}

#[tauri::command]
pub fn dictation_cancel(state: State<AppState>) {
    state.controller.send(Input::Cancel);
}

#[tauri::command]
pub fn dictation_undo(state: State<AppState>) {
    state.controller.send(Input::Undo);
}

#[tauri::command]
pub fn list_microphones() -> Vec<String> {
    crate::audio::list_microphones()
}

#[tauri::command]
pub fn list_models() -> Vec<ModelStatus> {
    models::statuses(false)
}

#[derive(Clone, Serialize)]
#[cfg_attr(test, derive(specta::Type))]
pub struct ModelProgress<'a> {
    id: &'a str,
    progress: f32,
}

#[tauri::command]
pub async fn download_model(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        // Two writers on one .part file would corrupt it.
        let mut downloads = state.downloads.lock();
        if downloads.contains_key(&id) {
            return Err(AppError::Model("this model is already downloading".into()));
        }
        downloads.insert(id.clone(), Arc::clone(&cancel));
    }
    let emit_id = id.clone();
    let result = models::download_cancellable(&id, cancel, |progress| {
        let _ = app.emit("model-progress", ModelProgress { id: &emit_id, progress });
    })
    .await;
    state.downloads.lock().remove(&id);
    match result {
        Ok(_) => {
            if state.settings.get().model == id {
                state.warm_up(&id);
            }
            Ok(())
        }
        // Cancelling isn't a failure: the UI just goes back to "Download".
        Err(error) if models::was_cancelled(&error) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Stop a model download. What was received is kept, so downloading again resumes.
#[tauri::command]
pub fn cancel_model_download(state: State<AppState>, id: String) {
    if let Some(flag) = state.downloads.lock().get(&id) {
        flag.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn delete_model(id: String) -> AppResult<()> {
    models::delete(&id)
}

#[tauri::command]
pub fn history(state: State<AppState>, query: String, limit: Option<i64>) -> AppResult<Vec<HistoryItem>> {
    state.store.history(&query, limit.unwrap_or(200))
}

/// The newest dictations by time, pinned or not (Home's "Last dictation").
#[tauri::command]
pub fn history_recent(state: State<AppState>, limit: i64) -> AppResult<Vec<HistoryItem>> {
    state.store.recent_history(limit)
}

/// Saving an edit also learns from it (as suggestions the user can approve).
#[tauri::command]
pub fn history_update(state: State<AppState>, id: i64, text: String) -> AppResult<usize> {
    let before = state.store.history_text(id)?.unwrap_or_default();
    state.store.update_history_text(id, &text)?;
    let mut learned = 0;
    if state.settings.get().learn_from_edits {
        for (heard, correct) in text::learn_corrections(&before, &text) {
            state.store.add_suggestion(&heard, &correct)?;
            learned += 1;
        }
    }
    Ok(learned)
}

#[derive(Serialize)]
#[cfg_attr(test, derive(specta::Type))]
pub struct RestyleResult {
    text: String,
    polished: bool,
}

/// Rewrite a History item in another style and save it in place.
#[tauri::command]
pub async fn history_restyle(state: State<'_, AppState>, id: i64, style: Style) -> AppResult<RestyleResult> {
    let source = state.store.history_source(id)?.ok_or_else(|| AppError::Other("that dictation is gone".into()))?;
    let (settings, polisher) = restyler(&state, style)?;
    let dictionary = state.store.dictionary()?;
    let restyled = crate::controller::restyle(&source, style, &settings, &dictionary, polisher.as_ref()).await?;
    state.store.restyle_history(id, &restyled.text, style.id())?;
    analytics::track(&settings, &state.store, Event::Used(Feature::Rewrite));
    Ok(RestyleResult { text: restyled.text, polished: restyled.polished })
}

/// Run spoken text through a style without saving anything (the Styles screen's "Try it").
#[tauri::command]
pub async fn style_try(state: State<'_, AppState>, style: Style, text: String) -> AppResult<RestyleResult> {
    let (settings, polisher) = restyler(&state, style)?;
    let dictionary = state.store.dictionary()?;
    let restyled = crate::controller::restyle(&text, style, &settings, &dictionary, polisher.as_ref()).await?;
    Ok(RestyleResult { text: restyled.text, polished: restyled.polished })
}

/// The Rewrite page: a draft or rough notes written as a work message or a chat. It copies what
/// they typed and saved for that kind; without that, chats follow My style and work is plain,
/// because My style was learned from speech. Nothing is saved.
#[tauri::command]
pub async fn rewrite_pasted(state: State<'_, AppState>, text: String, work: bool) -> AppResult<String> {
    let learned = mystyle::guide(&state.settings.get()).is_some();
    let (mut settings, polisher) = if learned {
        style_ai(&state)?
    } else {
        let settings = mystyle::writing_settings(&state.store, state.settings.get(), backup_ai(&state));
        let polisher = state.polisher_for(&settings);
        (settings, polisher)
    };
    if !polisher.enabled() {
        return Err(AppError::Other("Rewrite needs AI. Choose one in Settings, under AI polish.".into()));
    }
    let samples = mystyle::writing_samples(&state.store);
    let own = if work { samples.work } else { samples.chat };
    let voice = if !own.trim().is_empty() {
        rewrite::Voice::Own(own)
    } else if work || !learned {
        rewrite::Voice::Plain
    } else {
        mystyle::add_examples(&state.store, &mut settings);
        mystyle::guide(&settings).map_or(rewrite::Voice::Plain, rewrite::Voice::Guide)
    };
    let vocabulary = crate::text::vocabulary(&state.store.dictionary()?);
    let written = rewrite::pasted(&text, &voice, work, vocabulary, polisher.as_ref()).await?;
    analytics::track(&settings, &state.store, Event::Used(Feature::Rewrite));
    Ok(written)
}

#[tauri::command]
pub fn writing_samples(state: State<AppState>) -> mystyle::WritingSamples {
    mystyle::writing_samples(&state.store)
}

#[tauri::command]
pub fn set_writing_samples(state: State<AppState>, samples: mystyle::WritingSamples) -> AppResult<()> {
    mystyle::set_writing_samples(&state.store, &samples)
}

#[tauri::command]
pub fn history_pin(state: State<AppState>, id: i64, pinned: bool) -> AppResult<()> {
    state.store.set_pinned(id, pinned)
}

#[tauri::command]
pub fn history_delete(state: State<AppState>, id: i64) -> AppResult<()> {
    state.store.delete_history(id)
}

#[tauri::command]
pub fn history_clear(state: State<AppState>) -> AppResult<()> {
    state.store.clear_history(true)
}

#[tauri::command]
pub fn stats(state: State<AppState>) -> AppResult<Stats> {
    state.store.stats()
}

#[tauri::command]
pub fn weekly_wrap(state: State<AppState>) -> AppResult<Wrap> {
    let spoken = hams_core::insights::spoken(&state.settings.get());
    Ok(state.store.insights(&spoken)?.wrap)
}

/// A setup screen was reached. Counted only if they said yes to usage counts.
#[tauri::command]
pub fn setup_step(state: State<AppState>, step: String) {
    if let Some(event) = Event::setup(&step) {
        analytics::track(&state.settings.get(), &state.store, event);
    }
}

#[tauri::command]
pub fn dictionary(state: State<AppState>) -> AppResult<Vec<DictionaryEntry>> {
    state.store.dictionary()
}

#[tauri::command]
pub fn dictionary_upsert(state: State<AppState>, term: String, replacement: Option<String>) -> AppResult<()> {
    state.store.upsert_dictionary(&term, replacement.as_deref(), "user")?;
    analytics::track(&state.settings.get(), &state.store, Event::Used(Feature::WordSaved));
    Ok(())
}

#[tauri::command]
pub fn dictionary_delete(state: State<AppState>, id: i64) -> AppResult<()> {
    state.store.delete_dictionary(id)
}

#[tauri::command]
pub fn suggestions(state: State<AppState>) -> AppResult<Vec<Suggestion>> {
    state.store.suggestions()
}

#[tauri::command]
pub fn suggestion_resolve(state: State<AppState>, id: i64, approve: bool) -> AppResult<()> {
    state.store.resolve_suggestion(id, approve)
}

#[tauri::command]
pub fn snippets(state: State<AppState>) -> AppResult<Vec<Snippet>> {
    state.store.snippets()
}

#[tauri::command]
pub fn snippet_upsert(state: State<AppState>, trigger: String, expansion: String) -> AppResult<()> {
    state.store.upsert_snippet(&trigger, &expansion)?;
    analytics::track(&state.settings.get(), &state.store, Event::Used(Feature::SnippetSaved));
    Ok(())
}

#[tauri::command]
pub fn snippet_delete(state: State<AppState>, id: i64) -> AppResult<()> {
    state.store.delete_snippet(id)
}

#[tauri::command]
pub fn copy_text(text: String) -> AppResult<()> {
    use crate::platform::Desktop;
    platform::NativeDesktop.copy(&text)
}

#[tauri::command]
pub fn permissions() -> platform::Permissions {
    platform::permissions()
}

#[tauri::command]
pub fn request_accessibility() -> bool {
    platform::request_accessibility()
}

/// Show the macOS microphone prompt now (during setup) instead of in the middle
/// of the first dictation. The UI polls `permissions` for the answer.
#[tauri::command]
pub fn request_microphone() {
    platform::request_microphone()
}

/// Start the keyboard listener again, for after the user granted Accessibility
/// (a listen-only tap can't be upgraded in place). A failed retry keeps the
/// old listener running; the error is only recorded when none is left.
#[tauri::command]
pub async fn retry_hotkeys(state: State<'_, AppState>) -> AppResult<platform::HotkeyMode> {
    if platform::hotkey_mode() != platform::HotkeyMode::Active {
        let (matcher, recording, tx) =
            (Arc::clone(&state.matcher), Arc::clone(&state.recording), state.hotkey_tx.clone());
        // Starting the tap waits for its thread, so keep it off the UI thread.
        let started = tauri::async_runtime::spawn_blocking(move || platform::start_hotkeys(matcher, recording, tx))
            .await
            .map_err(|e| AppError::Other(e.to_string()))?;
        match started {
            Ok(()) => *state.hotkey_error.lock() = None,
            Err(error) if platform::hotkey_mode() == platform::HotkeyMode::Off => {
                *state.hotkey_error.lock() = Some(error.to_string());
                return Err(error);
            }
            Err(error) => tracing::warn!("retrying the keyboard listener failed: {error}"),
        }
    } else {
        *state.hotkey_error.lock() = None;
    }
    Ok(platform::hotkey_mode())
}

/// Plain-text facts for a bug report, copied from Settings → Health. Only
/// structured state goes in: never dictated text, API keys, custom endpoints
/// or log lines (errors can echo provider responses).
fn diagnostic_text(
    version: &str,
    settings: &Settings,
    model_installed: bool,
    has_api_key: bool,
    permissions: &platform::Permissions,
    hotkey_error: Option<&str>,
) -> String {
    let yes = |b: bool| if b { "yes" } else { "no" };
    let mut lines = vec![
        format!("Hams {version} on {} ({})", std::env::consts::OS, std::env::consts::ARCH),
        format!("Speech model: {} (downloaded: {})", settings.model, yes(model_installed)),
        match settings.speech.engine {
            crate::settings::SpeechEngine::Local => "Speech engine: this computer".to_string(),
            crate::settings::SpeechEngine::Cloud => "Speech engine: Hams cloud".to_string(),
            crate::settings::SpeechEngine::Auto => "Speech engine: automatic".to_string(),
            crate::settings::SpeechEngine::Remote => {
                format!("Speech engine: hosted server (falls back to this computer: {})", yes(settings.speech.fallback_local))
            }
        },
        format!("Language: {}", settings.language),
        format!("Delivery: {:?}", settings.delivery),
        format!("AI polish: {:?} (key saved: {})", settings.ai.provider, yes(has_api_key)),
        format!("Shortcut listener: {:?}", permissions.hotkeys),
        format!("Writing rules: {}", crate::rules::version()),
    ];
    if permissions.applicable {
        lines.push(format!("Accessibility: {}", yes(permissions.accessibility)));
        lines.push(format!("Microphone: {:?}", permissions.microphone));
        lines.push(format!("Call audio for meetings: {}", if permissions.system_audio { "available" } else { "needs macOS 14.2" }));
    }
    if let Some(error) = hotkey_error {
        lines.push(format!("Shortcut error: {error}"));
    }
    lines.join("\n")
}

#[tauri::command]
pub fn diagnostic_report(app: AppHandle, state: State<AppState>) -> String {
    let settings = state.settings.get();
    let installed = models::statuses(false).iter().any(|m| m.info.id == settings.model && m.installed);
    let has_key = state.secrets.has(settings.ai.provider);
    let version = app.package_info().version.to_string();
    diagnostic_text(&version, &settings, installed, has_key, &platform::permissions(), state.hotkey_error.lock().as_deref())
}

/// The contact printed on both privacy pages.
const SUPPORT_EMAIL: &str = "wuslateam@gmail.com";

/// Percent-encode for a `mailto:` link (letters, digits and `-_.~` stay as they are).
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Hand a path or link to the system's default app. Only ever called with a folder Hams made
/// or a `mailto:` link it built, never with text that came from a dictation.
fn open_in_system(target: &str) -> AppResult<()> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|e| AppError::Other(format!("Hams couldn't open that: {e}")))
    }
    #[cfg(target_os = "windows")]
    {
        platform::open_in_system(target)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = target;
        Err(AppError::Other("This isn't available on this system yet.".into()))
    }
}

/// Save everything Hams keeps of what the person said or wrote into Downloads and show it in
/// Finder or Explorer. Returns the file's path.
#[tauri::command]
pub fn export_data(state: State<AppState>, json: bool) -> AppResult<String> {
    let text = state.store.export(json)?;
    let dir = dirs::download_dir().ok_or_else(|| AppError::Other("Hams couldn't find your Downloads folder.".into()))?;
    let (stem, ext) = (format!("Hams export {}", state.store.today()?), if json { "json" } else { "md" });
    // Never replace a file that is already there.
    let path = (0..100)
        .map(|n| dir.join(if n == 0 { format!("{stem}.{ext}") } else { format!("{stem} ({n}).{ext}") }))
        .find(|p| !p.exists())
        .ok_or_else(|| AppError::Other("Too many exports in Downloads already.".into()))?;
    write_private(&path, text.as_bytes())?;
    let shown = path.to_string_lossy().into_owned();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(&path).spawn();
    #[cfg(target_os = "windows")]
    platform::reveal(&path);
    Ok(shown)
}

/// It holds dictations, so only the owner may read it.
fn write_private(path: &std::path::Path, bytes: &[u8]) -> AppResult<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)?;
    Ok(())
}

/// Delete history, notes, words, snippets, saved keys and downloaded speech models.
#[tauri::command]
pub fn erase_everything(app: AppHandle, state: State<AppState>) -> AppResult<()> {
    let outcome = hams_core::data::erase_everything(&state.store, &state.secrets, &hams_core::paths::models_dir());
    // What was learned from those words goes too, here and (at the next sync) with the account.
    let forgot = mystyle::forget(&state.store, &state.settings);
    let _ = app.emit("data-changed", ());
    outcome?;
    forgot
}

// ---- my style --------------------------------------------------------------------------------

/// Their own AI, other than Hams cloud: what My style asks once Hams cloud is used up.
fn backup_ai(state: &AppState) -> bool {
    let provider = state.settings.get().ai.provider;
    !matches!(provider, AiProvider::Off | AiProvider::Hams) && (!provider.needs_key() || state.secrets.has(provider))
}

/// What writes My style: Hams cloud, and their own AI only once its daily limit is used up.
fn style_ai(state: &AppState) -> AppResult<(Settings, Arc<dyn Polisher>)> {
    let own = state.settings.get();
    let settings = mystyle::style_settings(&state.store, own.clone())
        .ok_or_else(|| AppError::Other(mystyle::SAY_YES_FIRST.into()))?;
    let mut polisher = state.polisher_for(&settings);
    if backup_ai(state) {
        polisher = Arc::new(Backed { first: polisher, backup: state.polisher_for(&own) });
    }
    Ok((settings, polisher))
}

/// A rewrite the person asked for. Mine is written like My style, so it needs no key.
/// Dictations don't go through here.
fn restyler(state: &AppState, style: Style) -> AppResult<(Settings, Arc<dyn Polisher>)> {
    let settings = state.settings.get();
    if style == Style::Mine && mystyle::guide(&settings).is_some() {
        let (mut settings, polisher) = style_ai(state)?;
        mystyle::add_examples(&state.store, &mut settings);
        return Ok((settings, polisher));
    }
    let polisher = state.polisher_for(&settings);
    Ok((settings, polisher))
}

/// Words Hams cloud has written for this account, in a 5-hour session and a week (the same for
/// every device on it). With `refresh` it asks Hams cloud (if that can't answer, the last numbers
/// come back); without, only the last numbers. `None` before the first look, or signed out.
#[tauri::command]
pub async fn cloud_usage(state: State<'_, AppState>, refresh: bool) -> AppResult<Option<crate::cloud_usage::CloudUsage>> {
    let Some(account) = state.account.account() else { return Ok(None) };
    let kept = crate::cloud_usage::cached(&state.store, &account.id);
    if !refresh {
        return Ok(kept);
    }
    match crate::cloud_usage::fetch(&state.store, &state.secrets, &account.id).await {
        Ok(usage) => Ok(Some(usage)),
        Err(_) if kept.is_some() => Ok(kept),
        Err(error) => Err(error),
    }
}

/// Empty this account's Hams cloud meters. The server refuses every account that isn't on its
/// list for testing.
#[tauri::command]
pub async fn cloud_usage_reset(state: State<'_, AppState>) -> AppResult<crate::cloud_usage::CloudUsage> {
    let Some(account) = state.account.account() else {
        return Err(AppError::Other(crate::controller::SIGN_IN_FIRST.into()));
    };
    crate::cloud_usage::reset(&state.store, &state.secrets, &account.id).await
}

/// How far Hams has got with learning how the person writes.
#[tauri::command]
pub fn my_style(state: State<'_, AppState>) -> AppResult<mystyle::StyleView> {
    mystyle::view(&state.store, &state.settings.get(), backup_ai(&state))
}

/// The person said yes to Hams cloud for My style.
#[tauri::command]
pub fn use_hams_for_style(state: State<'_, AppState>) -> AppResult<()> {
    mystyle::allow_hams(&state.store)
}

/// Study the kept messages and write the style guide. The person must have said yes first
/// (`style_study`). A handful of messages, with addresses, links and long numbers hidden, go to
/// their chosen AI; only the guide is kept, and sent to their account.
#[tauri::command]
pub async fn study_style(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    if state.account.account().is_none() {
        return Err(AppError::Other(crate::controller::SIGN_IN_FIRST.into()));
    }
    // The study picks its own messages: the examples are for rewrites.
    let (_, polisher) = style_ai(&state)?;
    mystyle::study(&state.store, &state.settings, polisher.as_ref()).await?;
    analytics::track(&state.settings.get(), &state.store, Event::Used(Feature::MyStyleMade));
    let _ = app.emit("data-changed", ());
    // Send it to the account now; the next sync does it if this can't.
    if let Err(error) = mystyle::sync(&state.store, &state.settings, &state.account).await {
        tracing::debug!("My style wasn't sent to the account yet: {error}");
    }
    Ok(())
}

/// The person's own edit of the guide; empty removes it.
#[tauri::command]
pub fn edit_style_guide(app: AppHandle, state: State<'_, AppState>, text: String) -> AppResult<()> {
    mystyle::edit_guide(&state.store, &state.settings, &text)?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

/// Forget how the person writes: the kept messages, the numbers and the guide, here and (at the
/// next sync) with the account.
#[tauri::command]
pub fn forget_style(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    mystyle::forget(&state.store, &state.settings)?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

#[tauri::command]
pub fn open_logs_folder() -> AppResult<()> {
    open_in_system(&hams_core::paths::logs_dir().to_string_lossy())
}

/// Open a new email to support with the diagnostic report in it. The person reads and sends
/// it themselves: nothing is uploaded by Hams. The report holds state only (see
/// `diagnostic_text`), never dictated text, keys or log lines.
#[tauri::command]
pub fn report_problem(app: AppHandle, state: State<AppState>) -> AppResult<()> {
    let report = diagnostic_report(app, state);
    let body = format!("What happened? (Please describe it here.)\n\n\n---- Hams diagnostic report (state only) ----\n{report}\n");
    let link = format!("mailto:{SUPPORT_EMAIL}?subject={}&body={}", percent_encode("Hams problem report"), percent_encode(&body));
    open_in_system(&link)
}

/// Relaunch Hams (the last resort when macOS still hasn't applied a permission).
#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.restart();
}

#[tauri::command]
pub fn open_permission_settings(kind: String) {
    platform::open_permission_settings(&kind)
}

#[derive(Serialize)]
#[cfg_attr(test, derive(specta::Type))]
pub struct StyleInfo {
    id: Style,
    label: &'static str,
    prompt: String,
    polish: bool,
}

#[tauri::command]
pub fn rules_version() -> u64 {
    crate::rules::version()
}

#[tauri::command]
pub fn styles() -> Vec<StyleInfo> {
    Style::ALL
        .iter()
        .map(|s| StyleInfo { id: *s, label: s.label(), prompt: s.default_prompt(), polish: s.polish_by_default() })
        .collect()
}

#[tauri::command]
pub fn recent_apps(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    state.store.recent_apps(20)
}

#[tauri::command]
pub fn default_ai_model(provider: AiProvider) -> &'static str {
    LlmClient::default_model(provider)
}

/// Send a sample sentence through the configured provider so the user can check
/// their key and model before relying on them.
/// What the local Ollama has installed, for Settings → AI polish. The error says
/// why it couldn't be reached (not running, wrong address) in words to show as is.
#[tauri::command]
pub async fn ollama_models(state: State<'_, AppState>) -> AppResult<Vec<String>> {
    llm::ollama::installed_models(&state.settings.get().ai.base_url).await
}

#[tauri::command]
pub async fn test_ai(state: State<'_, AppState>) -> AppResult<String> {
    let polisher: Arc<dyn Polisher> = state.polisher_for(&state.settings.get());
    if !polisher.enabled() {
        return Err(AppError::Polish("choose a provider first".into()));
    }
    polisher
        .run(llm::Request {
            task: Task::Polish { transcript: "um so this is a quick test of the the hams formatter does it work".into() },
            style_prompt: String::new(),
            vocabulary: vec!["Hams".into()],
        })
        .await
}

/// Save (or, when empty, remove) the speech server's token in the OS keychain.
#[tauri::command]
pub fn set_speech_token(state: State<AppState>, token: String) -> AppResult<()> {
    state.secrets.set_account(stt::remote::TOKEN_ACCOUNT, token.trim())
}

#[derive(Serialize)]
#[cfg_attr(test, derive(specta::Type))]
pub struct SpeechStatus {
    has_token: bool,
    /// Set when the last dictation ran on this computer because the server couldn't be reached.
    fallback_note: Option<String>,
}

#[tauri::command]
pub fn speech_status(state: State<AppState>) -> SpeechStatus {
    SpeechStatus { has_token: state.secrets.has_account(stt::remote::TOKEN_ACCOUNT), fallback_note: state.speech.note() }
}

#[derive(Serialize)]
#[cfg_attr(test, derive(specta::Type))]
pub struct SpeechProbe {
    millis: u64,
    endpoint: String,
}

/// "Test connection": sends one second of silence to the address as typed (not yet
/// saved) with the typed token, or the saved one when the field is empty.
#[tauri::command]
pub async fn test_speech_server(state: State<'_, AppState>, url: String, model: String, token: Option<String>) -> AppResult<SpeechProbe> {
    let token = token.filter(|t| !t.trim().is_empty()).or_else(|| state.secrets.get_account(stt::remote::TOKEN_ACCOUNT));
    let timeout = std::time::Duration::from_millis(state.settings.get().speech.remote_timeout_ms);
    let model = if model.trim().is_empty() { "whisper-1".to_string() } else { model.trim().to_string() };
    let config = stt::remote::RemoteConfig { url, token, model, timeout };
    let probe = tauri::async_runtime::spawn_blocking(move || stt::remote::probe(config))
        .await
        .map_err(|e| AppError::Transcription(e.to_string()))??;
    Ok(SpeechProbe { millis: probe.millis, endpoint: probe.endpoint })
}

#[tauri::command]
pub fn autostart_enabled(app: AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> AppResult<()> {
    use tauri_plugin_autostart::ManagerExt;
    let manager = app.autolaunch();
    if enabled { manager.enable() } else { manager.disable() }.map_err(|e| AppError::Settings(e.to_string()))
}

#[tauri::command]
pub fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> AppResult<Option<crate::updater::UpdateInfo>> {
    crate::updater::check(&app).await
}

/// Downloads, verifies and installs the update found by the last check, then restarts Hams.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> AppResult<()> {
    crate::updater::install(&app).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mailto_body_is_encoded() {
        assert_eq!(percent_encode("a b&c=d\n"), "a%20b%26c%3Dd%0A");
        assert_eq!(percent_encode("Ün"), "%C3%9Cn");
    }

    #[test]
    fn the_diagnostic_report_has_state_but_no_secrets() {
        let mut settings = Settings::default();
        settings.ai.base_url = "https://private.example.com/v1".into();
        let permissions = platform::permissions();
        let report = diagnostic_text("1.2.3", &settings, true, true, &permissions, Some("tap failed"));
        assert!(report.starts_with("Hams 1.2.3 on "));
        assert!(report.contains(&format!("Speech model: {} (downloaded: yes)", settings.model)));
        assert!(report.contains("(key saved: yes)"));
        assert!(report.contains("Shortcut error: tap failed"));
        assert!(!report.contains("private.example.com"), "custom endpoints stay out of the report");
    }
}
