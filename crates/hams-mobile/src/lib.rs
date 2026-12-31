//! The Hams engine for phones, exposed to Kotlin and Swift through UniFFI.
//!
//! The phone app implements [`Host`] (microphone, the text field under the
//! keyboard, UI updates) and [`SecretVault`] (API keys), then drives one
//! [`HamsEngine`]. Everything else (transcription, clean-up, dictionary, styles,
//! AI polish, history) is the same `hams-core` the desktop app runs, so a
//! dictation comes out the same on every device.
//!
//! Threading: methods marked "blocking" do disk or network work; call them off
//! the UI thread. [`Host`] callbacks arrive on engine threads; marshal UI work
//! to the main thread on the platform side.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;

use hams_core::analytics;
use hams_core::account::{self, AccountError, AccountState, ThisDevice};
use hams_core::audio::push::MicControl;
use hams_core::audio::PushRecorder;
use hams_core::controller::{self, Controller, Deps, Input, Recorder, Ui};
use hams_core::desktop::{AppTarget, Delivered, Desktop};
use hams_core::error::{AppError, AppResult};
use hams_core::input::{Binding, HotkeyAction};
use hams_core::llm::styles::Style;
use hams_core::llm::{self, LlmClient, Polisher, Task};
use hams_core::mystyle::Wrote;
use hams_core::notes::{self, NoteOptions};
use hams_core::voices;
use hams_core::rules;
use hams_core::settings::{AiProvider, DeliveryMode, SecretCache, SecretStore, Settings, SettingsStore, SpeechEngine};
use hams_core::store::Store;
use hams_core::stt::{self, languages, models, Routed, Transcriber};
use hams_core::text;

mod field;
mod logging;

pub use field::FieldKind;
use field::{correction, format_for_field, join, tail, utf16_len};

uniffi::setup_scaffolding!();

// ---- errors -----------------------------------------------------------------------

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum HamsError {
    /// Every failure carries a sentence that can be shown to the user as is.
    /// (Named `reason`: `message` would clash with Kotlin's Throwable.message.)
    #[error("{reason}")]
    Failed { reason: String },
}

impl From<AppError> for HamsError {
    fn from(error: AppError) -> Self {
        HamsError::Failed { reason: error.user_message() }
    }
}

impl From<serde_json::Error> for HamsError {
    fn from(error: serde_json::Error) -> Self {
        HamsError::Failed { reason: format!("Bad data: {error}") }
    }
}

impl From<AccountError> for HamsError {
    fn from(error: AccountError) -> Self {
        HamsError::Failed { reason: error.to_string() }
    }
}

fn failed(message: impl Into<String>) -> HamsError {
    HamsError::Failed { reason: message.into() }
}

type Result<T> = std::result::Result<T, HamsError>;

// ---- records shared with the phone ------------------------------------------------------

/// The text field the keyboard is attached to.
#[derive(Debug, Clone, uniffi::Record)]
pub struct FieldInfo {
    /// Changes every time the keyboard attaches to a field. 0 = no field.
    pub token: u64,
    /// Android package or iOS bundle id of the app that owns the field.
    pub package: String,
    /// Human-readable app name ("WhatsApp"), for history and per-app styles.
    pub app_name: String,
    pub kind: FieldKind,
    /// The field asked for nothing to be remembered (Android's "no personalized
    /// learning", set by private browser tabs).
    #[uniffi(default = false)]
    pub private: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Phase {
    Idle,
    Recording,
    Transcribing,
    Polishing,
    Delivering,
    Done,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DictationKind {
    Dictate,
    /// Speak an instruction that rewrites the selected text.
    Command,
    Note,
}

/// What the keyboard should show. Mirrors `controller::Status`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DictationStatus {
    pub phase: Phase,
    pub kind: DictationKind,
    /// Hands-free (double-tap or tap-to-toggle) instead of hold-to-talk.
    pub locked: bool,
    /// Unix ms when recording started, for the timer.
    pub started_at: i64,
    pub message: Option<String>,
    /// The written text, on Done.
    pub text: Option<String>,
    pub app: Option<String>,
    /// Live preview is on for this recording.
    pub preview: bool,
    /// On an error: the recording is still here, and `retry()` would send it once more.
    pub can_retry: bool,
    /// The note being recorded or written is a meeting.
    pub meeting: bool,
}

impl From<&controller::Status> for DictationStatus {
    fn from(status: &controller::Status) -> Self {
        use controller::{Kind, Phase as P};
        DictationStatus {
            phase: match status.phase {
                P::Idle => Phase::Idle,
                P::Recording => Phase::Recording,
                P::Transcribing => Phase::Transcribing,
                P::Polishing => Phase::Polishing,
                P::Delivering => Phase::Delivering,
                P::Done => Phase::Done,
                P::Error => Phase::Error,
            },
            kind: match status.kind {
                Kind::Dictate => DictationKind::Dictate,
                Kind::Command => DictationKind::Command,
                Kind::Note => DictationKind::Note,
            },
            locked: status.locked,
            started_at: status.started_at,
            message: status.message.clone(),
            text: status.text.clone(),
            app: status.app.clone(),
            preview: status.preview,
            can_retry: status.can_retry,
            meeting: status.meeting,
        }
    }
}

/// The newest dictation, for the keyboard's Heard / Written strip.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Dictation {
    pub id: i64,
    pub created_at: i64,
    /// What Whisper heard.
    pub raw: String,
    /// What was written.
    pub text: String,
    pub app: String,
    pub style: String,
}

/// What this phone tells the account server about itself.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DeviceDetails {
    /// The model ("Pixel 8"), not a name the owner chose.
    pub name: String,
    pub app_version: String,
    /// Debug builds only: an account server on the development computer.
    pub test_server: Option<String>,
    /// Debug builds only: Hams cloud speech on the development computer.
    pub test_cloud: Option<String>,
}

/// Only a server on this phone or the emulator's host computer can replace the real one.
fn account_server(test_server: Option<&str>) -> String {
    test_server
        .filter(|url| url.starts_with("http://10.0.2.2:") || url.starts_with("http://127.0.0.1:"))
        .map_or_else(account::api_url, str::to_string)
}

/// Which pad was pressed on the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Pad {
    Dictate,
    Command,
}

impl Pad {
    fn binding(self) -> Binding {
        match self {
            Pad::Dictate => Binding::Dictate,
            Pad::Command => Binding::Command,
        }
    }
}

// ---- what the phone implements ---------------------------------------------------------

/// The phone side: microphone, the text field, and UI updates.
#[uniffi::export(with_foreign)]
pub trait Host: Send + Sync {
    /// Open the microphone and start calling `push_audio`. False if it can't
    /// (no permission, or another app holds it).
    fn mic_start(&self) -> bool;
    fn mic_stop(&self);

    /// The field the keyboard is attached to right now.
    fn field(&self) -> FieldInfo;
    /// Up to `max_utf16` UTF-16 units just before the cursor.
    fn text_before_cursor(&self, max_utf16: u32) -> String;
    /// The selected text, or empty.
    fn selected_text(&self) -> String;
    /// The whole field's text where readable (for learning from edits), or empty.
    fn field_text(&self) -> String;
    /// Insert `text` at the cursor of the field with `token`. False if that
    /// field is no longer attached.
    fn commit(&self, token: u64, text: String) -> bool;
    /// Delete `count` UTF-16 units before the cursor of the field with `token`.
    fn delete_before_cursor(&self, token: u64, count: u32) -> bool;
    fn copy(&self, text: String);

    fn on_status(&self, status: DictationStatus);
    /// Microphone level 0..1 while recording, several times a second.
    fn on_level(&self, level: f32);
    /// Live preview text while recording (when enabled).
    fn on_partial(&self, text: String);
    /// The transcript so far of the meeting or voice note being recorded.
    fn on_note_progress(&self, text: String);
    /// History, the dictionary or settings changed.
    fn on_data_changed(&self);
    /// Someone signed in or out, or the account's details changed.
    fn on_account_changed(&self);
    /// Engine log lines (level: 1 error … 5 trace).
    fn log(&self, level: u8, message: String);
}

/// Secure storage for API keys (Android Keystore, iOS Keychain).
#[uniffi::export(with_foreign)]
pub trait SecretVault: Send + Sync {
    fn get(&self, account: String) -> Option<String>;
    /// An empty value deletes the key. False if it couldn't be saved.
    fn set(&self, account: String, value: String) -> bool;
}

/// Progress of a model download.
#[uniffi::export(with_foreign)]
pub trait DownloadListener: Send + Sync {
    /// 0..1
    fn on_progress(&self, fraction: f32);
}

// ---- adapters from the phone to hams-core's seams ----------------------------------------------

struct HostMic(Arc<dyn Host>);

impl MicControl for HostMic {
    fn start(&self, _device: Option<&str>) -> AppResult<()> {
        // A phone has one microphone to use; the system decides which.
        if self.0.mic_start() {
            Ok(())
        } else {
            // The host can't say why: no permission, or another app (a call, a recorder) has the mic.
            Err(AppError::Permission(
                "Hams couldn't open the microphone. Allow it in the Hams app, and close any app that's recording.".into(),
            ))
        }
    }
    fn stop(&self) {
        self.0.mic_stop()
    }
}

struct HostUi {
    host: Arc<dyn Host>,
    /// A meeting or voice note is being recorded or written.
    noting: Arc<AtomicBool>,
}

impl Ui for HostUi {
    fn status(&self, status: &controller::Status) {
        let mut out = DictationStatus::from(status);
        // A discarded note ends on a plain "idle": it is still the note's.
        if out.phase == Phase::Idle && self.noting.load(std::sync::atomic::Ordering::SeqCst) {
            out.kind = DictationKind::Note;
        }
        if out.kind == DictationKind::Note {
            let going = matches!(out.phase, Phase::Recording | Phase::Transcribing | Phase::Polishing);
            self.noting.store(going, std::sync::atomic::Ordering::SeqCst);
        }
        self.host.on_status(out);
    }
    fn level(&self, level: f32) {
        self.host.on_level(level);
    }
    fn partial(&self, text: &str) {
        self.host.on_partial(text.to_string());
    }
    fn note_progress(&self, text: &str) {
        self.host.on_note_progress(text.to_string());
    }
    fn data_changed(&self) {
        self.host.on_data_changed();
    }
}

struct VaultSecrets(Arc<dyn SecretVault>);

impl SecretStore for VaultSecrets {
    fn get(&self, account: &str) -> Option<String> {
        self.0.get(account.to_string()).filter(|s| !s.is_empty())
    }
    fn set(&self, account: &str, value: &str) -> AppResult<()> {
        if self.0.set(account.to_string(), value.trim().to_string()) {
            Ok(())
        } else {
            Err(AppError::Settings("the key couldn't be saved on this phone".into()))
        }
    }
}

/// What the keyboard last inserted, so Undo and Rewrite can find it again.
#[derive(Debug, Clone)]
struct LastCommit {
    token: u64,
    text: String,
    /// Typed into a private field, so it isn't in history.
    private: bool,
}

/// What Hams put into boxes lately, by field, so My style learns only what the person typed.
/// Held in memory, never written down.
#[derive(Default)]
struct Written(Mutex<Vec<(u64, std::time::Instant, Wrote)>>);

/// A message is sent within this long of Hams writing into it, or never.
const WRITTEN_FOR: std::time::Duration = std::time::Duration::from_secs(30 * 60);
const WRITTEN_MOST: usize = 20;

impl Written {
    fn add(&self, token: u64, text: &str, styled: bool, part: bool) {
        let mut all = self.0.lock();
        all.retain(|(_, at, _)| at.elapsed() < WRITTEN_FOR);
        all.push((token, std::time::Instant::now(), Wrote { text: text.trim().to_string(), styled, part }));
        let over = all.len().saturating_sub(WRITTEN_MOST);
        all.drain(..over);
    }

    /// Words about to be rewritten aren't judged any more: only the new version is.
    fn replaced(&self, token: u64, before: &str) {
        for (of, _, piece) in self.0.lock().iter_mut() {
            if *of == token && before.contains(&piece.text) {
                piece.styled = false;
            }
        }
    }

    /// A rewrite was undone. Returns whether it was one that counts towards the score.
    fn undone(&self, token: u64, text: &str) -> bool {
        let mut all = self.0.lock();
        let found = all.iter().rposition(|(of, _, piece)| *of == token && piece.text == text.trim());
        found.is_some_and(|at| all.remove(at).2.styled)
    }

    /// Everything put into the box `token`, newest first, forgotten as it is handed over.
    fn take(&self, token: u64) -> Vec<Wrote> {
        let mut all = self.0.lock();
        all.retain(|(_, at, _)| at.elapsed() < WRITTEN_FOR);
        let (theirs, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(of, _, _)| *of == token);
        *all = rest;
        theirs.into_iter().rev().map(|(_, _, piece)| piece).collect()
    }
}

/// The text field as the controller's [`Desktop`]: "frontmost app" is the
/// field's app, and delivering means inserting at the cursor.
struct PhoneField {
    host: Arc<dyn Host>,
    last: Arc<Mutex<Option<LastCommit>>>,
    written: Arc<Written>,
    /// "Type while I speak": what the running dictation has typed into the field so far.
    streamed: Mutex<Option<Streamed>>,
    /// The newest dictation whose typed sentences were taken back: it types no more.
    retracted: std::sync::atomic::AtomicU64,
}

/// Sentences of one dictation typed into a field before the dictation is finished.
struct Streamed {
    token: u64,
    /// The two characters before the cursor when the first sentence went in, so the final text
    /// is joined (space, capital) exactly as a text written all at once would be.
    context: String,
    /// Everything typed so far, as committed.
    typed: String,
}

/// How much of the typed text is compared with the field before it is changed. The end of it is
/// enough to know the cursor is still where the text was left.
const VERIFY_CHARS: usize = 200;

impl Streamed {
    /// Is the typed text still right before the cursor of the field with `token`? Moving the
    /// cursor, editing the text or changing the field all say no, and then nothing is changed.
    fn still_there(&self, host: &dyn Host, field: &FieldInfo) -> bool {
        if field.token != self.token || field.kind == FieldKind::Password {
            return false;
        }
        let end = tail(&self.typed, VERIFY_CHARS);
        host.text_before_cursor(utf16_len(end)) == end
    }
}

impl PhoneField {
    /// The dictation was typed sentence by sentence; now `text` is the finished version. Change only
    /// what differs. If the user has moved on, leave what they have and copy the finished text.
    fn finish_streamed(&self, run: Streamed, text: &str, token: u64, field: &FieldInfo, target: Option<&AppTarget>) -> Delivered {
        let copy = |this: &Self| {
            this.host.copy(text.to_string());
            Delivered::Copied
        };
        if token != run.token || !run.still_there(self.host.as_ref(), field) {
            return copy(self);
        }
        let joined = join(&run.context, &format_for_field(field.kind, text), field.kind);
        let (delete, insert) = correction(&run.typed, &joined);
        if delete > 0 && !self.host.delete_before_cursor(token, delete) {
            return copy(self);
        }
        if !insert.is_empty() && !self.host.commit(token, insert) {
            return copy(self);
        }
        let private = target.is_some_and(|t| t.private);
        self.written.add(token, &joined, false, false);
        *self.last.lock() = Some(LastCommit { token, text: joined, private });
        Delivered::Pasted
    }

    fn target(field: &FieldInfo) -> Option<AppTarget> {
        (field.token != 0).then(|| AppTarget {
            pid: 0,
            id: field.package.clone(),
            name: if field.app_name.is_empty() { field.package.clone() } else { field.app_name.clone() },
            // On phones the "window" is the field: its token.
            window: field.token as isize,
            private: field.private,
        })
    }
}

impl Desktop for PhoneField {
    fn frontmost(&self) -> Option<AppTarget> {
        Self::target(&self.host.field())
    }

    fn deliver(&self, text: &str, target: Option<&AppTarget>, _mode: DeliveryMode) -> AppResult<Delivered> {
        let field = self.host.field();
        let token = target.map(|t| t.window as u64).unwrap_or(field.token);
        // Sentences already typed while speaking: correct them in place.
        if let Some(run) = self.streamed.lock().take() {
            return Ok(self.finish_streamed(run, text, token, &field, target));
        }
        // The user moved to another field (or closed the keyboard) while this
        // was being transcribed: never type into the wrong place.
        if token == 0 || field.token != token || field.kind == FieldKind::Password {
            self.host.copy(text.to_string());
            return Ok(Delivered::Copied);
        }
        let shaped = format_for_field(field.kind, text);
        let before = self.host.text_before_cursor(2);
        let joined = join(&before, &shaped, field.kind);
        if self.host.commit(token, joined.clone()) {
            let private = target.is_some_and(|t| t.private);
            self.written.add(token, &joined, false, false);
            *self.last.lock() = Some(LastCommit { token, text: joined, private });
            Ok(Delivered::Pasted)
        } else {
            self.host.copy(text.to_string());
            Ok(Delivered::Copied)
        }
    }

    fn stream_piece(&self, session: u64, target: Option<&AppTarget>, piece: &str) -> bool {
        let Some(target) = target.filter(|t| !t.private) else { return false };
        if session <= self.retracted.load(std::sync::atomic::Ordering::SeqCst) {
            return false;
        }
        let field = self.host.field();
        let token = target.window as u64;
        // Plain text and chat boxes only: an address or a number is written once, whole.
        if token == 0 || field.token != token || !matches!(field.kind, FieldKind::Text | FieldKind::ShortText) {
            return false;
        }
        let mut run = self.streamed.lock();
        let before = match run.as_ref() {
            // Replacing a selection can't be taken back, so a selection is typed over only at the end.
            None if !self.host.selected_text().is_empty() => return false,
            None => self.host.text_before_cursor(2),
            Some(run) if !run.still_there(self.host.as_ref(), &field) => return false,
            Some(_) => self.host.text_before_cursor(2),
        };
        let typed = join(&before, &format_for_field(field.kind, piece), field.kind);
        if typed.is_empty() || !self.host.commit(token, typed.clone()) {
            return false;
        }
        match run.as_mut() {
            Some(run) => run.typed.push_str(&typed),
            None => *run = Some(Streamed { token, context: before, typed }),
        }
        true
    }

    fn stream_retract(&self, session: u64, _target: Option<&AppTarget>) {
        self.retracted.fetch_max(session, std::sync::atomic::Ordering::SeqCst);
        let Some(run) = self.streamed.lock().take() else { return };
        let field = self.host.field();
        // Only when nothing has moved: never delete text that might not be ours.
        if run.still_there(self.host.as_ref(), &field) {
            self.host.delete_before_cursor(run.token, utf16_len(&run.typed));
        }
    }

    fn copy(&self, text: &str) -> AppResult<()> {
        self.host.copy(text.to_string());
        Ok(())
    }

    fn selected_text(&self, _target: Option<&AppTarget>, _allow_copy_fallback: bool) -> Option<String> {
        Some(self.host.selected_text()).filter(|s| !s.trim().is_empty())
    }

    fn field_text(&self, target: &AppTarget) -> Option<String> {
        let field = self.host.field();
        if field.token != target.window as u64 || field.kind == FieldKind::Password {
            return None;
        }
        Some(self.host.field_text()).filter(|s| !s.is_empty())
    }
}

fn make_polisher(secrets: &SecretCache, settings: &Settings, cloud_url: &str) -> Arc<dyn Polisher> {
    // Hams cloud takes the account's sign-in as its key; it is sent to Hams' own address only.
    let key = match settings.ai.provider {
        AiProvider::Hams => secrets.get_account(account::SESSION_ACCOUNT),
        provider if provider.needs_key() => secrets.get(provider),
        _ => None,
    };
    Arc::new(Arc::new(LlmClient::new(settings.ai.clone(), key).with_cloud_url(cloud_url.to_string())))
}

#[cfg(feature = "local-stt")]
fn transcriber() -> Arc<dyn Transcriber> {
    Arc::new(hams_core::stt::WhisperEngine::new())
}

#[cfg(not(feature = "local-stt"))]
fn transcriber() -> Arc<dyn Transcriber> {
    struct Unavailable;
    impl Transcriber for Unavailable {
        fn transcribe(&self, _: &[f32], _: &hams_core::stt::SttRequest) -> AppResult<String> {
            Err(AppError::Transcription("this build has no speech engine".into()))
        }
    }
    Arc::new(Unavailable)
}

/// Settings that make sense on a phone, applied once on first run (and whenever
/// a desktop-only value turns up).
/// Set once the phone has been given live words by default (see `HamsEngine::new`).
const LIVE_WORDS_DEFAULT_KEY: &str = "phone_live_words_default";

fn phone_defaults(mut settings: Settings) -> Settings {
    if !models::info(&settings.model).is_some_and(|m| m.mobile) {
        settings.model = models::MOBILE_DEFAULT.into();
    }
    // Paste/clipboard modes don't apply: the keyboard inserts directly.
    settings.delivery = DeliveryMode::Paste;
    // Automatic: the words show while you speak when a Hams speech server does the
    // transcribing (the server does the work, so the phone's battery doesn't pay), and
    // not for the phone's own engine, where every extra piece is another pass.
    settings.pause_pieces = None;
    settings
}

/// What the keyboard's Fix and Polite buttons ask of the words already in the box.
#[derive(Clone, Copy, Debug, uniffi::Enum)]
pub enum BoxAction {
    Fix,
    Polite,
    /// In the writer's own style (their guide from "My style"), with the mistakes fixed.
    Mine,
}

impl BoxAction {
    fn instruction(self) -> &'static str {
        match self {
            BoxAction::Fix => "Correct the spelling, grammar, capitalisation and punctuation, and write text-message shorthand out in full. Keep the wording, the tone, the language and the script. Change nothing else.",
            BoxAction::Polite => "Rewrite this so it is polite and friendly. Keep the meaning, every name, number, date and time, and the language and script. Keep it about as short.",
            BoxAction::Mine => "Rewrite this the way its writer would write it, following the style given. Correct spelling, grammar and mistakes and make it clear, a little more polished, but keep their words, voice, tone, language and script. Keep the meaning and every name, number, date and time. Do not make it formal unless the style is formal.",
        }
    }
}

/// The most Fix or Polite changes at once, in UTF-16 units.
const BOX_MAX: u32 = 4_000;

/// The last thing Fix or Polite changed, so one tap can put it back.
#[derive(Clone)]
struct Rewritten {
    token: u64,
    before: String,
    after: String,
}

fn style_from(id: &str) -> Result<Style> {
    Style::from_id(id).ok_or_else(|| failed(format!("Unknown style \"{id}\"")))
}

fn provider_from(id: &str) -> Result<AiProvider> {
    serde_json::from_value(serde_json::Value::String(id.to_string()))
        .map_err(|_| failed(format!("Unknown AI provider \"{id}\"")))
}

fn json<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

// ---- the engine --------------------------------------------------------------------------

#[derive(uniffi::Object)]
pub struct HamsEngine {
    runtime: tokio::runtime::Runtime,
    controller: Controller,
    recorder: Arc<PushRecorder>,
    store: Arc<Store>,
    settings: Arc<SettingsStore>,
    secrets: Arc<SecretCache>,
    stt: Arc<dyn Transcriber>,
    /// The same engine as `stt`, kept to say why a dictation ran on the phone.
    routed: Arc<Routed>,
    host: Arc<dyn Host>,
    recording: Arc<AtomicBool>,
    noting: Arc<AtomicBool>,
    last: Arc<Mutex<Option<LastCommit>>>,
    rewritten: Mutex<Option<Rewritten>>,
    written: Arc<Written>,
    /// One study by itself at a time.
    studying: Mutex<()>,
    account: Arc<AccountState>,
    /// Hams cloud's address (the emulator's host in a test copy).
    cloud_url: String,
}

impl HamsEngine {
    fn noting(&self) -> bool {
        self.noting.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Dictation waits while a meeting has the microphone, and says why.
    fn refused_while_noting(&self) -> bool {
        if !self.noting() {
            return false;
        }
        self.host.on_status(DictationStatus {
            phase: Phase::Error,
            kind: DictationKind::Dictate,
            locked: false,
            started_at: 0,
            message: Some("A meeting is being recorded. Finish it to dictate.".into()),
            text: None,
            app: None,
            preview: false,
            can_retry: false,
            meeting: false,
        });
        true
    }

    /// The box, if Fix, Polite and Mine may work in it now.
    fn may_rewrite(&self) -> Result<FieldInfo> {
        if self.account.account().is_none() {
            return Err(failed(controller::SIGN_IN_FIRST));
        }
        let field = self.host.field();
        if field.kind == FieldKind::Password || field.private {
            return Err(failed("Fix and Polite are off in private fields."));
        }
        if !self.ai_ready() {
            return Err(failed("Set up AI in Hams first."));
        }
        Ok(field)
    }

    fn ends_the_box(&self, text: &str) -> bool {
        self.host.text_before_cursor(utf16_len(text)) == text
    }

    /// Whether the AI the person set up (or Hams cloud, chosen under AI polish) can be asked.
    fn own_ai(&self) -> bool {
        let provider = self.settings.get().ai.provider;
        provider != AiProvider::Off && (!provider.needs_key() || self.secrets.has(provider))
    }

    /// Their own AI, other than Hams cloud: what My style asks once Hams cloud is used up.
    fn backup_ai(&self) -> bool {
        self.settings.get().ai.provider != AiProvider::Hams && self.own_ai()
    }

    /// What writes My style: Hams cloud, and their own AI only once its daily limit is used up.
    fn style_ai(&self) -> Result<(Settings, Arc<dyn Polisher>)> {
        let own = self.settings.get();
        let settings = hams_core::mystyle::style_settings(&self.store, own.clone())
            .ok_or_else(|| failed(hams_core::mystyle::SAY_YES_FIRST))?;
        let mut polisher = make_polisher(&self.secrets, &settings, &self.cloud_url);
        if self.backup_ai() {
            let backup = make_polisher(&self.secrets, &own, &self.cloud_url);
            polisher = Arc::new(llm::Backed { first: polisher, backup });
        }
        Ok((settings, polisher))
    }

    /// The settings for what the person asks for by name: Fix, Polite and ✨ Fix.
    /// Dictations are not affected: with AI off they are never sent.
    fn writing_settings(&self) -> Settings {
        hams_core::mystyle::writing_settings(&self.store, self.settings.get(), self.own_ai())
    }

    /// A rewrite the person asked for. Mine is written like My style everywhere else.
    fn restyler(&self, style: Style) -> Result<(Settings, Arc<dyn Polisher>)> {
        let settings = self.settings.get();
        if style == Style::Mine && hams_core::mystyle::guide(&settings).is_some() {
            let (mut settings, polisher) = self.style_ai()?;
            hams_core::mystyle::add_examples(&self.store, &mut settings);
            return Ok((settings, polisher));
        }
        let polisher = make_polisher(&self.secrets, &settings, &self.cloud_url);
        Ok((settings, polisher))
    }

    /// `original` as the AI would have it, with the spaces around it kept.
    fn ai_version(&self, action: BoxAction, original: &str) -> Result<String> {
        if matches!(action, BoxAction::Mine) && hams_core::mystyle::guide(&self.settings.get()).is_none() {
            return Err(failed("Hams hasn't learned your style yet."));
        }
        let (settings, polisher) = if matches!(action, BoxAction::Mine) {
            let (mut settings, polisher) = self.style_ai()?;
            hams_core::mystyle::add_examples(&self.store, &mut settings);
            (settings, polisher)
        } else {
            let settings = self.writing_settings();
            let polisher = make_polisher(&self.secrets, &settings, &self.cloud_url);
            (settings, polisher)
        };
        let core = original.trim();
        let dictionary = self.store.dictionary()?;
        let style_prompt = match action {
            BoxAction::Mine => hams_core::mystyle::guide(&settings)
                .ok_or_else(|| failed("Hams hasn't learned your style yet."))?,
            _ => String::new(),
        };
        let request = llm::Request {
            task: Task::Edit { instruction: action.instruction().into(), selection: Some(core.to_string()) },
            style_prompt,
            vocabulary: hams_core::text::vocabulary(&dictionary),
        };
        let reply = self.runtime.block_on(polisher.run(request))?;
        let reply = reply.trim();
        llm::prompts::vet_polish(core, reply).map_err(|why| failed(format!("Nothing was changed: {why}.")))?;
        llm::facts::check(core, reply, false).map_err(|slip| failed(format!("{slip}, so nothing was changed.")))?;
        let feature = match action {
            BoxAction::Mine => analytics::Feature::Mine,
            BoxAction::Polite => analytics::Feature::Polite,
            BoxAction::Fix => analytics::Feature::Fix,
        };
        analytics::track(&settings, &self.store, analytics::Event::Used(feature));
        let lead = &original[..original.len() - original.trim_start().len()];
        let trail = &original[original.trim_end().len()..];
        let reply = match action {
            BoxAction::Mine => hams_core::mystyle::without_added_nicknames(core, reply),
            _ => reply.to_string(),
        };
        Ok(format!("{lead}{}{trail}", hams_core::text::apply_replacements(&reply, &dictionary)))
    }

    /// Type `new` where `before` was just taken out (or selected), and remember both for Undo.
    fn put_rewrite(&self, action: BoxAction, token: u64, before: String, new: String, part: bool) -> Result<()> {
        if !self.host.commit(token, new.clone()) {
            self.host.copy(before);
            return Err(failed("The box changed, so your words were copied."));
        }
        self.written.replaced(token, &before);
        self.written.add(token, &new, matches!(action, BoxAction::Mine), part);
        *self.rewritten.lock() = Some(Rewritten { token, before, after: new });
        // For the weekly wrap: that My style was used, never what was written.
        if matches!(action, BoxAction::Mine) && self.settings.get().keep_history_days != Some(0) {
            if let Err(e) = self.store.add_style_use(Style::Mine.id()) {
                tracing::warn!("Could not count a use of My style: {e}");
            }
        }
        // The last dictation is no longer what sits there.
        *self.last.lock() = None;
        Ok(())
    }
}

#[uniffi::export]
impl HamsEngine {
    /// Open (or create) the database in `data_dir` and start the engine.
    /// Create one per process and keep it for the life of the app.
    #[uniffi::constructor]
    pub fn new(data_dir: String, host: Arc<dyn Host>, vault: Arc<dyn SecretVault>, device: DeviceDetails) -> Result<Arc<Self>> {
        logging::init(Arc::clone(&host));
        tracing::info!("Hams engine {} starting in {data_dir}", env!("CARGO_PKG_VERSION"));
        analytics::set_app_version(&device.app_version);
        let engine = Self::build(&data_dir, host, vault, transcriber(), device).map(Arc::new)?;
        let settings = engine.settings.get();
        analytics::track(&settings, &engine.store, analytics::Event::app_started(&settings));
        Ok(engine)
    }

    /// A setup screen was reached. Counted only if they said yes to usage counts.
    pub fn setup_step(&self, step: String) {
        if let Some(event) = analytics::Event::setup(&step) {
            analytics::track(&self.settings.get(), &self.store, event);
        }
    }

    /// Whether this build can send anonymous usage counts, so the app knows whether to ask.
    pub fn usage_available(&self) -> bool {
        analytics::configured()
    }

    // ---- account -----------------------------------------------------------------------

    /// The signed-in account as JSON, or "null". Dictation needs one.
    pub fn account_json(&self) -> String {
        serde_json::to_string(&self.account.account()).unwrap_or_else(|_| "null".into())
    }

    /// The OAuth client id Android's Google sign-in asks a token for; empty when not set up.
    pub fn google_client_id(&self) -> String {
        account::GOOGLE_WEB_CLIENT_ID.to_string()
    }

    /// Blocking: emails a six-digit code.
    pub fn account_email_start(&self, email: String) -> Result<()> {
        Ok(self.runtime.block_on(self.account.email_start(email.trim()))?)
    }

    /// Blocking.
    pub fn account_email_verify(&self, email: String, code: String) -> Result<()> {
        self.runtime.block_on(self.account.email_verify(email.trim(), code.trim()))?;
        Ok(())
    }

    /// Blocking: the ID token from Android's Google sign-in and the nonce it was asked with.
    pub fn account_google(&self, id_token: String, nonce: String) -> Result<()> {
        self.runtime.block_on(self.account.google_id_token(&id_token, &nonce))?;
        Ok(())
    }

    /// Blocking. Offline keeps the cached account.
    pub fn account_refresh(&self) -> Result<()> {
        Ok(self.runtime.block_on(self.account.refresh())?)
    }

    /// Blocking.
    pub fn account_set_name(&self, name: String) -> Result<()> {
        self.runtime.block_on(self.account.set_name(&name))?;
        Ok(())
    }

    /// Blocking: product news by email, on or off.
    pub fn account_set_news(&self, news: bool) -> Result<()> {
        self.runtime.block_on(self.account.set_news(news))?;
        Ok(())
    }

    /// Blocking: signs another device out.
    pub fn account_sign_out_device(&self, id: String) -> Result<()> {
        self.runtime.block_on(self.account.sign_out_device(&id))?;
        Ok(())
    }

    /// Blocking. History, words and settings stay on the phone.
    pub fn account_sign_out(&self) {
        self.runtime.block_on(self.account.sign_out());
    }

    /// Blocking.
    pub fn account_delete(&self) -> Result<()> {
        Ok(self.runtime.block_on(self.account.delete())?)
    }

    // ---- the keyboard ----------------------------------------------------------------

    /// The mic pad went down. Hold to talk; tap twice quickly for hands-free.
    pub fn press(&self, pad: Pad) {
        if self.host.field().kind == FieldKind::Password {
            self.host.on_status(DictationStatus {
                phase: Phase::Error,
                kind: DictationKind::Dictate,
                locked: false,
                started_at: 0,
                message: Some("Hams is off in password fields.".into()),
                text: None,
                app: None,
                preview: false,
                can_retry: false,
                meeting: false,
            });
            return;
        }
        if self.refused_while_noting() {
            return;
        }
        self.controller.send(Input::Hotkey(HotkeyAction::Pressed(pad.binding())));
    }

    /// The mic pad came up.
    pub fn release(&self, pad: Pad) {
        if self.noting() {
            return;
        }
        self.controller.send(Input::Hotkey(HotkeyAction::Released(pad.binding())));
    }

    /// Start hands-free, or finish the current recording.
    pub fn toggle(&self) {
        if !self.is_recording() && self.host.field().kind == FieldKind::Password {
            return self.press(Pad::Dictate);
        }
        if self.refused_while_noting() {
            return;
        }
        self.controller.send(Input::Toggle);
    }

    /// Slide-up on the mic: the recording being held goes on hands-free after the finger lifts.
    pub fn lock(&self) {
        if self.noting() {
            return;
        }
        self.controller.send(Input::Lock);
    }

    /// Finish the current recording and insert it.
    pub fn stop(&self) {
        // A meeting is only finished by its own button (`finish_note`).
        if !self.noting() {
            self.controller.send(Input::Stop);
        }
    }

    /// Send the last dictation that failed in speech-to-text once more (`can_retry` on its
    /// error). The recording is only in memory and is gone after ten minutes or a new recording.
    pub fn retry(&self) {
        if !self.noting() {
            self.controller.send(Input::Retry);
        }
    }

    /// Throw the current recording away. Never a meeting or voice note: a stray swipe on
    /// the keyboard must not lose an hour (`discard_note`).
    pub fn cancel(&self) {
        if !self.noting() {
            self.controller.send(Input::Cancel);
        }
    }

    // ---- meetings and voice notes ------------------------------------------------------

    /// Start recording a meeting or a voice note. It goes on until `finish_note`, and is
    /// saved as it goes. `label_voices` marks who says what, where the models are here.
    pub fn start_note(&self, meeting: bool, label_voices: bool) {
        if self.is_recording() || self.noting() {
            return;
        }
        let options = NoteOptions { project_id: None, meeting, system_audio: false, voices: label_voices };
        self.controller.send(Input::Note(Some(options)));
    }

    /// Stop the meeting and write it up.
    pub fn finish_note(&self) {
        if self.noting() {
            self.controller.send(Input::Stop);
        }
    }

    /// Stop the meeting and keep nothing of it.
    pub fn discard_note(&self) {
        if self.noting() {
            self.controller.send(Input::Cancel);
        }
    }

    /// JSON array of notes, newest first: `{id, created_at, duration_ms, title, transcript,
    /// summary, words, kind, speakers, …}`.
    pub fn notes_json(&self, query: String) -> Result<String> {
        json(&self.store.notes(&query)?)
    }

    pub fn note_rename(&self, id: i64, title: String) -> Result<()> {
        self.store.rename_note(id, &title)?;
        self.host.on_data_changed();
        Ok(())
    }

    /// Give a meeting's "Voice 1" a name. Naming it as another voice joins the two.
    pub fn note_rename_speaker(&self, id: i64, from: String, to: String) -> Result<()> {
        self.store.rename_speaker(id, &from, &to)?;
        self.host.on_data_changed();
        Ok(())
    }

    pub fn note_delete(&self, id: i64) -> Result<()> {
        self.store.delete_note(id)?;
        self.host.on_data_changed();
        Ok(())
    }

    /// Whether there is an AI to write summaries.
    pub fn summaries_available(&self) -> bool {
        let settings = self.settings.get();
        let polisher = make_polisher(&self.secrets, &settings, &self.cloud_url);
        polisher.enabled() && polisher.writes_summaries()
    }

    /// Blocking (network). Write a note's summary again, or for the first time.
    pub fn note_summarize(&self, id: i64) -> Result<()> {
        let note = self.store.note(id)?.ok_or_else(|| failed("That note is gone."))?;
        if !self.summaries_available() {
            return Err(failed("Summaries need AI polish, under Settings."));
        }
        let polisher = make_polisher(&self.secrets, &self.settings.get(), &self.cloud_url);
        let vocabulary = text::vocabulary(&self.store.dictionary()?);
        let meeting = note.kind == "meeting";
        let summary = self.runtime.block_on(notes::summarize(polisher.as_ref(), &note.transcript, meeting, None, &vocabulary))?;
        let title = if summary.title.is_empty() { note.title } else { summary.title };
        self.store.set_note_summary(id, &title, &summary.body, "")?;
        self.host.on_data_changed();
        Ok(())
    }

    /// Whether the two small models that tell voices apart are on this phone.
    pub fn voices_installed(&self) -> bool {
        voices::installed()
    }

    pub fn voices_download_mb(&self) -> u32 {
        voices::DOWNLOAD_MB
    }

    /// Blocking (network). Download them; resumes an interrupted download.
    pub fn download_voices(&self, listener: Arc<dyn DownloadListener>) -> Result<()> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.runtime.block_on(voices::download(cancel, |fraction| listener.on_progress(fraction)))?;
        Ok(())
    }

    pub fn is_recording(&self) -> bool {
        self.recording.load(std::sync::atomic::Ordering::Relaxed) || self.recorder.is_capturing()
    }

    /// Mono audio in -1..1 from the microphone, while recording.
    pub fn push_audio(&self, frames: Vec<f32>, sample_rate: u32) {
        self.recorder.push(&frames, sample_rate);
    }

    /// 16-bit PCM from the microphone, while recording.
    pub fn push_audio_i16(&self, frames: Vec<i16>, sample_rate: u32) {
        self.recorder.push_i16(&frames, sample_rate);
    }

    /// 16-bit little-endian PCM bytes straight from `AudioRecord.read(ByteArray)`:
    /// the cheapest way across the FFI (no boxed samples).
    pub fn push_audio_pcm16(&self, bytes: Vec<u8>, sample_rate: u32) {
        let frames: Vec<f32> =
            bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32_768.0).collect();
        self.recorder.push(&frames, sample_rate);
    }

    /// Remove the last inserted dictation, if it's still right before the cursor.
    pub fn undo_last(&self) -> bool {
        let Some(last) = self.last.lock().clone() else { return false };
        let field = self.host.field();
        if field.token != last.token {
            return false;
        }
        let count = utf16_len(&last.text);
        if !self.host.text_before_cursor(count).ends_with(&last.text) {
            return false;
        }
        let removed = self.host.delete_before_cursor(last.token, count);
        if removed {
            *self.last.lock() = None;
        }
        removed
    }

    /// Whether Undo / Rewrite still apply to the field under the keyboard.
    pub fn can_undo(&self) -> bool {
        self.last.lock().as_ref().is_some_and(|l| l.token == self.host.field().token)
    }

    /// Whether Mine can write now (false: they haven't said yes to Hams cloud yet).
    pub fn can_write_mine(&self) -> bool {
        hams_core::mystyle::style_settings(&self.store, self.settings.get()).is_some()
    }

    /// Whether an AI is set up, so Fix and Polite can work.
    pub fn ai_ready(&self) -> bool {
        let provider = self.writing_settings().ai.provider;
        provider != AiProvider::Off && (!provider.needs_key() || self.secrets.has(provider))
    }

    /// Blocking (calls the AI). Fix or soften what is in the box, typed or spoken: the selected
    /// text, or else everything before the cursor. False when there was nothing to change.
    /// The words are sent to the AI only for this, and are kept nowhere but for Undo.
    pub fn rewrite_box(&self, action: BoxAction) -> Result<bool> {
        let field = self.may_rewrite()?;
        let selection = self.host.selected_text();
        let selected = !selection.is_empty();
        let read = || if selected { self.host.selected_text() } else { self.host.text_before_cursor(BOX_MAX + 1) };
        let original = if selected { selection } else { read() };
        if original.trim().is_empty() {
            return Err(failed("Type or say something first."));
        }
        if utf16_len(&original) > BOX_MAX {
            return Err(failed("That's too long to change at once. Select part of it."));
        }
        let new = self.ai_version(action, &original)?;
        if new == original {
            return Ok(false);
        }
        // The AI took a moment: change nothing if the person has typed or moved since.
        if self.host.field().token != field.token || read() != original {
            return Err(failed("The text changed, so nothing was done."));
        }
        // Committing over a selection replaces it; otherwise the old words go first.
        if !selected && !self.host.delete_before_cursor(field.token, utf16_len(&original)) {
            return Err(failed("This box can't be changed."));
        }
        self.put_rewrite(action, field.token, original, new, selected)?;
        Ok(true)
    }

    /// Blocking (calls the AI). The AI's version of the sentence that ends at the cursor, for the
    /// person to look at before anything changes. Nothing when the AI would leave it as it is.
    pub fn preview_rewrite(&self, action: BoxAction, sentence: String) -> Result<Option<String>> {
        let field = self.may_rewrite()?;
        // Only what really is in the box goes to the AI.
        if sentence.trim().is_empty() || utf16_len(&sentence) > BOX_MAX || !self.ends_the_box(&sentence) {
            return Err(failed("The text changed, so nothing was done."));
        }
        let new = self.ai_version(action, &sentence)?;
        if self.host.field().token != field.token || !self.ends_the_box(&sentence) {
            return Err(failed("The text changed, so nothing was done."));
        }
        Ok((new != sentence).then_some(new))
    }

    /// Blocking (calls the AI). How the unfinished sentence at the cursor might end, to show
    /// before anything is added. Nothing when there is no good guess.
    pub fn suggest_ending(&self, sentence: String) -> Result<Option<String>> {
        let field = self.may_rewrite()?;
        // Only what really is in the box goes to the AI.
        if sentence.trim().is_empty() || utf16_len(&sentence) > BOX_MAX || !self.ends_the_box(&sentence) {
            return Ok(None);
        }
        // In their own style once Hams knows it.
        let (settings, polisher) = if hams_core::mystyle::guide(&self.settings.get()).is_some() {
            self.restyler(Style::Mine)?
        } else {
            let settings = self.writing_settings();
            let polisher = make_polisher(&self.secrets, &settings, &self.cloud_url);
            (settings, polisher)
        };
        let guide = hams_core::mystyle::guide(&settings).unwrap_or_default();
        let request = llm::ending::request(&sentence, guide, text::vocabulary(&self.store.dictionary()?));
        let reply = self.runtime.block_on(polisher.run(request))?;
        if self.host.field().token != field.token || !self.ends_the_box(&sentence) {
            return Ok(None);
        }
        Ok(llm::ending::ending(&sentence, &reply))
    }

    /// Put the version they looked at and tapped in place of their sentence.
    pub fn apply_rewrite(&self, action: BoxAction, sentence: String, rewritten: String) -> Result<()> {
        let field = self.host.field();
        if field.kind == FieldKind::Password || field.private {
            return Err(failed("Fix and Polite are off in private fields."));
        }
        if sentence.is_empty() || !self.host.selected_text().is_empty() || !self.ends_the_box(&sentence) {
            return Err(failed("The text changed, so nothing was done."));
        }
        if !self.host.delete_before_cursor(field.token, utf16_len(&sentence)) {
            return Err(failed("This box can't be changed."));
        }
        self.put_rewrite(action, field.token, sentence, rewritten, false)
    }

    /// Put back what Fix or Polite replaced, if their words are still right before the cursor.
    pub fn undo_rewrite(&self) -> bool {
        let Some(done) = self.rewritten.lock().clone() else { return false };
        if self.host.field().token != done.token {
            return false;
        }
        let count = utf16_len(&done.after);
        if !self.host.text_before_cursor(count).ends_with(&done.after) || !self.host.delete_before_cursor(done.token, count) {
            return false;
        }
        if !self.host.commit(done.token, done.before.clone()) {
            self.host.copy(done.before);
        }
        *self.rewritten.lock() = None;
        // Taking a rewrite in their style back says it wasn't how they write.
        if self.written.undone(done.token, &done.after) && self.settings.get().learn_style {
            if let Err(e) = hams_core::mystyle::score_rewrite(&self.store, false) {
                tracing::warn!("Could not count an undone rewrite: {e}");
            }
            self.host.on_data_changed();
        }
        true
    }

    /// Blocking (may call the AI). Rewrite the last dictation in `style`
    /// ("messaging", "email", …), replace it in the field and in history, and
    /// return the new text.
    pub fn restyle_last(&self, style: String) -> Result<String> {
        let style = style_from(&style)?;
        let last = self.last.lock().clone().ok_or_else(|| failed("There's nothing to rewrite yet."))?;
        // Rewrite starts from history. The newest entry there would be an older
        // dictation, which must not be put into this field.
        if last.private {
            return Err(failed("Rewrite isn't available in private fields."));
        }
        let item = self
            .store
            .recent_history(1)?
            .into_iter()
            .next()
            .ok_or_else(|| failed("There's nothing to rewrite yet."))?;
        let (settings, polisher) = self.restyler(style)?;
        let dictionary = self.store.dictionary()?;
        let restyled = self
            .runtime
            .block_on(controller::restyle(&item.raw, style, &settings, &dictionary, polisher.as_ref()))?;

        let field = self.host.field();
        let count = utf16_len(&last.text);
        let before = self.host.text_before_cursor(count + 2);
        if field.token != last.token || !before.ends_with(&last.text) {
            self.host.copy(restyled.text.clone());
            return Err(failed("The text moved, so the rewrite was copied instead."));
        }
        let prefix = &before[..before.len() - last.text.len()];
        let joined = join(prefix, &format_for_field(field.kind, &restyled.text), field.kind);
        if !self.host.delete_before_cursor(last.token, count) || !self.host.commit(last.token, joined.clone()) {
            self.host.copy(restyled.text.clone());
            return Err(failed("The field changed, so the rewrite was copied instead."));
        }
        self.written.replaced(last.token, &last.text);
        self.written.add(last.token, &joined, style == Style::Mine, false);
        *self.last.lock() = Some(LastCommit { token: last.token, text: joined, private: false });
        self.store.restyle_history(item.id, &restyled.text, style.id())?;
        analytics::track(&settings, &self.store, analytics::Event::Used(analytics::Feature::Rewrite));
        self.host.on_data_changed();
        Ok(restyled.text)
    }

    /// Blocking (disk). The newest dictation, for the Heard / Written strip.
    pub fn last_dictation(&self) -> Option<Dictation> {
        let item = self.store.recent_history(1).ok()?.into_iter().next()?;
        Some(Dictation {
            id: item.id,
            created_at: item.created_at,
            raw: item.raw,
            text: item.text,
            app: item.app,
            style: item.style,
        })
    }

    /// Load the speech model in the background so the first dictation is fast.
    pub fn warm_up(&self) {
        let (stt, model) = (Arc::clone(&self.stt), self.settings.get().model);
        std::thread::spawn(move || stt.warm_up(&model));
    }

    /// Free the speech model (the phone is low on memory). It loads again on
    /// the next dictation.
    pub fn release_model(&self) {
        if !self.is_recording() {
            self.stt.release();
        }
    }

    // ---- settings ----------------------------------------------------------------------

    /// `{"settings": {...}, "has_api_key": bool}`. The settings object is the
    /// desktop app's `Settings` (see `src/lib/bindings.ts`); change fields in
    /// place and send the whole object back to keep fields this app doesn't know.
    pub fn settings_json(&self) -> Result<String> {
        let settings = self.settings.get();
        let has_api_key = self.secrets.has(settings.ai.provider);
        json(&serde_json::json!({ "settings": settings, "has_api_key": has_api_key }))
    }

    /// Blocking (disk). Validate and save the settings object.
    pub fn save_settings_json(&self, settings: String) -> Result<()> {
        let incoming: Settings = serde_json::from_str(&settings)?;
        self.apply_settings(incoming)
    }

    // ---- languages --------------------------------------------------------------------------

    /// JSON array of every language Whisper can write: `{code, name, native}`.
    pub fn languages_json(&self) -> Result<String> {
        json(&languages::LANGUAGES)
    }

    /// Blocking (disk). Save the languages the user speaks, main first.
    /// One language is fixed (no detection pass, so dictation is faster);
    /// with several, detection picks among them unless one was already pinned
    /// and is still on the list. With no model downloaded yet, the model that
    /// suits these languages is chosen so setup downloads the right one.
    pub fn set_languages(&self, codes: Vec<String>) -> Result<()> {
        let mut chosen: Vec<String> = Vec::new();
        for code in codes {
            let code = code.trim().to_string();
            if languages::find(&code).is_none() {
                return Err(failed(format!("Unknown language \"{code}\"")));
            }
            if !chosen.contains(&code) {
                chosen.push(code);
            }
        }
        let mut next = self.settings.get();
        next.language = match chosen.as_slice() {
            [] => "auto".into(),
            [only] => only.clone(),
            _ if next.languages.len() > 1 && chosen.contains(&next.language) => next.language.clone(),
            _ => "auto".into(),
        };
        next.languages = chosen;
        if !models::statuses(true).iter().any(|m| m.installed) {
            next.model = languages::recommend(&next.languages).into();
        }
        self.apply_settings(next)
    }

    /// Blocking (disk). Dictate in one language, or "auto" to detect among
    /// the user's languages. The keyboard's language chip uses this.
    pub fn set_language(&self, code: String) -> Result<()> {
        if code != "auto" && languages::find(&code).is_none() {
            return Err(failed(format!("Unknown language \"{code}\"")));
        }
        let mut next = self.settings.get();
        next.language = code;
        self.apply_settings(next)
    }

    /// The phone model that suits the user's languages.
    pub fn recommended_model(&self) -> String {
        languages::recommend(&self.settings.get().languages).into()
    }

    /// Use a hosted speech engine (an address like `https://…`, and its token), or
    /// the phone's own model when `url` is empty. The address and token stay saved
    /// either way. The server does the audio
    /// clean-up and decoding, so improving it needs no app update.
    pub fn set_speech_server(&self, url: String, token: String) -> Result<()> {
        let mut current = self.settings.get();
        let url = url.trim().to_string();
        current.speech.engine = if url.is_empty() { SpeechEngine::Local } else { SpeechEngine::Remote };
        if !url.is_empty() {
            current.speech.remote_url = url;
        }
        self.settings.save(current)?;
        // An empty token leaves the saved one alone, so switching back to the phone
        // and again to the server doesn't ask for it twice.
        if !token.trim().is_empty() {
            self.secrets.set_account(stt::remote::TOKEN_ACCOUNT, token.trim())?;
        }
        Ok(())
    }

    /// Turn Hams cloud speech on (audio goes to Hams' server, nothing to download) or
    /// off (the phone's own model). A typed server's address and token stay saved.
    pub fn set_cloud_speech(&self, on: bool) -> Result<()> {
        let mut current = self.settings.get();
        current.speech.engine = if on { SpeechEngine::Cloud } else { SpeechEngine::Local };
        self.settings.save(current)?;
        self.host.on_data_changed();
        Ok(())
    }

    /// Whether dictation has something to run on: Hams cloud, a server that has an
    /// address, or the downloaded model.
    pub fn speech_ready(&self) -> bool {
        let speech = self.settings.get().speech;
        match speech.engine {
            SpeechEngine::Cloud => true,
            SpeechEngine::Remote if !speech.remote_url.trim().is_empty() => true,
            _ => self.model_ready(),
        }
    }

    /// JSON `{enabled, cloud, url, has_token, fallback_note}` for the speech engine screen.
    /// `enabled` means the user's own server; `fallback_note` says why the last dictation
    /// ran on the phone instead.
    pub fn speech_server_json(&self) -> Result<String> {
        let speech = self.settings.get().speech;
        json(&serde_json::json!({
            "enabled": speech.engine == SpeechEngine::Remote,
            "cloud": speech.engine == SpeechEngine::Cloud,
            "url": speech.remote_url,
            "has_token": self.secrets.has_account(stt::remote::TOKEN_ACCOUNT),
            "fallback_note": self.routed.note(),
        }))
    }

    /// JSON for the "Speech check" card: `{engine, phone_model: {id, label, installed},
    /// server: {reachable, hams, packs, error}, malayalam, languages}`. `malayalam` is
    /// `ready`, `phone_cannot` (the phone has no Malayalam model and no server is set),
    /// `server_unreachable`, `server_refused` or `server_has_no_pack`. Slow when a server is
    /// set (a network call): call it off the main thread.
    pub fn speech_check(&self) -> Result<String> {
        let settings = self.settings.get();
        let engine = match settings.speech.engine {
            SpeechEngine::Local => "phone",
            SpeechEngine::Remote => "server",
            SpeechEngine::Cloud => "cloud",
            // Only a computer offers Automatic.
            SpeechEngine::Auto => "phone",
        };
        let label = models::info(&settings.model).map(|m| m.label).unwrap_or("Unknown");
        let phone_model = serde_json::json!({ "id": settings.model, "label": label, "installed": models::is_installed(&settings.model) });
        let (server, malayalam) = match self.routed.server_info() {
            None => {
                let ready = models::language_pack("ml").is_some();
                (serde_json::Value::Null, if ready { "ready" } else { "phone_cannot" })
            }
            Some(Ok(info)) => {
                let ready = info.packs.iter().any(|p| p == "ml");
                (
                    serde_json::json!({ "reachable": true, "hams": info.hams, "packs": info.packs, "error": null }),
                    if ready { "ready" } else { "server_has_no_pack" },
                )
            }
            Some(Err(error)) => {
                let state = if error.unreachable { "server_unreachable" } else { "server_refused" };
                (serde_json::json!({ "reachable": !error.unreachable, "hams": false, "packs": [], "error": error.message }), state)
            }
        };
        json(&serde_json::json!({
            "engine": engine,
            "phone_model": phone_model,
            "server": server,
            "malayalam": malayalam,
            "languages": settings.languages,
        }))
    }

    /// Send one second of silence to the server and say how it went ("Connected,
    /// 230 ms"); an error explains what's wrong. Slow: call it off the main thread.
    /// An empty `token` uses the saved one.
    pub fn test_speech_server(&self, url: String, token: String) -> Result<String> {
        let token = Some(token.trim().to_string()).filter(|t| !t.is_empty()).or_else(|| self.secrets.get_account(stt::remote::TOKEN_ACCOUNT));
        let timeout = std::time::Duration::from_millis(self.settings.get().speech.remote_timeout_ms);
        let probe = stt::remote::probe(stt::remote::RemoteConfig { url, token, model: "whisper-1".into(), timeout }).map_err(AppError::from)?;
        Ok(format!("Connected, {} ms", probe.millis))
    }

    /// Save (or with an empty key, remove) the API key for `provider` ("gemini", "anthropic", …).
    pub fn set_api_key(&self, provider: String, key: String) -> Result<()> {
        Ok(self.secrets.set(provider_from(&provider)?, &key)?)
    }

    pub fn default_ai_model(&self, provider: String) -> Result<String> {
        Ok(LlmClient::default_model(provider_from(&provider)?).to_string())
    }

    /// Blocking (network). Send a sample sentence through the configured provider.
    pub fn test_ai(&self) -> Result<String> {
        let polisher = make_polisher(&self.secrets, &self.settings.get(), &self.cloud_url);
        if !polisher.enabled() {
            return Err(failed("Choose an AI provider first."));
        }
        let request = llm::Request {
            task: Task::Polish { transcript: "um so this is a quick test of the the hams formatter does it work".into() },
            style_prompt: String::new(),
            vocabulary: vec!["Hams".into()],
        };
        Ok(self.runtime.block_on(polisher.run(request))?)
    }

    // ---- history -----------------------------------------------------------------------

    /// JSON array of `HistoryItem`, newest first (pinned not moved up).
    pub fn history_recent_json(&self, limit: i64) -> Result<String> {
        json(&self.store.recent_history(limit)?)
    }

    /// JSON array of `HistoryItem` matching `query` (full-text), pinned first.
    pub fn history_json(&self, query: String, limit: i64) -> Result<String> {
        json(&self.store.history(&query, limit)?)
    }

    /// Save an edit; learns suggested corrections from it when enabled. Returns how many.
    pub fn history_update(&self, id: i64, text: String) -> Result<u32> {
        let before = self.store.history_text(id)?.unwrap_or_default();
        self.store.update_history_text(id, &text)?;
        let mut learned = 0;
        if self.settings.get().learn_from_edits {
            for (heard, correct) in text::learn_corrections(&before, &text) {
                self.store.add_suggestion(&heard, &correct)?;
                learned += 1;
            }
        }
        self.host.on_data_changed();
        Ok(learned)
    }

    /// Blocking (may call the AI). Rewrite a history item in `style`, save it in
    /// place, and return `{"text": …, "polished": bool}`.
    pub fn history_restyle(&self, id: i64, style: String) -> Result<String> {
        let style = style_from(&style)?;
        let source = self.store.history_source(id)?.ok_or_else(|| failed("That dictation is gone."))?;
        let (settings, polisher) = self.restyler(style)?;
        let dictionary = self.store.dictionary()?;
        let restyled =
            self.runtime.block_on(controller::restyle(&source, style, &settings, &dictionary, polisher.as_ref()))?;
        self.store.restyle_history(id, &restyled.text, style.id())?;
        analytics::track(&settings, &self.store, analytics::Event::Used(analytics::Feature::Rewrite));
        self.host.on_data_changed();
        json(&serde_json::json!({ "text": restyled.text, "polished": restyled.polished }))
    }

    pub fn history_pin(&self, id: i64, pinned: bool) -> Result<()> {
        self.store.set_pinned(id, pinned)?;
        self.host.on_data_changed();
        Ok(())
    }

    pub fn history_delete(&self, id: i64) -> Result<()> {
        self.store.delete_history(id)?;
        self.host.on_data_changed();
        Ok(())
    }

    /// Delete all history except pinned items.
    pub fn history_clear(&self) -> Result<()> {
        self.store.clear_history(true)?;
        self.host.on_data_changed();
        Ok(())
    }

    /// Delete every dictation, pinned ones too (the sign-out choice "also remove my history").
    pub fn history_clear_all(&self) -> Result<()> {
        self.store.clear_history(false)?;
        self.host.on_data_changed();
        Ok(())
    }

    /// Everything Hams keeps of what the person said or wrote, as a Markdown or JSON file's text.
    pub fn export_data(&self, json: bool) -> Result<String> {
        Ok(self.store.export(json)?)
    }

    /// A copy of the dictations, notes, words and snippets as one file the person keeps, with
    /// the text of the file as the result. The streak and stats come back by themselves after a
    /// restore (they are counted from the dictations). Settings, keys and the account are not in it.
    pub fn backup_json(&self) -> Result<String> {
        Ok(self.store.backup()?)
    }

    /// Put a backup file's text back. Adds what's missing, changes nothing that is here.
    /// Result: JSON counts of what was added, or an error saying the file isn't a Hams backup.
    pub fn restore_backup(&self, backup: String) -> Result<String> {
        let restored = self.store.restore(&backup)?;
        self.host.on_data_changed();
        json(&restored)
    }

    /// JSON `Insights`: this week's words, and the weekly wrap.
    pub fn insights_json(&self) -> Result<String> {
        json(&self.store.insights(&hams_core::insights::spoken(&self.settings.get()))?)
    }

    /// Today's date as `YYYY-MM-DD`, for the export's file name.
    pub fn today(&self) -> Result<String> {
        Ok(self.store.today()?)
    }

    /// "Delete everything on this phone": history, notes, words, snippets, saved keys and
    /// downloaded speech packs. Settings and the account stay.
    pub fn erase_everything(&self) -> Result<()> {
        let outcome = hams_core::data::erase_everything(&self.store, &self.secrets, &hams_core::paths::models_dir());
        // What was learned from those words goes too, here and (at the next sync) with the account.
        let forgot = hams_core::mystyle::forget(&self.store, &self.settings);
        self.host.on_data_changed();
        outcome?;
        Ok(forgot?)
    }

    /// JSON object, spoken or typed name → emoji, from the rules in force. The keyboard
    /// offers these while typing.
    pub fn emoji_names_json(&self) -> Result<String> {
        json(&rules::current().emoji_names)
    }

    /// The version of the writing rules in force (emoji names, voice commands, prompts).
    pub fn rules_version(&self) -> u64 {
        rules::version()
    }

    /// JSON `Stats`.
    pub fn stats_json(&self) -> Result<String> {
        json(&self.store.stats()?)
    }

    /// JSON array of app names seen in history (for per-app style rules).
    pub fn recent_apps_json(&self) -> Result<String> {
        json(&self.store.recent_apps(20)?)
    }

    // ---- my style ------------------------------------------------------------------------------

    /// Learn from a message the person finished writing (sent, or submitted) in the box
    /// `field`. The keyboard decides what counts and skips password, private and non-text boxes.
    /// Only their own typing is kept, and only if learning is on: what Hams put in the box, and
    /// anything in `pasted` (what was copied or put in whole), is left out. Returns whether a
    /// message was kept.
    pub fn add_typed_sample(&self, text: String, app: String, field: u64, pasted: Vec<String>) -> bool {
        let written = self.written.take(field);
        if !self.settings.get().learn_style {
            return false;
        }
        let judged = written.iter().any(|piece| piece.styled);
        match hams_core::mystyle::learn_from_sent(&self.store, &app, &text, &written, &pasted) {
            Ok(kept) => {
                // The score on the My style screen has moved.
                if judged {
                    self.host.on_data_changed();
                }
                kept
            }
            Err(error) => {
                tracing::warn!("Could not keep a message for My style: {error}");
                false
            }
        }
    }

    /// Blocking (may call the AI). Study again without being asked, when the person turned that
    /// on and enough new messages have come. At most once a day. Returns whether it studied.
    pub fn study_if_due(&self) -> bool {
        let Some(_one) = self.studying.try_lock() else { return false };
        if self.account.account().is_none() {
            return false;
        }
        match hams_core::mystyle::take_auto_study(&self.store, &self.settings.get()) {
            Ok(false) => false,
            Ok(true) => match self.study_style() {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!("My style wasn't studied by itself: {error}");
                    false
                }
            },
            Err(error) => {
                tracing::warn!("Could not tell whether to study My style: {error}");
                false
            }
        }
    }

    /// Words the person keeps typing, so the keyboard leaves them alone. Empty when learning is
    /// off. Stays on the phone.
    pub fn style_words(&self) -> Vec<String> {
        if !self.settings.get().learn_style {
            return Vec::new();
        }
        let kept = self.store.style_samples(hams_core::mystyle::MAX_SAMPLES);
        kept.map(|samples| hams_core::mystyle::own_words(&samples)).unwrap_or_default()
    }

    /// JSON `StyleView`: how far the learning is, the guide and the numbers, and what to offer.
    pub fn my_style_json(&self) -> Result<String> {
        json(&hams_core::mystyle::view(&self.store, &self.settings.get(), self.backup_ai())?)
    }

    /// The person said yes to Hams cloud for My style, and for the buttons that write with it.
    pub fn use_hams_for_style(&self) -> Result<()> {
        hams_core::mystyle::allow_hams(&self.store)?;
        self.host.on_data_changed();
        Ok(())
    }

    /// For the test copy of the app only (it calls this when its package is the ".test" one):
    /// start My style after a few messages instead of a week, so the whole flow can be tried.
    pub fn set_style_quick(&self, on: bool) {
        if let Err(error) = hams_core::mystyle::set_quick(&self.store, on) {
            tracing::warn!("Could not change the quick test setting: {error}");
        }
    }

    /// Whether dictation here uses Hams cloud (its speech, or its AI polish), so the app shows
    /// the word meters. Speech on the phone and a person's own AI never count.
    pub fn uses_cloud(&self) -> bool {
        let settings = self.settings.get();
        settings.speech.engine == SpeechEngine::Cloud || settings.ai.provider == AiProvider::Hams
    }

    /// JSON `CloudUsage` (`{plan, session: {used, limit, resets_at}, week, fetched_at}`), or
    /// "null" when there is none yet. Blocking when `refresh` (it asks Hams cloud; offline or
    /// signed out it falls back to the last numbers, or the error says why). Words used in a
    /// 5-hour session and a week, shared by every device on the account.
    pub fn cloud_usage_json(&self, refresh: bool) -> Result<String> {
        let Some(account) = self.account.account() else { return Ok("null".into()) };
        let kept = hams_core::cloud_usage::cached(&self.store, &account.id);
        if !refresh {
            return json(&kept);
        }
        match self.runtime.block_on(hams_core::cloud_usage::fetch_from(&self.cloud_url, &self.store, &self.secrets, &account.id)) {
            Ok(usage) => json(&Some(usage)),
            Err(_) if kept.is_some() => json(&kept),
            Err(error) => Err(error.into()),
        }
    }

    /// Whether Hams has a style guide, so the keyboard can show Mine.
    pub fn has_style(&self) -> bool {
        hams_core::mystyle::guide(&self.settings.get()).is_some()
    }

    /// Blocking (calls the AI). Study the kept messages and write the style guide. The person
    /// must have agreed first (`style_study`). A handful of messages, with addresses, links and
    /// long numbers hidden, go to their chosen AI; only the guide is kept, and sent to their account.
    pub fn study_style(&self) -> Result<()> {
        if self.account.account().is_none() {
            return Err(failed(controller::SIGN_IN_FIRST));
        }
        let (_, polisher) = self.style_ai()?;
        self.runtime.block_on(hams_core::mystyle::study(&self.store, &self.settings, polisher.as_ref()))?;
        analytics::track(&self.settings.get(), &self.store, analytics::Event::Used(analytics::Feature::MyStyleMade));
        self.host.on_data_changed();
        // Send it to the account now; the next sync does it if this can't.
        if let Err(error) = self.runtime.block_on(hams_core::mystyle::sync(&self.store, &self.settings, &self.account)) {
            tracing::debug!("My style wasn't sent to the account yet: {error}");
        }
        Ok(())
    }

    /// Blocking (network). Bring this phone and the account to the same style. Returns whether
    /// this phone's guide changed.
    pub fn sync_style(&self) -> Result<bool> {
        let changed = self.runtime.block_on(hams_core::mystyle::sync(&self.store, &self.settings, &self.account))?;
        if changed {
            self.host.on_data_changed();
        }
        Ok(changed)
    }

    /// Blocking (disk). The person's own edit of the guide; empty removes it.
    pub fn edit_style_guide(&self, text: String) -> Result<()> {
        hams_core::mystyle::edit_guide(&self.store, &self.settings, &text)?;
        self.host.on_data_changed();
        Ok(())
    }

    /// Blocking (disk). Forget how the person writes: the kept messages, the numbers and the
    /// guide, here and (at the next sync) with the account.
    pub fn forget_style(&self) -> Result<()> {
        hams_core::mystyle::forget(&self.store, &self.settings)?;
        self.host.on_data_changed();
        Ok(())
    }

    // ---- dictionary, suggestions, snippets ----------------------------------------------------

    pub fn dictionary_json(&self) -> Result<String> {
        json(&self.store.dictionary()?)
    }

    /// Add a word ("Tauri"), or a replacement when `replacement` is set
    /// (`term` is what Whisper hears).
    pub fn dictionary_upsert(&self, term: String, replacement: Option<String>) -> Result<()> {
        let replacement = replacement.filter(|r| !r.trim().is_empty());
        self.store.upsert_dictionary(term.trim(), replacement.as_deref().map(str::trim), "user")?;
        analytics::track(&self.settings.get(), &self.store, analytics::Event::Used(analytics::Feature::WordSaved));
        self.host.on_data_changed();
        Ok(())
    }

    pub fn dictionary_delete(&self, id: i64) -> Result<()> {
        self.store.delete_dictionary(id)?;
        self.host.on_data_changed();
        Ok(())
    }

    pub fn suggestions_json(&self) -> Result<String> {
        json(&self.store.suggestions()?)
    }

    pub fn suggestion_resolve(&self, id: i64, approve: bool) -> Result<()> {
        self.store.resolve_suggestion(id, approve)?;
        self.host.on_data_changed();
        Ok(())
    }

    pub fn snippets_json(&self) -> Result<String> {
        json(&self.store.snippets()?)
    }

    pub fn snippet_upsert(&self, trigger: String, expansion: String) -> Result<()> {
        self.store.upsert_snippet(trigger.trim(), expansion.trim())?;
        analytics::track(&self.settings.get(), &self.store, analytics::Event::Used(analytics::Feature::SnippetSaved));
        self.host.on_data_changed();
        Ok(())
    }

    pub fn snippet_delete(&self, id: i64) -> Result<()> {
        self.store.delete_snippet(id)?;
        self.host.on_data_changed();
        Ok(())
    }

    // ---- styles ---------------------------------------------------------------------------

    /// JSON array of `{id, label, prompt, polish}` for the built-in styles.
    pub fn styles_json(&self) -> Result<String> {
        let guide = hams_core::mystyle::guide(&self.settings.get());
        let styles: Vec<_> = Style::ALL
            .iter()
            // My style is only a choice once Hams has learned one.
            .filter(|s| **s != Style::Mine || guide.is_some())
            .map(|s| {
                serde_json::json!({
                    "id": s, "label": s.label(), "prompt": s.default_prompt(), "polish": s.polish_by_default()
                })
            })
            .collect();
        json(&styles)
    }

    /// Blocking (may call the AI). Run spoken text through a style without
    /// saving anything. Returns `{"text": …, "polished": bool}`.
    pub fn style_try(&self, style: String, text: String) -> Result<String> {
        let style = style_from(&style)?;
        let (settings, polisher) = self.restyler(style)?;
        let dictionary = self.store.dictionary()?;
        let restyled =
            self.runtime.block_on(controller::restyle(&text, style, &settings, &dictionary, polisher.as_ref()))?;
        json(&serde_json::json!({ "text": restyled.text, "polished": restyled.polished }))
    }

    // ---- speech models ----------------------------------------------------------------------

    /// JSON array of phone models: `{id, file, label, size_mb, multilingual,
    /// note, mobile, installed, recommended}`. `recommended` marks the one that
    /// suits the user's languages.
    pub fn models_json(&self) -> Result<String> {
        #[derive(Serialize)]
        struct Listed {
            #[serde(flatten)]
            status: models::ModelStatus,
            recommended: bool,
        }
        let recommended = self.recommended_model();
        let list: Vec<Listed> = models::statuses(true)
            .into_iter()
            .map(|status| Listed { recommended: status.info.id == recommended, status })
            .collect();
        json(&list)
    }

    /// Blocking (network). Download a model; resumes an interrupted download.
    pub fn download_model(&self, id: String, listener: Arc<dyn DownloadListener>) -> Result<()> {
        self.runtime.block_on(models::download(&id, |fraction| listener.on_progress(fraction)))?;
        if self.settings.get().model == id {
            self.warm_up();
        }
        self.host.on_data_changed();
        Ok(())
    }

    pub fn delete_model(&self, id: String) -> Result<()> {
        if self.settings.get().model == id {
            self.stt.release();
        }
        models::delete(&id)?;
        self.host.on_data_changed();
        Ok(())
    }

    /// Whether the selected model is downloaded. Dictating may not need it: `speech_ready`.
    pub fn model_ready(&self) -> bool {
        models::is_installed(&self.settings.get().model)
    }
}


impl HamsEngine {
    /// Save settings with the phone's fixed choices; reload the model if it changed.
    fn apply_settings(&self, incoming: Settings) -> Result<()> {
        let incoming = phone_defaults(incoming);
        let model_changed = self.settings.get().model != incoming.model;
        self.settings.save(incoming)?;
        if model_changed {
            self.warm_up();
        }
        self.host.on_data_changed();
        Ok(())
    }

    /// The engine with a given speech engine (tests use a fake one). The
    /// database lives directly in `data_dir`.
    fn build(
        data_dir: &str,
        host: Arc<dyn Host>,
        vault: Arc<dyn SecretVault>,
        stt: Arc<dyn Transcriber>,
        device: DeviceDetails,
    ) -> Result<Self> {
        // Here, not only in `new`, so tests can never reach the computer's real Hams folder: one of
        // them erases everything, and that used to delete the speech models downloaded on the Mac.
        hams_core::paths::init(data_dir);
        let _ = std::fs::create_dir_all(data_dir);
        let store = Arc::new(Store::open(&std::path::Path::new(data_dir).join("hams.sqlite3"))?);
        let first_run = SettingsStore::is_first_run(&store);
        let settings = Arc::new(SettingsStore::load(Arc::clone(&store)));
        let current = settings.get();
        let mut adjusted = phone_defaults(current.clone());
        if first_run {
            // The shared default is the Mac's; a phone starts on its own smaller model.
            adjusted.model = models::MOBILE_DEFAULT.into();
            // Words appear while you speak from the first dictation; it can be turned
            // off in You -> Clean-up if the battery matters more.
            adjusted.live_preview = true;
            // A phone locks by sliding up from the mic; a first tap that waits for a second one
            // only made the recorder flash and vanish. The switch is still in You -> Clean-up.
            adjusted.double_tap_lock = false;
        }
        // Phones that were set up before words-while-you-speak became the default get it
        // once, too. Asked once only (the marker), so turning it off later sticks.
        if !first_run && store.get_json::<bool>(LIVE_WORDS_DEFAULT_KEY).ok().flatten().is_none() {
            adjusted.live_preview = true;
        }
        let _ = store.set_json(LIVE_WORDS_DEFAULT_KEY, &true);
        if adjusted != current {
            settings.save(adjusted)?;
        }

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("hams-engine")
            .enable_all()
            .build()
            .map_err(|e| failed(format!("Couldn't start the engine: {e}")))?;

        let recorder = Arc::new(PushRecorder::new(Arc::new(HostMic(Arc::clone(&host)))));
        let secrets = Arc::new(SecretCache::new(Arc::new(VaultSecrets(vault))));
        let recording = Arc::new(AtomicBool::new(false));
        let last = Arc::new(Mutex::new(None));
        let written = Arc::new(Written::default());
        let this_device = ThisDevice {
            platform: if cfg!(target_os = "ios") { "ios" } else { "android" }.into(),
            name: device.name,
            app_version: device.app_version,
        };
        let server = account_server(device.test_server.as_deref());
        // The writing rules come from the same server, signed in or not.
        rules::load_cached(&store);
        if !cfg!(test) {
            runtime.spawn(rules::keep_fresh(server.clone(), Some(Arc::clone(&store))));
        }
        let account = AccountState::load(Arc::clone(&store), Arc::clone(&secrets), this_device, server)?;
        {
            let host = Arc::clone(&host);
            account.on_change(move || host.on_account_changed());
        }
        runtime.spawn(Arc::clone(&account).keep_fresh());
        if !cfg!(test) {
            let (store, settings, account, host) = (Arc::clone(&store), Arc::clone(&settings), Arc::clone(&account), Arc::clone(&host));
            runtime.spawn(async move {
                // Not while the app is starting, then every few hours.
                tokio::time::sleep(std::time::Duration::from_secs(45)).await;
                loop {
                    match hams_core::mystyle::sync(&store, &settings, &account).await {
                        Ok(true) => host.on_data_changed(),
                        Ok(false) => {}
                        Err(error) => tracing::debug!("My style sync: {error}"),
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(6 * 3600)).await;
                }
            });
        }
        // On the phone, on Hams cloud, or on the user's own server (Speech engine).
        let mut routed = Routed::new(stt, Arc::clone(&settings), Arc::clone(&secrets));
        let mut cloud_url = stt::cloud_url();
        if let Some(url) = device.test_cloud.filter(|url| stt::is_test_address(url)) {
            cloud_url = url.clone();
            routed = routed.with_cloud_url(url);
        }
        let routed = Arc::new(routed);
        let stt: Arc<dyn Transcriber> = routed.clone();
        let noting = Arc::new(AtomicBool::new(false));
        let deps = Deps {
            recorder: Arc::clone(&recorder) as Arc<dyn Recorder>,
            stt: Arc::clone(&stt),
            desktop: Arc::new(PhoneField { host: Arc::clone(&host), last: Arc::clone(&last), written: Arc::clone(&written), streamed: Mutex::new(None), retracted: std::sync::atomic::AtomicU64::new(0) }),
            polisher: {
                let secrets = Arc::clone(&secrets);
                let cloud_url = cloud_url.clone();
                Arc::new(move |settings| make_polisher(&secrets, settings, &cloud_url))
            },
            ui: Arc::new(HostUi { host: Arc::clone(&host), noting: Arc::clone(&noting) }),
            store: Arc::clone(&store),
            settings: Arc::clone(&settings),
            access: account.clone(),
            voices: Arc::new(hams_core::voices::Installed),
            recording: Arc::clone(&recording),
            // Dictating into Hams's own screens (onboarding's "Try it") should
            // insert like anywhere else, so nothing counts as "self".
            own_pid: -1,
        };
        let controller = {
            let _guard = runtime.enter();
            Controller::spawn(deps)
        };
        Ok(Self { runtime, controller, recorder, store, settings, secrets, stt, routed, host, recording, noting, last, rewritten: Mutex::new(None), written, studying: Mutex::new(()), account, cloud_url })
    }
}

/// JSON `WordDiff` (`{heard: [{kind, words}], written: [...], dropped, added}`)
/// for drawing the Heard / Written pair.
#[uniffi::export]
pub fn word_diff_json(heard: String, written: String) -> String {
    serde_json::to_string(&text::diff_words(&heard, &written)).unwrap_or_else(|_| "{}".into())
}

/// "2 words removed · 1 word changed or added", or "" when only punctuation changed.
#[uniffi::export]
pub fn change_summary(heard: String, written: String) -> String {
    text::change_summary(&text::diff_words(&heard, &written))
}

#[cfg(test)]
mod tests;
