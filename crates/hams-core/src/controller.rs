//! The dictation controller: one actor that owns the whole
//! record → transcribe → clean up → polish → paste flow.
//!
//! Hotkeys, the tray, the overlay and the main window only *send inputs* here.
//! Because a single task processes inputs one at a time, overlapping recordings,
//! double stops and state drift between components can't happen.

use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::FutureExt;
use parking_lot::Mutex;
use serde::Serialize;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::audio::dsp::{self, PieceRules};
use crate::audio::{Captured, RawAudio};
use crate::error::{AppError, AppResult};
use crate::input::{Binding, HotkeyAction};
use crate::llm::styles::{self, Style};
use crate::llm::{self, Polisher, Task};
use crate::notes::{self, NoteOptions};
use crate::desktop::{AppTarget, Delivered, Desktop};
use crate::settings::{DeliveryMode, Settings, SettingsStore, SpeechEngine};
use crate::store::{self, NewHistory, Store};
use crate::stt::{self, CancelFn, SttRequest, Transcriber};
use crate::text;

/// A dictation that is still recording after this long is finished by itself. The recorder
/// stops keeping audio at ten minutes (`audio::push`), so a longer one would only leave the
/// mic open for nothing, and on a phone a recording can now outlive the keyboard.
const MAX_DICTATION: Duration = Duration::from_secs(10 * 60);
/// A press shorter than this is a tap, not a hold.
const TAP: Duration = Duration::from_millis(220);
/// How long to wait for the second tap of a double-tap.
const DOUBLE_TAP_WINDOW: Duration = Duration::from_millis(350);
/// Live preview: how often the recent audio is re-transcribed, and how much of it.
/// The first pass comes sooner, so the first words show within a second of speaking.
const PREVIEW_FIRST: Duration = Duration::from_millis(400);
const PREVIEW_EVERY: Duration = Duration::from_millis(500);
pub const PREVIEW_WINDOW_SECONDS: u32 = 20;
/// Long recordings (voice notes and dictations): transcribe about this much audio
/// at a time while the user is still talking, so only the last piece is left to
/// do when they stop.
const CHUNK_SECONDS: u32 = 30;
/// A note's first piece is short, so the first words show up quickly.
const FIRST_NOTE_CHUNK_SECONDS: u32 = 10;
const CHUNK_POLL: Duration = Duration::from_millis(1_000);
/// How often a dictation written in pieces looks for a pause.
const PIECE_POLL: Duration = Duration::from_millis(250);
/// A last piece shorter than this that came out empty may be real words that look
/// like a Whisper invention on their own ("Thank you."), see [`rejoin_last`].
const SHORT_TAIL_MS: u64 = 3_000;
/// ... if it was spoken about as loudly as the piece before it (within this many dB).
const SAME_VOICE_DB: f32 = 12.0;
/// Preview passes need this much audio before they pick a language, so a
/// one-word start can't lock the preview into the wrong one.
const PREVIEW_LANGUAGE_MIN_SAMPLES: usize = 3 * 16_000;
/// Shorter notes aren't worth an AI summary.
const NOTE_SUMMARY_MIN_WORDS: i64 = 30;
/// A dictation whose speech-to-text failed is kept (memory only) this long for "Try again",
/// and only if it is no longer than this: a minute of audio is a few MB, an hour is not.
const RETRY_KEEP: Duration = Duration::from_secs(10 * 60);
const RETAIN_MAX_SECONDS: f32 = 60.0;
/// Learning from fields: wait for the paste to land, then re-read the field
/// every few seconds until the text has settled after an edit (or give up).
const FIELD_SETTLE: Duration = Duration::from_millis(700);
const FIELD_CHECK_EVERY: Duration = Duration::from_secs(5);
const FIELD_CHECKS: u32 = 12;

// ---- seams -------------------------------------------------------------------

pub trait Recorder: Send + Sync {
    fn start(&self, device: Option<&str>) -> AppResult<()>;
    fn stop(&self) -> AppResult<Captured>;
    fn cancel(&self);
    fn level(&self) -> f32;
    /// Whisper-ready copy of the most recent audio while still recording (live preview).
    fn snapshot(&self) -> Option<Captured> {
        None
    }
    /// Notes mode: take the buffered audio once at least `min_seconds` are in, and keep recording.
    fn drain(&self, _min_seconds: u32) -> Option<Captured> {
        None
    }
    /// A dictation: take what has been said up to a pause, and keep recording.
    /// `first` is set until a piece with words has been taken.
    fn drain_at_pause(&self, _rules: &PieceRules, _first: bool) -> Option<Captured> {
        None
    }
    /// Record the mic together with what the computer plays (a call). Returns
    /// whether the computer's audio is really being recorded; where it can't be,
    /// this is a plain mic recording.
    fn start_with_system_audio(&self, device: Option<&str>) -> AppResult<bool> {
        self.start(device).map(|()| false)
    }
    /// The level of the computer's audio, while it is being recorded.
    fn system_level(&self) -> Option<f32> {
        None
    }
}

/// Where status updates go (the overlay and main window in the real app).
pub trait Ui: Send + Sync {
    fn status(&self, status: &Status);
    fn level(&self, level: f32);
    /// A shortcut or button was used while signed out: show where to sign in.
    fn sign_in_needed(&self) {}
    /// Live preview text while recording.
    fn partial(&self, _text: &str) {}
    /// Notes mode: the transcript so far, for the Notes screen.
    fn note_progress(&self, _text: &str) {}
    /// Notes mode: the level of the computer's audio.
    fn system_level(&self, _level: f32) {}
    /// History, stats or the dictionary changed on disk.
    fn data_changed(&self) {}
}

/// Whether someone is signed in. Dictation, commands and notes need an account.
pub trait Access: Send + Sync {
    fn signed_in(&self) -> bool;
}

pub const SIGN_IN_FIRST: &str = "Sign in to Hams to dictate";
const PASSWORD_FIELD: &str = "Hams doesn't listen in password boxes.";
const RECOVERED: &str = "Hams hit a problem and recovered. Please try again.";
const COPIED_FOR_PASSWORD: &str = "That's a password box, so the text was copied, not typed.";

pub type PolisherFactory = Arc<dyn Fn(&Settings) -> Arc<dyn Polisher> + Send + Sync>;

#[derive(Clone)]
pub struct Deps {
    pub recorder: Arc<dyn Recorder>,
    pub stt: Arc<dyn Transcriber>,
    pub desktop: Arc<dyn Desktop>,
    pub polisher: PolisherFactory,
    pub ui: Arc<dyn Ui>,
    pub store: Arc<Store>,
    pub settings: Arc<SettingsStore>,
    pub access: Arc<dyn Access>,
    /// Read by the keyboard hook so Escape is only swallowed while recording.
    pub recording: Arc<AtomicBool>,
    /// Our own process id: dictating into Hams itself only copies.
    pub own_pid: i64,
}

// ---- status sent to the UI -----------------------------------------------------

/// A recording at least this long (ms) was a deliberate attempt to dictate.
const HEARD_NOTHING_MS: u64 = 1200;
const HEARD_NOTHING: &str = "Couldn't hear you. Speak a bit closer, or use the built-in mic: Bluetooth headsets often cut soft voices.";

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Phase {
    #[default]
    Idle,
    Recording,
    Transcribing,
    Polishing,
    Delivering,
    Done,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Kind {
    #[default]
    Dictate,
    Command,
    /// A long voice note: transcribed in chunks, summarised, saved to Notes, never pasted.
    Note,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Status {
    pub phase: Phase,
    pub kind: Kind,
    /// Hands-free (double-tap or mic button) instead of hold-to-talk.
    pub locked: bool,
    /// Unix ms when recording started, for the overlay timer.
    pub started_at: i64,
    pub message: Option<String>,
    pub text: Option<String>,
    pub app: Option<String>,
    /// Live preview is on for this recording, so the overlay makes room for text.
    pub preview: bool,
    /// This note is a meeting.
    pub meeting: bool,
    /// The computer's audio is being recorded along with the mic.
    pub system_audio: bool,
    /// The recording is still here and "Try again" would send it once more (on an error).
    pub can_retry: bool,
}

// ---- inputs ----------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum Input {
    Hotkey(HotkeyAction),
    /// Mic button in the main window: start hands-free, or finish.
    Toggle,
    /// Slide-up on the phone's mic: a recording being held goes on hands-free.
    Lock,
    /// Finish button in the overlay.
    Stop,
    /// Cancel button in the overlay.
    Cancel,
    /// Start a note, or finish the one being recorded. `None` starts one like the last.
    Note(Option<NoteOptions>),
    PasteLast,
    TapExpired(u64),
    /// A dictation reached [`MAX_DICTATION`]: finish it.
    TooLong(u64),
    Finished(u64),
    /// Send the last dictation that failed in speech-to-text once more.
    Retry,
    /// From a finished job: keep this failed dictation for [`Input::Retry`].
    Retain(Box<Retained>),
}

/// A dictation whose speech-to-text failed, kept in memory only so "Try again" can send it
/// again. Never written to disk, never logged; dropped when the next recording starts, on
/// the next retry, or after [`RETRY_KEEP`].
#[derive(Clone)]
pub struct Retained {
    audio: Arc<RawAudio>,
    target: Option<AppTarget>,
    locked: bool,
    started_at: i64,
}

impl std::fmt::Debug for Retained {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Not the samples: they are what someone said.
        write!(f, "Retained({} samples)", self.audio.samples.len())
    }
}

/// Cheap, cloneable handle used by everything that talks to the controller.
#[derive(Clone)]
pub struct Controller {
    tx: UnboundedSender<Input>,
}

impl Controller {
    /// Must be called from within a Tokio runtime.
    pub fn spawn(deps: Deps) -> Self {
        // A note cut short by a crash or a quit keeps what was transcribed.
        match deps.store.recover_note_drafts() {
            Ok(0) => {}
            Ok(count) => tracing::info!("Recovered {count} unfinished note(s)"),
            Err(error) => tracing::error!("Could not recover unfinished notes: {error}"),
        }
        let (tx, rx) = mpsc::unbounded_channel();
        let actor = Actor { deps, tx: tx.clone(), state: State::Idle, next_session: 1, retained: None };
        tokio::spawn(actor.run(rx));
        Self { tx }
    }

    pub fn send(&self, input: Input) {
        let _ = self.tx.send(input);
    }
}

// ---- the actor -------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Hold,
    /// Released quickly; waiting to see if a second tap follows.
    PendingTap,
    Locked,
}

struct Recording {
    session: u64,
    kind: Kind,
    binding: Binding,
    mode: Mode,
    pressed_at: Instant,
    ignore_next_release: bool,
    target: Option<AppTarget>,
    started_at: i64,
    meter: JoinHandle<()>,
    preview: Option<JoinHandle<()>>,
    /// Set when the recording ends: a preview pass still running then gives up at
    /// once instead of making the final transcription wait for it.
    preview_stop: Arc<AtomicBool>,
    chunks: Option<ChunkTask>,
    note: Option<NoteRun>,
}

/// The note being recorded.
#[derive(Debug, Clone, Copy)]
struct NoteRun {
    /// The row it is saved into as it goes; `None` if that couldn't be created.
    id: Option<i64>,
    options: NoteOptions,
    system_audio: bool,
}

/// The background chunk transcriber of a long recording.
struct ChunkTask {
    stop: tokio::sync::watch::Sender<bool>,
    chunks: JoinHandle<Chunks>,
}

/// What the chunk task hands back when the recording stops.
#[derive(Default)]
struct Chunks {
    /// A note's chunks are already cleaned up; a dictation's are the raw
    /// Whisper text, cleaned once after being joined with the last piece.
    texts: Vec<String>,
    /// Detected from the first chunk with speech, then used for the rest of
    /// the recording so a long one can't switch languages halfway.
    language: Option<String>,
    /// How much audio has been taken from the recording.
    audio_ms: u64,
    /// A stretch of a note couldn't be transcribed (it is marked in the text).
    lost: bool,
    /// The audio behind the last of `texts`, for a dictation written at pauses.
    previous: Option<Arc<RawAudio>>,
    /// The pieces were cut at pauses (sentences), not at a fixed length (paragraphs).
    by_pause: bool,
    /// Every piece of a dictation, as recorded and in order, so a failed dictation can be sent
    /// again as a whole. Memory only; empty for a note.
    heard: Vec<Arc<RawAudio>>,
    /// The dictation is too long to keep for a retry.
    too_long: bool,
    /// A piece of a dictation couldn't be transcribed: what to tell the user. The dictation
    /// then fails as a whole instead of pasting the pieces that did work.
    failure: Option<String>,
    /// "Type while I speak": at least one finished sentence is already in the field. The final
    /// delivery corrects it in place; any other end of the dictation takes it back.
    typed: bool,
}

impl Chunks {
    /// Remember a piece's audio for a retry, unless the recording has got too long.
    fn keep(&mut self, raw: &Arc<RawAudio>) {
        if self.too_long {
            return;
        }
        let seconds = |a: &RawAudio| a.samples.len() as f32 / a.rate.max(1) as f32;
        let total: f32 = self.heard.iter().map(|a| seconds(a)).sum::<f32>() + seconds(raw);
        if total > RETAIN_MAX_SECONDS {
            self.too_long = true;
            self.heard.clear();
        } else {
            self.heard.push(Arc::clone(raw));
        }
    }
}

/// A paragraph of a note written in pieces is at least this long before a new one starts.
const PARAGRAPH_CHARS: usize = 400;

/// A note's pieces as one text. Chunks of half a minute are paragraphs of their own.
/// Pieces cut at pauses are sentences: they run on, and a new paragraph starts at a
/// sentence end once the paragraph is long enough. A stretch that couldn't be
/// transcribed always stands alone.
fn note_text(pieces: &[String], by_pause: bool) -> String {
    if !by_pause {
        return pieces.join("\n\n");
    }
    let mut text = String::new();
    let mut paragraph = 0;
    let mut previous: Option<&String> = None;
    for piece in pieces {
        if let Some(before) = previous {
            let alone = notes::is_lost_marker(before) || notes::is_lost_marker(piece);
            let sentence_ended = before.ends_with(['.', '?', '!']);
            if alone || (sentence_ended && paragraph >= PARAGRAPH_CHARS) {
                text.push_str("\n\n");
                paragraph = 0;
            } else {
                text.push(' ');
                paragraph += 1;
            }
        }
        text.push_str(piece);
        paragraph += piece.chars().count();
        previous = Some(piece);
    }
    text
}

/// What the chunk task and the live preview share.
#[derive(Clone, Default)]
struct PreviewLink {
    /// A chunk is being transcribed. The preview steps aside: the chunk is on the
    /// way to the final text, the preview is only for show.
    chunk_busy: Arc<AtomicBool>,
    /// The raw text of the chunks finished so far, shown before the live words.
    done: Arc<Mutex<String>>,
    /// A polished copy of the first part of `done`, swapped in while the speaker goes on.
    refined: Arc<Mutex<Refined>>,
    /// A polish of the finished pieces is in flight.
    refining: Arc<AtomicBool>,
}

/// The finished pieces after a background polish: `polished` stands in for `source`
/// (the raw text of those pieces) in what is shown. Only ever for show.
#[derive(Default)]
struct Refined {
    source: String,
    polished: String,
}

/// What is needed to polish the finished pieces while the speaker goes on.
#[derive(Clone)]
struct Refiner {
    polisher: Arc<dyn Polisher>,
    style_prompt: String,
    vocabulary: Vec<String>,
    /// Fewer words than this are not worth a call (the same rule as the final polish).
    min_words: i64,
}

/// A recording asks for at most this many background polishes, so a long monologue
/// can't run up a bill for text that is only being previewed.
const MAX_REFINES: u32 = 40;

/// What the overlay shows: the finished pieces (polished, if that has come back) and
/// then the words still being said. Words that came after the polished part are plain.
fn shown_text(done: &str, live: &str, refined: &Refined, options: &text::Options) -> String {
    let join = |a: &str, b: &str| match (a.trim().is_empty(), b.trim().is_empty()) {
        (true, _) => b.trim().to_string(),
        (_, true) => a.trim().to_string(),
        _ => format!("{} {}", a.trim(), b.trim()),
    };
    match done.strip_prefix(refined.source.as_str()).filter(|_| !refined.source.is_empty()) {
        Some(after) => join(&refined.polished, &text::clean(&join(after, live), options)),
        None => text::clean(&join(done, live), options),
    }
}

/// Polish the finished pieces in the background and show the result in place of
/// their raw text. One at a time; when it finishes, anything newer is polished next.
/// What the user finally gets is still made by the final pass.
fn kick_refine(refiner: &Refiner, link: &PreviewLink, ui: &Arc<dyn Ui>, options: &text::Options, stopped: &tokio::sync::watch::Receiver<bool>, count: &Arc<std::sync::atomic::AtomicU32>, emit: bool) {
    if link.refining.swap(true, Ordering::AcqRel) {
        return;
    }
    let (refiner, link, ui, options, stopped, count) =
        (refiner.clone(), link.clone(), Arc::clone(ui), options.clone(), stopped.clone(), Arc::clone(count));
    tokio::spawn(async move {
        loop {
            let source = link.done.lock().clone();
            let words = store::word_count(&source);
            let wanted = !*stopped.borrow()
                && words >= refiner.min_words
                && link.refined.lock().source != source
                && count.fetch_add(1, Ordering::AcqRel) < MAX_REFINES;
            if wanted {
                let cleaned = text::clean(&source, &options);
                let request = llm::Request {
                    task: Task::Polish { transcript: cleaned.clone() },
                    style_prompt: refiner.style_prompt.clone(),
                    vocabulary: refiner.vocabulary.clone(),
                };
                match refiner.polisher.run(request).await {
                    Ok(polished) if llm::prompts::vet_polish(&cleaned, &polished).is_ok() && !*stopped.borrow() => {
                        let refined = Refined { source: source.clone(), polished: polished.trim().to_string() };
                        let now = link.done.lock().clone();
                        // Only while what was polished is still the start of what was said.
                        if now.starts_with(&source) {
                            let view = shown_text(&now, "", &refined, &options);
                            *link.refined.lock() = refined;
                            // With the live preview on, its next pass shows this along with the live words.
                            if emit {
                                ui.partial(&view);
                            }
                        }
                    }
                    Ok(_) => tracing::debug!("A background polish was not used"),
                    Err(error) => tracing::debug!("A background polish failed: {error}"),
                }
            }
            link.refining.store(false, Ordering::Release);
            // A piece may have come in just as this one ended.
            let newer = link.refined.lock().source != *link.done.lock();
            if !wanted || !newer || link.refining.swap(true, Ordering::AcqRel) {
                break;
            }
        }
    });
}

/// Marks a chunk as being transcribed until dropped.
struct BusyGuard(Arc<AtomicBool>);
impl BusyGuard {
    fn new(flag: &Arc<AtomicBool>) -> Self {
        flag.store(true, Ordering::Release);
        Self(Arc::clone(flag))
    }
}
impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Recording {
    /// Stop the background tasks tied to this recording.
    fn stop_tasks(&self) {
        self.meter.abort();
        self.preview_stop.store(true, Ordering::Release);
        if let Some(preview) = &self.preview {
            preview.abort();
        }
        if let Some(chunks) = &self.chunks {
            chunks.chunks.abort();
        }
    }
}

enum State {
    Idle,
    Recording(Recording),
    Processing(u64),
}

struct Actor {
    deps: Deps,
    tx: UnboundedSender<Input>,
    state: State,
    next_session: u64,
    /// The last dictation that failed in speech-to-text, for "Try again" (memory only).
    retained: Option<(Instant, Retained)>,
}

impl Actor {
    async fn run(mut self, mut rx: UnboundedReceiver<Input>) {
        while let Some(input) = rx.recv().await {
            // A bug in one input must not end the actor: with no actor every key press would be
            // ignored for the rest of the session and nothing would say why.
            if AssertUnwindSafe(self.handle(input)).catch_unwind().await.is_err() {
                self.recover();
            }
        }
    }

    /// After a panic in `handle`: close whatever was recording and say so. Never logs the
    /// panic's message, which could hold words that were dictated.
    fn recover(&mut self) {
        tracing::error!("The controller hit a bug and recovered");
        if matches!(self.state, State::Recording(_)) {
            self.cancel();
        }
        self.deps.ui.status(&Status { phase: Phase::Error, message: Some(RECOVERED.into()), ..Status::default() });
    }

    async fn handle(&mut self, input: Input) {
        match input {
            Input::Hotkey(HotkeyAction::Pressed(binding @ (Binding::Dictate | Binding::Command))) => {
                self.on_press(binding).await
            }
            Input::Hotkey(HotkeyAction::Released(binding @ (Binding::Dictate | Binding::Command))) => {
                self.on_release(binding)
            }
            Input::Hotkey(HotkeyAction::Pressed(Binding::PasteLast)) | Input::PasteLast => self.paste_last(),
            Input::Hotkey(HotkeyAction::Released(Binding::PasteLast)) => {}
            // These two act on release: a single key that turns out to be part
            // of a combination is never released here, so nothing starts.
            Input::Hotkey(HotkeyAction::Released(Binding::HandsFree)) => self.hands_free().await,
            Input::Hotkey(HotkeyAction::Released(Binding::Note)) => self.toggle_note(None).await,
            Input::Hotkey(HotkeyAction::Pressed(Binding::HandsFree | Binding::Note)) => {}
            // The shortcut recorder in Settings; the app handles these itself.
            Input::Hotkey(HotkeyAction::Captured(_) | HotkeyAction::CaptureCancelled | HotkeyAction::Probe(_)) => {}
            // Escape never throws away a voice note; only its Discard button does.
            Input::Hotkey(HotkeyAction::Escape) => {
                if !matches!(&self.state, State::Recording(r) if r.kind == Kind::Note) {
                    self.cancel()
                }
            }
            Input::Cancel => self.cancel(),
            Input::Note(options) => self.toggle_note(options).await,
            Input::Hotkey(HotkeyAction::Interrupted(binding)) => {
                if matches!(&self.state, State::Recording(r) if r.binding == binding && r.mode == Mode::Hold) {
                    self.cancel();
                }
            }
            Input::TapExpired(session) => {
                if matches!(&self.state, State::Recording(r) if r.session == session && r.mode == Mode::PendingTap) {
                    self.cancel();
                }
            }
            Input::TooLong(session) => {
                if matches!(&self.state, State::Recording(r) if r.session == session) {
                    tracing::info!("Recording reached {} min: finishing it", MAX_DICTATION.as_secs() / 60);
                    self.finish();
                }
            }
            Input::Toggle => match self.state {
                State::Idle => self.start(Kind::Dictate, Binding::Dictate, Mode::Locked, None).await,
                State::Recording(_) => self.finish(),
                State::Processing(_) => {}
            },
            Input::Lock => {
                if let State::Recording(rec) = &mut self.state {
                    // A press that has not been let go yet turns into a hands-free recording and
                    // its release is ignored. (A first tap waiting for a second has no release coming.)
                    let finger_down = rec.mode == Mode::Hold;
                    if rec.kind != Kind::Note && matches!(rec.mode, Mode::Hold | Mode::PendingTap) {
                        rec.mode = Mode::Locked;
                        rec.ignore_next_release = finger_down;
                        self.deps.ui.status(&recording_status(rec));
                    }
                }
            }
            Input::Stop => {
                if matches!(self.state, State::Recording(_)) {
                    self.finish();
                }
            }
            Input::Finished(session) => {
                if matches!(self.state, State::Processing(s) if s == session) {
                    self.state = State::Idle;
                }
            }
            Input::Retain(retained) => self.retained = Some((Instant::now(), *retained)),
            Input::Retry => self.retry(),
        }
    }

    /// Send the last failed dictation through speech-to-text once more, if it is still here.
    fn retry(&mut self) {
        if !matches!(self.state, State::Idle) {
            return;
        }
        let Some((kept_at, retained)) = self.retained.take() else { return };
        if kept_at.elapsed() > RETRY_KEEP {
            return;
        }
        let session = self.next_session;
        self.next_session += 1;
        let job = Job { session, kind: Kind::Dictate, locked: retained.locked, target: retained.target.clone(), started_at: retained.started_at, note: None };
        self.state = State::Processing(session);
        self.run_job(session, job, None, Some(retained));
    }

    /// Run a finished recording through the pipeline on its own task, then tell the actor.
    fn run_job(&self, session: u64, job: Job, chunks: Option<ChunkTask>, retry: Option<Retained>) {
        let (deps, tx) = (self.deps.clone(), self.tx.clone());
        tokio::spawn(async move {
            let mut keep = None;
            let work = async {
                match (job.kind, chunks) {
                    (Kind::Note, Some(chunks)) => process_note(&deps, job, chunks).await,
                    (_, chunks) => process(&deps, job, chunks, retry, &mut keep).await,
                }
            };
            // A bug while processing must still end the job, or Hams stays "busy" for good.
            if AssertUnwindSafe(work).catch_unwind().await.is_err() {
                tracing::error!("Processing a dictation hit a bug and recovered");
                deps.ui.status(&Status { phase: Phase::Error, message: Some(RECOVERED.into()), ..Status::default() });
            }
            if let Some(retained) = keep {
                let _ = tx.send(Input::Retain(Box::new(retained)));
            }
            let _ = tx.send(Input::Finished(session));
        });
    }

    async fn toggle_note(&mut self, options: Option<NoteOptions>) {
        match &self.state {
            State::Idle => {
                let store = &self.deps.store;
                let options = match options {
                    Some(options) => {
                        if let Err(error) = store.set_json(notes::OPTIONS_KEY, &options) {
                            tracing::warn!("Could not remember the note options: {error}");
                        }
                        options
                    }
                    None => store.get_json(notes::OPTIONS_KEY).ok().flatten().unwrap_or_default(),
                };
                self.start(Kind::Note, Binding::Dictate, Mode::Locked, Some(options)).await
            }
            State::Recording(r) if r.kind == Kind::Note => self.finish(),
            _ => {}
        }
    }

    /// The hands-free key: start a locked dictation, keep a held one, or finish.
    /// It records as the dictate binding, so that key can finish it too.
    async fn hands_free(&mut self) {
        match &mut self.state {
            State::Idle => self.start(Kind::Dictate, Binding::Dictate, Mode::Locked, None).await,
            State::Recording(rec) if rec.kind == Kind::Dictate => {
                if rec.mode == Mode::Locked {
                    self.finish();
                } else {
                    rec.mode = Mode::Locked;
                    rec.ignore_next_release = true;
                    self.deps.ui.status(&recording_status(rec));
                }
            }
            _ => {}
        }
    }

    async fn on_press(&mut self, binding: Binding) {
        let kind = if binding == Binding::Command { Kind::Command } else { Kind::Dictate };
        let finish = match &mut self.state {
            State::Idle => {
                self.start(kind, binding, Mode::Hold, None).await;
                false
            }
            // The mic is busy with a voice note; shortcuts wait until it's done.
            State::Recording(rec) if rec.kind == Kind::Note => false,
            State::Recording(rec) if rec.binding == binding => match rec.mode {
                Mode::PendingTap => {
                    // Second tap: keep recording hands-free.
                    rec.mode = Mode::Locked;
                    rec.ignore_next_release = true;
                    self.deps.ui.status(&recording_status(rec));
                    false
                }
                Mode::Locked => true,
                Mode::Hold => false,
            },
            State::Recording(_) => false,
            State::Processing(_) => {
                tracing::debug!("Ignoring shortcut: still processing the previous dictation");
                false
            }
        };
        if finish {
            self.finish();
        }
    }

    fn on_release(&mut self, binding: Binding) {
        let double_tap = self.deps.settings.get().double_tap_lock;
        let State::Recording(rec) = &mut self.state else { return };
        if rec.binding != binding || rec.kind == Kind::Note {
            return;
        }
        if std::mem::take(&mut rec.ignore_next_release) {
            return;
        }
        if rec.mode != Mode::Hold {
            return;
        }
        if rec.pressed_at.elapsed() >= TAP {
            self.finish();
        } else if double_tap {
            rec.mode = Mode::PendingTap;
            let (tx, session) = (self.tx.clone(), rec.session);
            tokio::spawn(async move {
                tokio::time::sleep(DOUBLE_TAP_WINDOW).await;
                let _ = tx.send(Input::TapExpired(session));
            });
        } else {
            self.cancel();
        }
    }

    async fn start(&mut self, kind: Kind, binding: Binding, mode: Mode, note: Option<NoteOptions>) {
        // Checked before the mic opens: signed out, nothing is recorded.
        if !self.deps.access.signed_in() {
            self.deps.ui.status(&Status { phase: Phase::Error, kind, message: Some(SIGN_IN_FIRST.into()), ..Status::default() });
            self.deps.ui.status(&Status::default());
            self.deps.ui.sign_in_needed();
            return;
        }
        // A new recording replaces the one kept for "Try again".
        self.retained = None;
        let settings = self.deps.settings.get();
        let desktop = Arc::clone(&self.deps.desktop);
        let recorder = Arc::clone(&self.deps.recorder);
        let device = settings.microphone.clone();
        let pressed_at = Instant::now();
        let with_system = note.is_some_and(|n| n.system_audio);
        // A note is never typed anywhere, so what is in front doesn't matter to it.
        let types = kind != Kind::Note;

        let (target, started) = tokio::task::spawn_blocking(move || {
            let target = desktop.frontmost();
            if types && desktop.secure_field(target.as_ref()) {
                return (target, None);
            }
            let started = if with_system {
                recorder.start_with_system_audio(device.as_deref())
            } else {
                recorder.start(device.as_deref()).map(|()| false)
            };
            (target, Some(started))
        })
        .await
        .unwrap_or_else(|e| (None, Some(Err(AppError::Audio(e.to_string())))));

        // Checked before the mic opens: nothing said at a password box is recorded.
        let Some(started) = started else {
            self.deps.ui.status(&Status { phase: Phase::Error, kind, message: Some(PASSWORD_FIELD.into()), ..Status::default() });
            self.deps.ui.status(&Status::default());
            return;
        };
        let system_audio = match started {
            Ok(system_audio) => system_audio,
            Err(error) => {
                self.deps.ui.status(&Status { phase: Phase::Error, kind, message: Some(error.user_message()), ..Status::default() });
                self.deps.ui.status(&Status::default());
                return;
            }
        };
        let note = note.map(|options| {
            let sources = if system_audio { "mic+system" } else { "mic" };
            let id = self
                .deps
                .store
                .start_note(options.meeting, options.project_id, sources)
                .map_err(|e| tracing::error!("Could not create the note: {e}"))
                .ok();
            NoteRun { id, options, system_audio }
        });

        // Escape is only swallowed for dictations; a note leaves the keyboard alone.
        self.deps.recording.store(kind != Kind::Note, Ordering::Release);
        let session = self.next_session;
        self.next_session += 1;
        let meter = {
            let (recorder, ui, tx) = (Arc::clone(&self.deps.recorder), Arc::clone(&self.deps.ui), self.tx.clone());
            let limit = (kind == Kind::Dictate).then_some(MAX_DICTATION);
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_millis(50));
                let began = Instant::now();
                let mut told = false;
                loop {
                    tick.tick().await;
                    if !told && limit.is_some_and(|limit| began.elapsed() >= limit) {
                        told = true;
                        let _ = tx.send(Input::TooLong(session));
                    }
                    ui.level(recorder.level());
                    if let Some(level) = recorder.system_level() {
                        ui.system_level(level);
                    }
                }
            })
        };
        let link = PreviewLink::default();
        let preview_stop = Arc::new(AtomicBool::new(false));
        let preview = (settings.live_preview && kind == Kind::Dictate && preview_possible(&self.deps, &settings))
            .then(|| spawn_preview(&self.deps, &settings, &link, &preview_stop));
        let started_at = store::now_ms();
        let draft = note.and_then(|n| n.id).map(|id| (id, started_at));
        let refiner = (kind == Kind::Dictate).then(|| self.refiner(&settings, target.as_ref())).flatten();
        let chunks = matches!(kind, Kind::Note | Kind::Dictate).then(|| spawn_chunks(&self.deps, &settings, kind, link, draft, refiner, session, target.clone()));
        let rec = Recording {
            session,
            kind,
            binding,
            mode,
            pressed_at,
            ignore_next_release: false,
            target,
            started_at,
            meter,
            preview,
            preview_stop,
            chunks,
            note,
        };
        self.deps.ui.status(&recording_status(&rec));
        self.state = State::Recording(rec);
    }

    /// What polishes the finished sentences while the speaker goes on, if the AI is on and
    /// this app's style gets a polish at all (code apps don't).
    fn refiner(&self, settings: &Settings, target: Option<&AppTarget>) -> Option<Refiner> {
        let polisher = (self.deps.polisher)(settings);
        if !polisher.enabled() {
            return None;
        }
        let resolved = styles::resolve(
            target.map(|t| (t.id.as_str(), t.name.as_str())),
            settings.app_styles,
            &settings.app_rules,
            &settings.style_overrides,
        );
        // A report written piece by piece would repeat its headings.
        (resolved.polish && !resolved.style.is_report()).then(|| Refiner {
            polisher,
            style_prompt: resolved.prompt.clone(),
            vocabulary: text::vocabulary(&self.deps.store.dictionary().unwrap_or_default()),
            min_words: settings.ai.smart_skip_words as i64,
        })
    }

    fn cancel(&mut self) {
        let State::Recording(rec) = std::mem::replace(&mut self.state, State::Idle) else { return };
        rec.stop_tasks();
        self.deps.recording.store(false, Ordering::Release);
        let recorder = Arc::clone(&self.deps.recorder);
        tokio::task::spawn_blocking(move || recorder.cancel());
        if rec.chunks.is_some() && rec.kind == Kind::Dictate {
            // Sentences typed while speaking go away with the dictation they belong to.
            let (desktop, session, target) = (Arc::clone(&self.deps.desktop), rec.session, rec.target.clone());
            tokio::task::spawn_blocking(move || desktop.stream_retract(session, target.as_ref()));
        }
        if let Some(id) = rec.note.and_then(|n| n.id) {
            if let Err(error) = self.deps.store.delete_note(id) {
                tracing::error!("Could not discard the note: {error}");
            }
        }
        self.deps.ui.status(&Status::default());
    }

    fn finish(&mut self) {
        let State::Recording(mut rec) = std::mem::replace(&mut self.state, State::Idle) else { return };
        let chunks = rec.chunks.take();
        rec.stop_tasks();
        self.deps.recording.store(false, Ordering::Release);
        self.state = State::Processing(rec.session);
        let job = Job { session: rec.session, kind: rec.kind, locked: rec.mode == Mode::Locked, target: rec.target, started_at: rec.started_at, note: rec.note };
        self.run_job(rec.session, job, chunks, None);
    }

    fn paste_last(&self) {
        if !matches!(self.state, State::Idle) {
            return;
        }
        let deps = self.deps.clone();
        tokio::task::spawn_blocking(move || {
            let Ok(Some(text)) = deps.store.latest_text() else { return };
            let target = deps.desktop.frontmost();
            let into_self = target.as_ref().is_some_and(|t| t.pid == deps.own_pid);
            let secure = !into_self && deps.desktop.secure_field(target.as_ref());
            let mode = if secure { DeliveryMode::CopyOnly } else { deps.settings.get().delivery };
            if secure {
                deps.ui.status(&Status { phase: Phase::Done, message: Some(COPIED_FOR_PASSWORD.into()), ..Status::default() });
            }
            if let Err(error) = deps.desktop.deliver(&text, target.as_ref(), mode) {
                deps.ui.status(&Status { phase: Phase::Error, message: Some(error.user_message()), ..Status::default() });
            }
        });
    }
}

fn recording_status(rec: &Recording) -> Status {
    Status {
        phase: Phase::Recording,
        kind: rec.kind,
        locked: rec.mode == Mode::Locked,
        started_at: rec.started_at,
        app: rec.target.as_ref().map(|t| t.name.clone()),
        preview: rec.preview.is_some(),
        meeting: rec.note.is_some_and(|n| n.options.meeting),
        system_audio: rec.note.is_some_and(|n| n.system_audio),
        message: call_audio_missing(rec.note).then(|| NO_CALL_AUDIO.to_string()),
        ..Status::default()
    }
}

/// Call audio was asked for and couldn't be started: say so while there's still
/// time to do something about it.
fn call_audio_missing(note: Option<NoteRun>) -> bool {
    note.is_some_and(|n| n.options.system_audio && !n.system_audio)
}

/// Re-transcribe the last few seconds and show it in the overlay. It's a preview
/// only: the pasted text always comes from the final pass, so nothing here can
/// affect the result. It never gets in the way of the final text:
/// - a pass is cancelled as soon as the recording ends or a chunk needs the engine;
/// - the next pass waits at least as long as the last one took, so a slow phone
///   isn't kept busy (and hot) for the whole recording;
/// - the language is picked once, not on every pass.
fn spawn_preview(deps: &Deps, settings: &Settings, link: &PreviewLink, stop: &Arc<AtomicBool>) -> JoinHandle<()> {
    let (recorder, stt, ui) = (Arc::clone(&deps.recorder), Arc::clone(&deps.stt), Arc::clone(&deps.ui));
    let mut request = stt_request(settings, &deps.store.dictionary().unwrap_or_default());
    request.preview = true;
    let options = text::Options { voice_commands: settings.voice_commands, remove_fillers: settings.remove_fillers };
    let (link, stop) = (link.clone(), Arc::clone(stop));
    let cancel: CancelFn = {
        let (stop, busy) = (Arc::clone(&stop), Arc::clone(&link.chunk_busy));
        Arc::new(move || stop.load(Ordering::Acquire) || busy.load(Ordering::Acquire))
    };
    tokio::spawn(async move {
        let mut shown = String::new();
        let mut language_locked = false;
        let mut last_pass = Duration::ZERO;
        let began_recording = Instant::now();
        let mut first_words = true;
        loop {
            // Until words have shown, look again quickly: the first ones matter most.
            let every = if first_words { PREVIEW_FIRST } else { PREVIEW_EVERY };
            tokio::time::sleep(every.max(last_pass)).await;
            if link.chunk_busy.load(Ordering::Acquire) {
                last_pass = Duration::ZERO;
                continue;
            }
            let began = Instant::now();
            let (recorder, stt, cancel, mut pass) = (Arc::clone(&recorder), Arc::clone(&stt), Arc::clone(&cancel), request.clone());
            let lock = !language_locked;
            let heard = tokio::task::spawn_blocking(move || {
                let captured = recorder.snapshot().filter(|c| c.has_speech)?;
                pass.quiet = captured.quiet;
                // Detection is the one place a preview must not be marked as one: a
                // preview pass would only guess, and the guess would get pinned.
                let language = (lock && captured.samples.len() >= PREVIEW_LANGUAGE_MIN_SAMPLES).then(|| {
                    let detect = SttRequest { preview: false, ..pass.clone() };
                    stt.resolve_language(&captured.samples, &detect)
                });
                if let Some(language) = &language {
                    pass.language = language.clone();
                }
                let heard = stt.transcribe_cancellable(&captured.samples, &pass, &cancel).ok();
                Some((language, heard))
            })
            .await
            .ok()
            .flatten();
            last_pass = began.elapsed();
            let Some((language, heard)) = heard else { continue };
            if let Some(language) = language.filter(|l| l != "auto") {
                request.language = language;
                language_locked = true;
            }
            if let Some(heard) = heard {
                let earlier = link.done.lock().clone();
                let text = shown_text(&earlier, &heard, &link.refined.lock(), &options);
                if text != shown {
                    if first_words && !text.is_empty() {
                        first_words = false;
                        // Timing only, never the words.
                        tracing::info!("Live words: first after {} ms of recording", began_recording.elapsed().as_millis());
                    }
                    ui.partial(&text);
                    shown = text;
                }
            }
        }
    })
}

/// A live preview can run: the engine can do a pass on this device right now (a server
/// can't, and a router can only if the device's own model is downloaded).
fn preview_possible(deps: &Deps, settings: &Settings) -> bool {
    deps.stt.can_preview(&stt_request(settings, &[]))
}

/// While recording, take about 30 s of audio at a time (cut at a pause),
/// transcribe it, and keep the text. The first chunk with speech fixes the
/// language. Returns the chunks when told to stop, after finishing the one in
/// flight.
///
/// A voice note cleans each chunk, saves the transcript so far into its row
/// (`draft`: id and start time) and reports it. A dictation keeps the raw
/// Whisper text, so that "scratch that" and the like still work across a chunk
/// boundary once the whole text is cleaned in one go.
#[allow(clippy::too_many_arguments)]
fn spawn_chunks(deps: &Deps, settings: &Settings, kind: Kind, link: PreviewLink, draft: Option<(i64, i64)>, refiner: Option<Refiner>, session: u64, target: Option<AppTarget>) -> ChunkTask {
    let (recorder, stt, ui) = (Arc::clone(&deps.recorder), Arc::clone(&deps.stt), Arc::clone(&deps.ui));
    let desktop = Arc::clone(&deps.desktop);
    // "Type while I speak": a dictation into a field that may be typed into, cut at pauses.
    // The phone's own engine only gets pieces when they were asked for outright (each is another pass).
    let type_wanted = settings.type_while_speaking && kind == Kind::Dictate && !target.as_ref().is_some_and(|t| t.private);
    let dictionary = deps.store.dictionary().unwrap_or_default();
    let store = Arc::clone(&deps.store);
    let mut request = stt_request(settings, &deps.store.dictionary().unwrap_or_default());
    let options = text::Options { voice_commands: settings.voice_commands, remove_fillers: settings.remove_fillers };
    let (pause_pieces, speech) = (settings.pause_pieces, settings.speech.engine);
    // The live preview shows the finished pieces before its own words, if it can run:
    // it can't with a hosted engine, and then the pieces are all there is to show.
    let preview_shows = settings.live_preview && preview_possible(deps, settings);
    let stt_probe = Arc::clone(&stt);
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let chunks = tokio::spawn(async move {
        // A dictation or a note can be cut wherever the speaker pauses (a note's pieces
        // are a little longer, see `PieceRules::note`). Automatic means a Hams server
        // (asked once, then remembered), or Hams cloud when this device can't show live words. The question is asked here, not when
        // recording starts, so it can't delay that.
        let at_pauses = matches!(kind, Kind::Dictate | Kind::Note)
            && match pause_pieces {
                Some(on) => on,
                None if type_wanted && !matches!(speech, SpeechEngine::Local) => true,
                None => match speech {
                    SpeechEngine::Remote => tokio::task::spawn_blocking(move || stt_probe.judges_speech()).await.unwrap_or(false),
                    // Hams cloud with no model on this device to show live words: the finished
                    // sentences are all there is to show while talking, so cut at pauses.
                    SpeechEngine::Cloud => !preview_shows,
                    SpeechEngine::Local => false,
                },
            };
        let language_is_fixed = request.language != "auto";
        let rules = if kind == Kind::Note { PieceRules::note(language_is_fixed) } else { PieceRules::quick(language_is_fixed) };
        let poll = if at_pauses { PIECE_POLL } else { CHUNK_POLL };
        let show = at_pauses && !preview_shows;
        let mut streaming = type_wanted && at_pauses;
        let mut out = Chunks { by_pause: at_pauses, ..Chunks::default() };
        // Only a dictation written in pieces has finished sentences to polish early.
        let refiner = refiner.filter(|_| at_pauses);
        let refines = Arc::new(std::sync::atomic::AtomicU32::new(0));
        loop {
            tokio::select! {
                _ = tokio::time::sleep(poll) => {}
                _ = stopped.changed() => break,
            }
            let (recorder, stt, chunk_request, busy) = (Arc::clone(&recorder), Arc::clone(&stt), request.clone(), Arc::clone(&link.chunk_busy));
            let lock = out.language.is_none();
            let seconds = if kind == Kind::Note && out.audio_ms == 0 { FIRST_NOTE_CHUNK_SECONDS } else { CHUNK_SECONDS };
            let first = out.texts.is_empty();
            let heard = tokio::task::spawn_blocking(move || {
                let captured = if at_pauses {
                    recorder.drain_at_pause(&rules, first)?
                } else {
                    recorder.drain(seconds)?
                };
                let length = captured.duration_ms;
                if !captured.has_speech {
                    return Some((None, Ok(String::new()), length, None));
                }
                // Kept for a retry (a dictation) and for the rejoin rule (pieces at pauses).
                let audio = captured.raw.clone();
                // The live preview steps aside until this chunk is done.
                let _busy = BusyGuard::new(&busy);
                let mut chunk_request = SttRequest { quiet: captured.quiet, raw: captured.raw.clone(), ..chunk_request };
                let language = lock.then(|| stt.resolve_language(&captured.samples, &chunk_request));
                if let Some(language) = &language {
                    chunk_request.language = language.clone();
                }
                Some((language, transcribe_twice(stt.as_ref(), &captured.samples, &chunk_request), length, audio))
            })
            .await
            .ok()
            .flatten();
            let Some((language, heard, length, audio)) = heard else { continue };
            let at = out.audio_ms;
            // Even a chunk with no length counts as the first one being taken.
            out.audio_ms += length.max(1);
            if let Some(language) = language.filter(|l| l != "auto") {
                tracing::info!("Chunk language: {language}");
                request.language = language.clone();
                out.language = Some(language);
            }
            if kind == Kind::Dictate {
                if let Some(raw) = &audio {
                    out.keep(raw);
                }
            }
            let audio = audio.filter(|_| at_pauses);
            let text = match heard {
                Ok(heard) if kind == Kind::Note => text::clean(&heard, &options),
                Ok(heard) => heard.trim().to_string(),
                Err(error) => {
                    tracing::warn!("A chunk of the recording couldn't be transcribed: {error}");
                    if kind != Kind::Note {
                        // Not dropped: a dictation with a missing sentence would be pasted as if
                        // it were all there. It fails as a whole, and can be tried again.
                        out.failure.get_or_insert_with(|| error.user_message());
                        continue;
                    }
                    out.lost = true;
                    notes::lost_marker(at, length)
                }
            };
            if text.is_empty() {
                continue;
            }
            let for_field = streaming.then(|| text.clone());
            out.texts.push(text);
            out.previous = audio;
            // Not once the recording has ended: the final delivery has this piece already.
            if let Some(heard) = for_field.filter(|_| !*stopped.borrow()) {
                let piece = text::strip_controls(&text::apply_replacements(&text::clean(&heard, &options), &dictionary));
                if !piece.trim().is_empty() {
                    let (desktop, target) = (Arc::clone(&desktop), target.clone());
                    if blocking(move || Ok(desktop.stream_piece(session, target.as_ref(), piece.trim()))).await.unwrap_or(false) {
                        out.typed = true;
                    } else {
                        // Not here (a password box, the user moved, no connection): wait for the end.
                        streaming = false;
                    }
                }
            }
            if kind == Kind::Note {
                let so_far = note_text(&out.texts, at_pauses);
                if let Some((id, started_at)) = draft {
                    if let Err(error) = store.update_note_draft(id, &so_far, store::now_ms() - started_at) {
                        tracing::error!("Could not save the note so far: {error}");
                    }
                }
                ui.note_progress(&so_far);
            } else {
                let so_far = out.texts.join(" ");
                *link.done.lock() = so_far.clone();
                // Nothing new is shown once the recording has ended.
                if show && !*stopped.borrow() {
                    ui.partial(&shown_text(&so_far, "", &link.refined.lock(), &options));
                }
                if let Some(refiner) = &refiner {
                    if !*stopped.borrow() {
                        kick_refine(refiner, &link, &ui, &options, &stopped, &refines, show);
                    }
                }
            }
        }
        out
    });
    ChunkTask { stop, chunks }
}

/// The last words after a pause, transcribed on their own, came out empty. Alone,
/// "Thank you." is what Whisper invents from a silent room, so it is dropped; said at
/// the end of a dictation it is real. If the tail was spoken about as loudly as the
/// piece before it, transcribe the two together and return that instead.
fn rejoin_last(stt: &dyn Transcriber, before: &RawAudio, tail: &RawAudio, request: SttRequest) -> Option<String> {
    if before.rate != tail.rate || dsp::peak_voice_db(&tail.samples, tail.rate) < dsp::peak_voice_db(&before.samples, before.rate) - SAME_VOICE_DB {
        return None;
    }
    let raw = RawAudio { samples: [&before.samples[..], &tail.samples[..]].concat(), rate: before.rate };
    let captured = dsp::prepare(&raw.samples, raw.rate);
    if !captured.has_speech {
        return None;
    }
    let request = SttRequest { quiet: captured.quiet, raw: Some(Arc::new(raw)), ..request };
    let both = stt.transcribe(&captured.samples, &request).ok()?;
    Some(both.trim().to_string()).filter(|text| !text.is_empty())
}

/// A long recording can't be asked for again, so a failed piece gets one more try.
fn transcribe_twice(stt: &dyn Transcriber, samples: &[f32], request: &SttRequest) -> AppResult<String> {
    stt.transcribe(samples, request).or_else(|error| {
        tracing::warn!("Transcription failed, trying once more: {error}");
        stt.transcribe(samples, request)
    })
}

const NO_CALL_AUDIO: &str = "Call audio couldn't start. Only your mic is being recorded.";

async fn process_note(deps: &Deps, job: Job, note: ChunkTask) {
    let run = job.note.unwrap_or(NoteRun { id: None, options: NoteOptions::default(), system_audio: false });
    let status = |phase: Phase| Status {
        phase,
        kind: Kind::Note,
        locked: true,
        started_at: job.started_at,
        meeting: run.options.meeting,
        system_audio: run.system_audio,
        ..Status::default()
    };
    // How long the recording was, before the time spent finishing it.
    let duration_ms = (store::now_ms() - job.started_at).max(0);
    deps.ui.status(&status(Phase::Transcribing));

    let _ = note.stop.send(true);
    let Chunks { texts: mut chunks, language, audio_ms, mut lost, by_pause, .. } = note.chunks.await.unwrap_or_default();
    let recorder = Arc::clone(&deps.recorder);
    let rest = match blocking(move || recorder.stop()).await {
        Ok(rest) => rest,
        Err(error) => {
            tracing::warn!("Voice note: {error}");
            Captured::default()
        }
    };
    let settings = deps.settings.get();
    let dictionary = deps.store.dictionary().unwrap_or_default();
    let discard = || {
        if let Some(id) = run.id {
            let _ = deps.store.delete_note(id);
        }
    };
    if rest.has_speech {
        let mut request = stt_request(&settings, &dictionary);
        request.quiet = rest.quiet;
        request.raw = rest.raw.clone();
        if let Some(language) = language {
            request.language = language;
        }
        let (stt, samples, length) = (Arc::clone(&deps.stt), rest.samples, rest.duration_ms);
        match blocking(move || transcribe_twice(stt.as_ref(), &samples, &request)).await {
            Ok(heard) => {
                let options = text::Options { voice_commands: settings.voice_commands, remove_fillers: settings.remove_fillers };
                let text = text::clean(&heard, &options);
                if !text.is_empty() {
                    chunks.push(text);
                }
            }
            Err(error) if chunks.is_empty() => {
                discard();
                return deps.ui.status(&Status { message: Some(error.user_message()), ..status(Phase::Error) });
            }
            Err(error) => {
                tracing::warn!("The end of a voice note couldn't be transcribed: {error}");
                lost = true;
                chunks.push(notes::lost_marker(audio_ms, length));
            }
        }
    }

    let transcript = text::apply_replacements(&note_text(&chunks, by_pause), &dictionary);
    if transcript.trim().is_empty() {
        discard();
        return deps.ui.status(&Status { message: Some("No speech was heard, so no note was saved.".into()), ..status(Phase::Error) });
    }
    deps.ui.note_progress(&transcript);
    // The transcript is safe on disk before the AI is asked anything.
    if let Some(id) = run.id {
        let _ = deps.store.update_note_draft(id, &transcript, duration_ms);
    }

    let polisher = (deps.polisher)(&settings);
    let mut summary = notes::Summary::default();
    let mut notice = lost.then(|| "Part of the recording couldn't be transcribed. It's marked in the note.".to_string());
    if polisher.writes_summaries() && store::word_count(&transcript) >= NOTE_SUMMARY_MIN_WORDS {
        deps.ui.status(&status(Phase::Polishing));
        // Only a note the user didn't file gets a project suggested.
        let projects: Option<Vec<String>> = run
            .options
            .project_id
            .is_none()
            .then(|| deps.store.projects().unwrap_or_default().into_iter().map(|p| p.name).collect());
        let vocabulary = text::vocabulary(&dictionary);
        match notes::summarize(polisher.as_ref(), &transcript, run.options.meeting, projects.as_deref(), &vocabulary).await {
            Ok(found) => summary = found,
            Err(error) => notice = Some(format!("Saved without a summary ({error}).")),
        }
    }
    if summary.title.is_empty() {
        summary.title = notes::fallback_title(&transcript);
    }

    let store = Arc::clone(&deps.store);
    let (title, saved_transcript) = (summary.title.clone(), transcript.clone());
    let saved = blocking(move || {
        let id = match run.id {
            Some(id) => id,
            None => store.start_note(run.options.meeting, run.options.project_id, "mic")?,
        };
        store.finish_note(id, &summary.title, &saved_transcript, &summary.body, duration_ms, &summary.project)
    })
    .await;
    match saved {
        Ok(()) => {
            deps.ui.status(&Status { text: Some(title), message: notice, ..status(Phase::Done) });
            deps.ui.data_changed();
        }
        Err(error) => {
            // Don't lose a long recording to a disk error: put it on the clipboard.
            let _ = deps.desktop.copy(&transcript);
            deps.ui.status(&Status {
                message: Some(format!("Couldn't save the note ({error}). The transcript is on your clipboard.")),
                ..status(Phase::Error)
            });
        }
    }
}

/// Opt-in learning: after a paste, re-read the field. Once the user has edited
/// what Hams wrote and the text has settled, turn short word fixes into
/// dictionary *suggestions*. The field text itself is never stored.
fn spawn_field_learning(deps: &Deps, target: AppTarget, pasted: String) {
    let (desktop, store, ui) = (Arc::clone(&deps.desktop), Arc::clone(&deps.store), Arc::clone(&deps.ui));
    tokio::spawn(async move {
        let read = || {
            let (desktop, target) = (Arc::clone(&desktop), target.clone());
            async move { tokio::task::spawn_blocking(move || desktop.field_text(&target)).await.ok().flatten() }
        };
        tokio::time::sleep(FIELD_SETTLE).await;
        let Some(before) = read().await.filter(|field| field.contains(pasted.trim())) else { return };
        let mut last = before.clone();
        for _ in 0..FIELD_CHECKS {
            tokio::time::sleep(FIELD_CHECK_EVERY).await;
            let Some(now) = read().await else { return };
            if now != before && now == last {
                let learned = text::learn_from_field(&pasted, &before, &now);
                for (heard, correct) in &learned {
                    let _ = store.add_suggestion(heard, correct);
                }
                if !learned.is_empty() {
                    tracing::info!("Learned {} suggestion(s) from an edit in {}", learned.len(), target.name);
                    ui.data_changed();
                }
                return;
            }
            last = now;
        }
    });
}

/// More than half a second of audio that isn't digital silence (peak above about -52 dBFS).
fn has_signal(raw: &crate::audio::RawAudio) -> bool {
    raw.rate > 0
        && raw.samples.len() as u64 * 1000 / raw.rate as u64 >= 600
        && raw.samples.iter().any(|s| s.abs() > 0.0025)
}

fn stt_request(settings: &Settings, dictionary: &[store::DictionaryEntry]) -> SttRequest {
    SttRequest {
        language: settings.language.clone(),
        languages: settings.languages.clone(),
        model: settings.model.clone(),
        vocabulary: text::vocabulary(dictionary),
        // Set per recording, from `Captured::quiet`.
        quiet: false,
        raw: None,
        preview: false,
    }
}

/// A History item rewritten in another style.
#[derive(Debug, Clone, PartialEq)]
pub struct Restyled {
    pub text: String,
    /// False when the AI is off (or the style skips it), so only local rules ran.
    pub polished: bool,
}

/// Rewrite an old dictation in `style`, starting from what Whisper heard so
/// earlier styling doesn't compound. Same pipeline as a live dictation, minus
/// snippets and smart skip: the user asked for this one explicitly.
pub async fn restyle(
    source: &str,
    style: Style,
    settings: &Settings,
    dictionary: &[store::DictionaryEntry],
    polisher: &dyn Polisher,
) -> AppResult<Restyled> {
    let options = text::Options { voice_commands: settings.voice_commands, remove_fillers: settings.remove_fillers };
    let cleaned = text::clean(source, &options);
    if cleaned.is_empty() {
        return Err(AppError::Other("there's no text to rewrite".into()));
    }
    let resolved = styles::configure(style, &settings.style_overrides);
    let polished = polisher.enabled() && resolved.polish;
    let text = if polished {
        let reply = polisher
            .run(llm::Request {
                task: style.task(cleaned.clone()),
                style_prompt: resolved.prompt,
                vocabulary: text::vocabulary(dictionary),
            })
            .await?;
        llm::prompts::vet_polish(&cleaned, &reply).map_err(|why| AppError::Polish(why.into()))?;
        llm::facts::check(&cleaned, &reply, style.is_report())
            .map_err(|slip| AppError::Polish(format!("{slip}, so the rewrite wasn't used")))?;
        reply
    } else {
        cleaned
    };
    Ok(Restyled { text: style.finish(&text::apply_replacements(&text, dictionary)), polished })
}

// ---- the processing pipeline ------------------------------------------------------

struct Job {
    session: u64,
    kind: Kind,
    locked: bool,
    target: Option<AppTarget>,
    started_at: i64,
    note: Option<NoteRun>,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| AppError::Other(e.to_string()))?
}

/// The whole dictation as one recording, for a retry: its pieces and the last bit, as long as
/// it is short enough and was recorded at one rate. `None` means it can't be kept.
fn whole_recording(heard: &[Arc<RawAudio>], tail: Option<&Arc<RawAudio>>, too_long: bool) -> Option<Arc<RawAudio>> {
    if too_long {
        return None;
    }
    let parts: Vec<&Arc<RawAudio>> = heard.iter().chain(tail).collect();
    let first = parts.first()?;
    if parts.len() == 1 {
        return Some(Arc::clone(first));
    }
    if parts.iter().any(|p| p.rate != first.rate) {
        return None;
    }
    let samples = parts.iter().flat_map(|p| p.samples.iter().copied()).collect();
    Some(Arc::new(RawAudio { samples, rate: first.rate }))
}

/// A recording as speech-to-text wants it, with the untouched audio kept for a hosted engine.
fn captured_from(raw: Arc<RawAudio>) -> Captured {
    let mut captured = dsp::prepare(&raw.samples, raw.rate);
    captured.raw = Some(raw);
    captured
}

/// `retry` is a recording kept from a failure: it is sent again as one piece, with nothing
/// read from the recorder. On a speech-to-text failure `keep` gets the recording (if it is
/// short enough), so "Try again" has something to send.
/// Takes back the sentences "Type while I speak" put into the field, unless the delivery
/// already replaced them (it does nothing then). Runs however `process` ends, even in a bug.
struct TypedRun {
    desktop: Arc<dyn Desktop>,
    session: u64,
    target: Option<AppTarget>,
}

impl Drop for TypedRun {
    fn drop(&mut self) {
        self.desktop.stream_retract(self.session, self.target.as_ref());
    }
}

async fn process(deps: &Deps, job: Job, chunks: Option<ChunkTask>, retry: Option<Retained>, keep: &mut Option<Retained>) {
    let released = Instant::now();
    let status = |phase: Phase| Status {
        phase,
        kind: job.kind,
        locked: job.locked,
        started_at: job.started_at,
        app: job.target.as_ref().map(|t| t.name.clone()),
        ..Status::default()
    };
    let fail = |error: AppError| {
        tracing::warn!("Dictation failed: {error}");
        deps.ui.status(&Status { message: Some(error.user_message()), ..status(Phase::Error) });
    };
    // A speech-to-text failure fails the whole dictation (never a pasted part of it) and keeps
    // the recording in memory, so "Try again" can send it once more.
    let give_up = |message: String, whole: Option<Arc<RawAudio>>, keep: &mut Option<Retained>| {
        let can_retry = whole.is_some();
        *keep = whole.map(|audio| Retained { audio, target: job.target.clone(), locked: job.locked, started_at: job.started_at });
        deps.ui.status(&Status { message: Some(message), can_retry, ..status(Phase::Error) });
    };

    deps.ui.status(&status(Phase::Transcribing));
    // A long dictation was already transcribed piece by piece while the user
    // talked; wait for the piece in flight, then only the last bit is left. The
    // mic is closed first: it must not stay open while that piece is finished.
    let chunks = chunks.map(|task| {
        let _ = task.stop.send(true);
        task.chunks
    });
    let recorder = Arc::clone(&deps.recorder);
    let stopped = match &retry {
        Some(again) => Ok(captured_from(Arc::clone(&again.audio))),
        None => blocking(move || recorder.stop()).await,
    };
    let (mut pieces, language, previous, heard, too_long, failure, typed) = match chunks {
        Some(task) => {
            let Chunks { texts, language, previous, heard, too_long, failure, typed, .. } = task.await.unwrap_or_default();
            (texts, language, previous, heard, too_long, failure, typed)
        }
        None => (Vec::new(), None, None, Vec::new(), false, None, false),
    };
    // Sentences already typed into the field are corrected in place by the delivery below. Every other
    // way out of here (an error, nothing worth keeping, a bug) ends with this taking them back.
    let _typed = typed.then(|| TypedRun { desktop: Arc::clone(&deps.desktop), session: job.session, target: job.target.clone() });
    let earlier = pieces.len();
    let mut captured = match stopped {
        Ok(captured) => captured,
        Err(error) => return fail(error),
    };
    tracing::info!(
        "Recording of {} ms: speech {}, quiet {}",
        captured.duration_ms,
        captured.has_speech,
        captured.quiet
    );
    // A piece failed while recording and nothing was said after it: nothing more to try.
    if let (Some(message), false) = (&failure, captured.has_speech) {
        return give_up(message.clone(), whole_recording(&heard, captured.raw.as_ref(), too_long), keep);
    }
    // The device's own speech check is what loses quiet voices. A Hams server looks at the
    // untouched recording with the better check, so give it anything with real signal.
    if !captured.has_speech && pieces.is_empty() {
        if let Some(raw) = captured.raw.clone().filter(|raw| has_signal(raw)) {
            let stt = Arc::clone(&deps.stt);
            if blocking(move || Ok(stt.judges_speech())).await.unwrap_or(false) {
                tracing::info!("No speech found on the device; letting the server decide");
                captured.samples = crate::audio::dsp::resample(&raw.samples, raw.rate, 16_000);
                captured.has_speech = true;
            }
        }
    }
    if !captured.has_speech && pieces.is_empty() {
        tracing::debug!("No speech detected; nothing to do");
        // A deliberate hold with nothing heard is a problem the user can fix, so say
        // so. A brief accidental press stays silent.
        if captured.duration_ms >= HEARD_NOTHING_MS {
            return deps.ui.status(&Status { message: Some(HEARD_NOTHING.into()), ..status(Phase::Error) });
        }
        return deps.ui.status(&Status::default());
    }
    let quiet = captured.quiet;
    let captured_ms = captured.duration_ms;

    let settings = deps.settings.get();
    let dictionary = deps.store.dictionary().unwrap_or_default();
    if captured.has_speech {
        let mut request = stt_request(&settings, &dictionary);
        request.quiet = captured.quiet;
        request.raw = captured.raw.clone();
        if let Some(language) = language {
            request.language = language;
        }
        let (stt, samples) = (Arc::clone(&deps.stt), captured.samples);
        let rejoin = previous
            .zip(captured.raw.clone())
            .filter(|_| captured_ms < SHORT_TAIL_MS)
            .map(|(before, tail)| (before, tail, request.clone()));
        match blocking(move || stt.transcribe(&samples, &request)).await {
            Ok(last) => {
                let last = last.trim();
                if !last.is_empty() {
                    pieces.push(last.to_string());
                } else if let Some((before, tail, request)) = rejoin {
                    let stt = Arc::clone(&deps.stt);
                    if let Ok(Some(both)) = blocking(move || Ok(rejoin_last(stt.as_ref(), &before, &tail, request))).await {
                        if let Some(piece) = pieces.last_mut() {
                            *piece = both;
                        }
                    }
                }
            }
            Err(error) => {
                tracing::warn!("The end of a dictation couldn't be transcribed: {error}");
                return give_up(error.user_message(), whole_recording(&heard, captured.raw.as_ref(), too_long), keep);
            }
        }
    }
    // A piece before this one failed: pasting the rest would hide a missing sentence.
    if let Some(message) = failure {
        return give_up(message, whole_recording(&heard, captured.raw.as_ref(), too_long), keep);
    }
    let mut raw = pieces.join(" ");
    if stt::looks_invented(&raw, quiet) {
        tracing::info!("Dropped a transcript Whisper likely made up from noise ({} chars)", raw.chars().count());
        raw.clear();
    }
    let transcribed_in = released.elapsed();
    let options = text::Options { voice_commands: settings.voice_commands, remove_fillers: settings.remove_fillers };
    let cleaned = text::clean(&raw, &options);
    if cleaned.is_empty() {
        if captured_ms >= HEARD_NOTHING_MS {
            return deps.ui.status(&Status { message: Some(HEARD_NOTHING.into()), ..status(Phase::Error) });
        }
        return deps.ui.status(&Status::default());
    }

    let resolved = styles::resolve(
        job.target.as_ref().map(|t| (t.id.as_str(), t.name.as_str())),
        settings.app_styles,
        &settings.app_rules,
        &settings.style_overrides,
    );
    let style = resolved.style;
    let vocabulary = text::vocabulary(&dictionary);
    let polisher = (deps.polisher)(&settings);

    let (final_text, notice) = match job.kind {
        Kind::Dictate => {
            let snippets = deps.store.snippets().unwrap_or_default();
            if let Some(expansion) = text::expand_snippet(&cleaned, &snippets) {
                (expansion, None)
            } else {
                let long_enough = store::word_count(&cleaned) >= settings.ai.smart_skip_words as i64;
                let (polished, notice) = if polisher.enabled() && resolved.polish && long_enough {
                    deps.ui.status(&status(Phase::Polishing));
                    let request = llm::Request {
                        task: style.task(cleaned.clone()),
                        style_prompt: resolved.prompt.clone(),
                        vocabulary,
                    };
                    match polisher.run(request).await {
                        // What you said goes to a model, so its reply is checked before it is typed.
                        Ok(text) => match llm::prompts::vet_polish(&cleaned, &text) {
                            Ok(()) => match llm::facts::check(&cleaned, &text, style.is_report()) {
                                Ok(()) => (text, None),
                                Err(slip) => {
                                    // The slip quotes what was said, so only the fact of it is logged.
                                    tracing::warn!("AI reply ignored: it changed a number or a \"not\"");
                                    (cleaned.clone(), Some(format!("{slip}. Used your own words.")))
                                }
                            },
                            Err(why) => {
                                tracing::warn!("AI reply ignored: {why}");
                                (cleaned.clone(), Some(format!("{why}. Pasted the plain transcript.")))
                            }
                        },
                        Err(error) => (cleaned.clone(), Some(format!("{}. Pasted the plain transcript.", error.user_message()))),
                    }
                } else {
                    (cleaned.clone(), None)
                };
                (style.finish(&text::apply_replacements(&polished, &dictionary)), notice)
            }
        }
        // Voice notes are handled by `process_note`.
        Kind::Note => return deps.ui.status(&Status::default()),
        Kind::Command => {
            if !polisher.enabled() {
                return fail(AppError::Polish(
                    "command mode needs an AI provider. Choose one in Settings → AI.".into(),
                ));
            }
            deps.ui.status(&status(Phase::Polishing));
            let desktop = Arc::clone(&deps.desktop);
            let target = job.target.clone();
            let allow_copy = style != Style::Code;
            let selection = blocking(move || Ok(desktop.selected_text(target.as_ref(), allow_copy)))
                .await
                .unwrap_or(None);
            let request = llm::Request {
                task: Task::Edit { instruction: cleaned.clone(), selection },
                style_prompt: resolved.prompt.clone(),
                vocabulary,
            };
            match polisher.run(request).await {
                Ok(text) => (text::apply_replacements(&text, &dictionary), None),
                Err(error) => return fail(error),
            }
        }
    };

    // Whatever produced it, only text and line breaks are typed into the user's app.
    let final_text = text::strip_controls(&final_text);
    deps.ui.status(&status(Phase::Delivering));
    let into_self = job.target.as_ref().is_some_and(|t| t.pid == deps.own_pid);
    let private = job.target.as_ref().is_some_and(|t| t.private);
    let mode = if into_self { DeliveryMode::CopyOnly } else { settings.delivery };
    let (desktop, target, text_to_send) = (Arc::clone(&deps.desktop), job.target.clone(), final_text.clone());
    // Focus may have moved to a password box while speaking: nothing is typed into one.
    let delivered = blocking(move || {
        let secure = !into_self && desktop.secure_field(target.as_ref());
        let mode = if secure { DeliveryMode::CopyOnly } else { mode };
        desktop.deliver(&text_to_send, target.as_ref(), mode).map(|how| (how, secure))
    })
    .await;
    let secure = matches!(delivered, Ok((_, true)));
    let delivered = delivered.map(|(how, _)| how);
    tracing::info!(
        "Dictation delivered {} ms after release (transcription {} ms, {earlier} pieces done while recording, {} words)",
        released.elapsed().as_millis(),
        transcribed_in.as_millis(),
        store::word_count(&final_text)
    );

    if settings.learn_from_fields && !into_self && !private && matches!(delivered, Ok(Delivered::Pasted)) {
        if let Some(target) = job.target.clone() {
            spawn_field_learning(deps, target, final_text.clone());
        }
    }

    let delivery = match &delivered {
        Ok(Delivered::Pasted) => "pasted",
        Ok(Delivered::Copied) => "copied",
        Err(_) => "failed",
    };
    match delivered {
        Ok(how) => {
            // A command edits the selection. Copy-only delivery (the setting, or dictating into Hams
            // itself) can't replace it, so say where the edit went instead of looking like it worked.
            let message = secure.then(|| COPIED_FOR_PASSWORD.to_string()).or(notice).or_else(|| {
                (job.kind == Kind::Command && how == Delivered::Copied)
                    .then(|| "Copied. Paste it over your selection to apply the edit.".to_string())
            });
            deps.ui.status(&Status { text: Some(final_text.clone()), message, ..status(Phase::Done) })
        }
        Err(error) => deps.ui.status(&Status {
            text: Some(final_text.clone()),
            message: Some(if private { error.user_message() } else { format!("{} It's saved in History.", error.user_message()) }),
            ..status(Phase::Error)
        }),
    }

    // A private field, or "Don't keep history", asked for nothing to be remembered.
    if private || deps.settings.get().keep_history_days == Some(0) {
        return;
    }
    // Persist after delivery so disk I/O never delays the paste.
    let store = Arc::clone(&deps.store);
    let app = job.target.map(|t| t.name).unwrap_or_default();
    let duration_ms = captured.duration_ms as i64;
    let style_id = style.id();
    // Dictations Hams wrote in the person's own voice, code, reports and commands say nothing new
    // about how they write; a copy for a password box or a failed paste isn't theirs to learn from.
    let learn = settings.learn_style
        && !into_self
        && !secure
        && delivery != "failed"
        && job.kind == Kind::Dictate
        && !matches!(style, Style::Mine | Style::Code)
        && !style.is_report();
    let _ = blocking(move || {
        let saved = store.add_history(&NewHistory {
            text: &final_text,
            raw: &raw,
            app: &app,
            style: style_id,
            delivery,
            duration_ms,
        });
        if learn && saved.is_ok() {
            if let Err(e) = store.add_style_sample("spoken", &app, &final_text) {
                tracing::warn!("Could not keep a message for My style: {e}");
            }
        }
        saved
    })
    .await
    .map_err(|e| tracing::error!("Could not save history: {e}"));
    deps.ui.data_changed();
}

// ---- tests -----------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SpeechSettings;
    use futures_util::future::BoxFuture;
    use parking_lot::Mutex;

    #[derive(Default)]
    struct FakeRecorder {
        starts: Mutex<u32>,
        cancels: Mutex<u32>,
        speech: Mutex<bool>,
        /// Whether recordings count as whispered (`Captured::quiet`).
        quiet: Mutex<bool>,
        /// Voice-note chunks still to hand out from `drain`.
        chunks: Mutex<u32>,
        /// How much audio each `drain` that returned a chunk asked for.
        asked: Mutex<Vec<u32>>,
        /// `stop` returns the untouched recording too, with a faint voice in it.
        faint_raw: Mutex<bool>,
        /// Pieces still to hand out from `drain_at_pause`.
        pauses: Mutex<u32>,
        /// The `first` flag of each `drain_at_pause` that returned a piece.
        firsts: Mutex<Vec<bool>>,
        /// How loud the voice is in the untouched audio of pieces and of the end.
        tail_level: Mutex<Option<f32>>,
        /// Set once the microphone has been closed by `stop`.
        closed: Arc<AtomicBool>,
    }

    /// A second of a voice-band tone, as an untouched recording.
    fn voice(level: f32) -> Arc<RawAudio> {
        let samples = (0..16_000).map(|i| level * (i as f32 * 0.35).sin()).collect();
        Arc::new(RawAudio { samples, rate: 16_000 })
    }
    impl Recorder for FakeRecorder {
        fn start(&self, _: Option<&str>) -> AppResult<()> {
            *self.starts.lock() += 1;
            Ok(())
        }
        fn stop(&self) -> AppResult<Captured> {
            self.closed.store(true, Ordering::SeqCst);
            let raw = (*self.faint_raw.lock()).then(|| Arc::new(crate::audio::RawAudio { samples: vec![0.01; 24_000], rate: 16_000 }));
            let raw = raw.or_else(|| self.tail_level.lock().map(voice));
            Ok(Captured { samples: vec![0.0; 16_000], duration_ms: 1_500, has_speech: *self.speech.lock(), quiet: *self.quiet.lock(), raw })
        }
        fn cancel(&self) {
            *self.cancels.lock() += 1;
        }
        fn level(&self) -> f32 {
            0.5
        }
        fn snapshot(&self) -> Option<Captured> {
            Some(Captured { samples: vec![0.0; 16_000], duration_ms: 1_000, has_speech: *self.speech.lock(), quiet: *self.quiet.lock(), raw: None })
        }
        fn drain(&self, seconds: u32) -> Option<Captured> {
            let mut left = self.chunks.lock();
            (*left > 0).then(|| {
                *left -= 1;
                self.asked.lock().push(seconds);
                Captured { samples: vec![0.0; 16_000], duration_ms: 30_000, has_speech: true, quiet: *self.quiet.lock(), raw: None }
            })
        }
        fn drain_at_pause(&self, _: &PieceRules, first: bool) -> Option<Captured> {
            let mut left = self.pauses.lock();
            (*left > 0).then(|| {
                *left -= 1;
                self.firsts.lock().push(first);
                let raw = self.tail_level.lock().is_some().then(|| voice(0.3));
                Captured { samples: vec![0.0; 16_000], duration_ms: 7_000, has_speech: true, quiet: false, raw }
            })
        }
    }

    #[derive(Default)]
    struct FakeStt {
        text: String,
        /// The language each transcription was asked for.
        languages: Mutex<Vec<String>>,
        /// Whether each transcription was told the audio was quiet.
        quiet: Mutex<Vec<bool>>,
        /// What successive language detections return.
        detections: Mutex<std::collections::VecDeque<String>>,
        /// What successive final/chunk transcriptions return before `text` repeats.
        queue: Mutex<std::collections::VecDeque<AppResult<String>>>,
        /// What a live-preview pass returns, if different from `text`.
        preview: Mutex<Option<String>>,
        /// A preview pass hangs until it is cancelled (like a slow Whisper pass).
        hang_preview: AtomicBool,
        /// A hanging preview pass has started.
        preview_entered: AtomicBool,
        /// A hanging preview pass was told to stop.
        preview_cancelled: AtomicBool,
        /// Behaves like a Hams server: it looks for speech itself.
        judges: AtomicBool,
        /// Like a server alone: a live-preview pass can't run.
        no_preview: AtomicBool,
        /// Whether each transcription was a live-preview pass.
        previews: Mutex<Vec<bool>>,
        /// The first transcription takes until this is set (a slow piece).
        slow_until: Mutex<Option<Arc<AtomicBool>>>,
        /// A slow transcription has started.
        slow_entered: AtomicBool,
        /// Whether what it waited for happened while it was still running.
        slow_saw_it: AtomicBool,
    }
    impl Transcriber for FakeStt {
        fn judges_speech(&self) -> bool {
            self.judges.load(Ordering::SeqCst)
        }
        fn can_preview(&self, _: &SttRequest) -> bool {
            !self.no_preview.load(Ordering::SeqCst)
        }
        fn transcribe(&self, _: &[f32], request: &SttRequest) -> AppResult<String> {
            self.previews.lock().push(request.preview);
            self.languages.lock().push(request.language.clone());
            self.quiet.lock().push(request.quiet);
            let wait = self.slow_until.lock().take();
            if let Some(flag) = wait {
                self.slow_entered.store(true, Ordering::SeqCst);
                for _ in 0..2_000 {
                    if flag.load(Ordering::SeqCst) {
                        self.slow_saw_it.store(true, Ordering::SeqCst);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            self.queue.lock().pop_front().unwrap_or_else(|| Ok(self.text.clone()))
        }
        fn transcribe_cancellable(&self, samples: &[f32], request: &SttRequest, cancel: &CancelFn) -> AppResult<String> {
            if self.hang_preview.load(Ordering::SeqCst) {
                self.preview_entered.store(true, Ordering::SeqCst);
                for _ in 0..5_000 {
                    if cancel() {
                        self.preview_cancelled.store(true, Ordering::SeqCst);
                        return Err(AppError::Transcription("cancelled".into()));
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                return Err(AppError::Transcription("never cancelled".into()));
            }
            if let Some(text) = self.preview.lock().clone() {
                return Ok(text);
            }
            self.transcribe(samples, request)
        }
        fn resolve_language(&self, _: &[f32], request: &SttRequest) -> String {
            self.detections.lock().pop_front().unwrap_or_else(|| request.language.clone())
        }
    }

    #[derive(Default)]
    struct FakeDesktop {
        delivered: Mutex<Vec<(String, DeliveryMode)>>,
        /// "Type while I speak": the sentences typed into the field so far. A delivery replaces
        /// them and a retract takes them back, like the phone does.
        typed: Mutex<Vec<String>>,
        /// What was in the field when a delivery replaced the typed sentences.
        replaced: Mutex<Vec<Vec<String>>>,
        /// Sentences taken back by `stream_retract`.
        taken_back: Mutex<Vec<Vec<String>>>,
        /// How many times `stream_piece` was asked.
        stream_asks: Mutex<u32>,
        /// The field refuses typed pieces (a password box, a lost connection).
        refuse_stream: AtomicBool,
        /// Successive reads of the focused field; the last one repeats.
        fields: Mutex<std::collections::VecDeque<String>>,
        /// Nothing is selected in the target app.
        no_selection: AtomicBool,
        /// The focused field is a password field.
        password: AtomicBool,
        /// The app in front, as (bundle id, name); TextEdit when unset.
        app: Mutex<Option<(String, String)>>,
        /// Whether each selected-text read was allowed to use the copy probe.
        copy_probe: Mutex<Vec<bool>>,
    }
    impl Desktop for FakeDesktop {
        fn frontmost(&self) -> Option<AppTarget> {
            let (id, name) = self.app.lock().clone().unwrap_or(("com.apple.TextEdit".into(), "TextEdit".into()));
            Some(AppTarget { pid: 42, id, name, window: 0, private: false })
        }
        fn stream_piece(&self, _: u64, _: Option<&AppTarget>, piece: &str) -> bool {
            *self.stream_asks.lock() += 1;
            if self.refuse_stream.load(Ordering::SeqCst) {
                return false;
            }
            self.typed.lock().push(piece.to_string());
            true
        }
        fn stream_retract(&self, _: u64, _: Option<&AppTarget>) {
            let typed = std::mem::take(&mut *self.typed.lock());
            if !typed.is_empty() {
                self.taken_back.lock().push(typed);
            }
        }
        fn deliver(&self, text: &str, _: Option<&AppTarget>, mode: DeliveryMode) -> AppResult<Delivered> {
            let typed = std::mem::take(&mut *self.typed.lock());
            if !typed.is_empty() {
                self.replaced.lock().push(typed);
            }
            self.delivered.lock().push((text.to_string(), mode));
            // Like the real desktop: copy-only puts it on the clipboard and pastes nothing.
            Ok(if mode == DeliveryMode::CopyOnly { Delivered::Copied } else { Delivered::Pasted })
        }
        fn copy(&self, _: &str) -> AppResult<()> {
            Ok(())
        }
        fn selected_text(&self, _: Option<&AppTarget>, allow_copy_fallback: bool) -> Option<String> {
            self.copy_probe.lock().push(allow_copy_fallback);
            (!self.no_selection.load(Ordering::SeqCst)).then(|| "hello there".to_string())
        }
        fn secure_field(&self, _: Option<&AppTarget>) -> bool {
            self.password.load(Ordering::SeqCst)
        }
        fn field_text(&self, _: &AppTarget) -> Option<String> {
            let mut fields = self.fields.lock();
            if fields.len() > 1 { fields.pop_front() } else { fields.front().cloned() }
        }
    }

    #[derive(Default)]
    struct FakeAccess {
        signed_out: AtomicBool,
        /// The next check hits a bug (a panic inside the controller itself).
        bug_once: AtomicBool,
    }
    impl Access for FakeAccess {
        fn signed_in(&self) -> bool {
            if self.bug_once.swap(false, Ordering::SeqCst) {
                panic!("a bug in the controller");
            }
            !self.signed_out.load(Ordering::SeqCst)
        }
    }

    #[derive(Default)]
    struct FakeUi {
        sign_in_requests: Mutex<u32>,
        statuses: Mutex<Vec<Status>>,
        partials: Mutex<Vec<String>>,
        notes: Mutex<Vec<String>>,
    }
    impl Ui for FakeUi {
        fn status(&self, status: &Status) {
            self.statuses.lock().push(status.clone());
        }
        fn level(&self, _: f32) {}
        fn sign_in_needed(&self) {
            *self.sign_in_requests.lock() += 1;
        }
        fn partial(&self, text: &str) {
            self.partials.lock().push(text.to_string());
        }
        fn note_progress(&self, text: &str) {
            self.notes.lock().push(text.to_string());
        }
    }

    struct FakePolisher(Option<AppResult<String>>);
    impl Polisher for FakePolisher {
        fn enabled(&self) -> bool {
            self.0.is_some()
        }
        fn run(&self, request: llm::Request) -> BoxFuture<'static, AppResult<String>> {
            let result = match (&self.0, request.task) {
                (Some(Ok(text)), _) if text == "PANIC" => panic!("a bug while processing"),
                (Some(Ok(text)), Task::Edit { selection, .. }) => Ok(format!("{text}|{}", selection.unwrap_or_default())),
                (Some(Ok(text)), _) => Ok(text.clone()),
                (Some(Err(_)), _) => Err(AppError::Polish("offline".into())),
                (None, _) => Err(AppError::Polish("off".into())),
            };
            Box::pin(async move { result })
        }
    }

    struct Harness {
        access: Arc<FakeAccess>,
        controller: Controller,
        recorder: Arc<FakeRecorder>,
        desktop: Arc<FakeDesktop>,
        ui: Arc<FakeUi>,
        stt: Arc<FakeStt>,
        store: Arc<Store>,
        settings: Arc<SettingsStore>,
    }

    fn harness(transcript: &str, polish: Option<AppResult<String>>) -> Harness {
        harness_with(transcript, Arc::new(FakePolisher(polish)))
    }

    /// Hams cloud polish: on, but it doesn't write summaries.
    struct CloudPolisher(Mutex<Vec<String>>);
    impl Polisher for CloudPolisher {
        fn enabled(&self) -> bool {
            true
        }
        fn writes_summaries(&self) -> bool {
            false
        }
        fn run(&self, request: llm::Request) -> BoxFuture<'static, AppResult<String>> {
            self.0.lock().push(format!("{:?}", request.task).chars().take(12).collect());
            Box::pin(async { Err(AppError::Polish("never asked".into())) })
        }
    }

    fn harness_with(transcript: &str, polisher: Arc<dyn Polisher>) -> Harness {
        let recorder = Arc::new(FakeRecorder { speech: Mutex::new(true), ..Default::default() });
        let desktop = Arc::new(FakeDesktop::default());
        let ui = Arc::new(FakeUi::default());
        let store = Arc::new(Store::open_in_memory().unwrap());
        let settings = Arc::new(SettingsStore::load(Arc::clone(&store)));
        let settings_handle = Arc::clone(&settings);
        let stt = Arc::new(FakeStt { text: transcript.into(), ..FakeStt::default() });
        let access = Arc::new(FakeAccess::default());
        let controller = Controller::spawn(Deps {
            access: access.clone(),
            recorder: recorder.clone(),
            stt: stt.clone(),
            desktop: desktop.clone(),
            polisher: Arc::new(move |_| Arc::clone(&polisher)),
            ui: ui.clone(),
            store: store.clone(),
            settings: settings.clone(),
            recording: Arc::new(AtomicBool::new(false)),
            own_pid: 1,
        });
        Harness { access, controller, recorder, desktop, ui, stt, store, settings: settings_handle }
    }

    impl Harness {
        fn send(&self, input: Input) {
            self.controller.send(input);
        }
        fn press(&self) {
            self.send(Input::Hotkey(HotkeyAction::Pressed(Binding::Dictate)));
        }
        fn release(&self) {
            self.send(Input::Hotkey(HotkeyAction::Released(Binding::Dictate)));
        }
        fn delivered(&self) -> Vec<String> {
            self.desktop.delivered.lock().iter().map(|(t, _)| t.clone()).collect()
        }
        fn phases(&self) -> Vec<Phase> {
            self.ui.statuses.lock().iter().map(|s| s.phase).collect()
        }
    }

    async fn settle() {
        for _ in 0..50 {
            tokio::task::yield_now().await;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn signed_out_nothing_records_until_someone_signs_in() {
        let h = harness("hello", None);
        h.access.signed_out.store(true, Ordering::SeqCst);
        for input in [Input::Toggle, Input::Note(None), Input::Hotkey(HotkeyAction::Pressed(Binding::Command))] {
            h.send(input);
        }
        h.press();
        settle().await;
        h.release();
        settle().await;
        assert_eq!(*h.recorder.starts.lock(), 0);
        assert!(h.delivered().is_empty());
        assert_eq!(*h.ui.sign_in_requests.lock(), 4);
        assert!(h.ui.statuses.lock().iter().any(|s| s.message.as_deref() == Some(SIGN_IN_FIRST)));
        assert_eq!(h.phases().last(), Some(&Phase::Idle));

        h.access.signed_out.store(false, Ordering::SeqCst);
        h.send(Input::Toggle);
        settle().await;
        h.send(Input::Stop);
        settle().await;
        assert_eq!(h.delivered(), vec!["Hello"]);
    }

    #[tokio::test(start_paused = true)]
    async fn sliding_up_locks_a_held_recording_and_lifting_the_finger_does_not_end_it() {
        let h = harness("Hello there", None);
        h.press();
        tokio::time::sleep(Duration::from_millis(600)).await;
        h.send(Input::Lock);
        settle().await;
        assert!(h.ui.statuses.lock().iter().any(|s| s.phase == Phase::Recording && s.locked), "the status says hands-free");
        h.release();
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert!(h.delivered().is_empty(), "the lift that follows the lock must not end the recording");
        h.send(Input::Stop);
        settle().await;
        assert_eq!(h.delivered(), vec!["Hello there".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn locking_with_nothing_recording_does_nothing() {
        let h = harness("Hello", None);
        h.send(Input::Lock);
        settle().await;
        assert_eq!(*h.recorder.starts.lock(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn hams_cloud_without_live_words_shows_its_sentences_as_they_finish() {
        let h = harness("hello there", None);
        let speech = SpeechSettings { engine: SpeechEngine::Cloud, ..SpeechSettings::default() };
        h.settings.save(Settings { pause_pieces: None, speech, live_preview: true, ..Settings::default() }).unwrap();
        h.stt.no_preview.store(true, Ordering::SeqCst);
        *h.recorder.pauses.lock() = 1;
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(*h.ui.partials.lock(), vec!["Hello there".to_string()], "no phone model, so the finished sentence is shown");
        h.release();
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn hams_cloud_with_live_words_keeps_one_piece() {
        // The phone's own model shows the words; the cloud writes the pasted text in one go.
        let h = harness("hello there", None);
        let speech = SpeechSettings { engine: SpeechEngine::Cloud, ..SpeechSettings::default() };
        h.settings.save(Settings { pause_pieces: None, speech, live_preview: true, ..Settings::default() }).unwrap();
        *h.recorder.pauses.lock() = 1;
        assert_eq!(pieces_taken(&h).await, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_dictation_left_open_is_finished_after_ten_minutes() {
        let h = harness("Hello", None);
        h.send(Input::Toggle);
        settle().await;
        tokio::time::sleep(MAX_DICTATION - Duration::from_secs(5)).await;
        settle().await;
        assert!(h.delivered().is_empty(), "still recording just before the limit");
        tokio::time::sleep(Duration::from_secs(10)).await;
        settle().await;
        assert_eq!(h.delivered(), vec!["Hello".to_string()], "the limit finishes it like Stop would");
        assert_eq!(h.phases().last(), Some(&Phase::Done));
    }

    #[tokio::test(start_paused = true)]
    async fn hold_to_talk_delivers_and_saves_history() {
        let h = harness("Um, hello world.", None);
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Hello world.".to_string()]);
        assert_eq!(h.phases().last(), Some(&Phase::Done));
        assert_eq!(h.store.history("", 10).unwrap()[0].text, "Hello world.");
        assert_eq!(h.store.history("", 10).unwrap()[0].delivery, "pasted");
    }

    #[tokio::test(start_paused = true)]
    async fn with_keep_history_off_the_text_is_typed_but_not_saved() {
        let h = harness("Um, hello world.", None);
        h.settings.save(Settings { keep_history_days: Some(0), ..Settings::default() }).unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Hello world.".to_string()]);
        assert!(h.store.history("", 10).unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_dictation_is_kept_for_my_style_only_when_learning_is_on() {
        for (settings, kept) in [
            (Settings::default(), 1),
            (Settings { learn_style: false, ..Settings::default() }, 0),
            (Settings { keep_history_days: Some(0), ..Settings::default() }, 0),
        ] {
            let h = harness("um this is a longer sentence", None);
            h.settings.save(settings).unwrap();
            h.press();
            tokio::time::sleep(Duration::from_millis(400)).await;
            h.release();
            settle().await;
            let samples = h.store.style_samples(10).unwrap();
            assert_eq!(samples.len(), kept);
            if let Some(sample) = samples.first() {
                assert_eq!((sample.source.as_str(), sample.text.as_str()), ("spoken", "This is a longer sentence"));
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_decoder_is_told_when_the_recording_was_quiet() {
        for quiet in [false, true] {
            let h = harness("hello world", None);
            *h.recorder.quiet.lock() = quiet;
            h.press();
            tokio::time::sleep(Duration::from_millis(400)).await;
            h.release();
            settle().await;
            assert_eq!(*h.stt.quiet.lock(), vec![quiet], "quiet recording = {quiet}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn live_preview_shows_text_while_recording_only() {
        let h = harness("um live words", None);
        h.settings.save(Settings { live_preview: true, ..Settings::default() }).unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(2_500)).await;
        assert_eq!(*h.ui.partials.lock(), vec!["Live words".to_string()], "unchanged text is sent once");
        assert!(h.ui.statuses.lock().iter().any(|s| s.phase == Phase::Recording && s.preview));
        h.release();
        settle().await;
        let after_release = h.ui.partials.lock().len();
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert_eq!(h.ui.partials.lock().len(), after_release, "preview stops when recording ends");
        assert_eq!(h.delivered(), vec!["Live words".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_pass_of_the_live_preview_still_running_at_stop_is_cancelled() {
        // While a blocking pass runs, the paused clock doesn't auto-advance, so this
        // test steps the clock itself and polls in real time.
        async fn until(what: &str, done: impl Fn() -> bool) {
            for _ in 0..1_000 {
                if done() {
                    return;
                }
                tokio::task::yield_now().await;
                std::thread::sleep(Duration::from_millis(2));
            }
            panic!("timed out waiting for {what}");
        }
        let h = harness("hello there", None);
        h.settings.save(Settings { live_preview: true, ..Settings::default() }).unwrap();
        h.stt.hang_preview.store(true, Ordering::SeqCst);
        h.press();
        tokio::time::sleep(Duration::from_millis(399)).await;
        tokio::time::advance(Duration::from_millis(5)).await; // the first preview pass starts and gets stuck in the engine
        until("the preview pass to start", || h.stt.preview_entered.load(Ordering::SeqCst)).await;
        assert!(h.delivered().is_empty());

        h.release();
        until("the stuck preview pass to be cancelled", || h.stt.preview_cancelled.load(Ordering::SeqCst)).await;
        settle().await;
        assert_eq!(h.delivered(), vec!["Hello there".to_string()], "the final text no longer waits for the preview");
    }

    #[tokio::test(start_paused = true)]
    async fn a_long_dictation_is_transcribed_in_pieces_and_cleaned_as_one_text() {
        let h = harness("unused", None);
        *h.recorder.chunks.lock() = 2;
        *h.stt.queue.lock() = [
            Ok("Send the report to Anna.".to_string()),
            Ok("Um, call Ben about lunch.".to_string()),
            Ok("Scratch that. Thanks a lot.".to_string()),
        ]
        .into();
        h.press();
        tokio::time::sleep(Duration::from_millis(3_500)).await;
        assert_eq!(h.stt.languages.lock().len(), 2, "two chunks were transcribed while recording");
        assert!(h.delivered().is_empty(), "nothing is pasted before the recording ends");
        h.release();
        settle().await;
        assert_eq!(h.stt.languages.lock().len(), 3, "and only the last piece after stop");
        // "Scratch that" at the start of the last piece takes back the sentence before it, across the cut.
        assert_eq!(h.delivered(), vec!["Send the report to Anna. Thanks a lot.".to_string()]);
        let saved = &h.store.history("", 10).unwrap()[0];
        assert_eq!(saved.raw, "Send the report to Anna. Um, call Ben about lunch. Scratch that. Thanks a lot.");
    }

    fn in_pieces(transcript: &str) -> Harness {
        let h = harness(transcript, None);
        h.settings.save(Settings { pause_pieces: Some(true), ..Settings::default() }).unwrap();
        h
    }

    fn heard(h: &Harness, texts: &[&str]) {
        *h.stt.queue.lock() = texts.iter().map(|t| Ok(t.to_string())).collect();
    }

    fn in_pieces_with_ai(polished: &str) -> Harness {
        let h = harness("unused", Some(Ok(polished.to_string())));
        h.settings.save(Settings { pause_pieces: Some(true), ..Settings::default() }).unwrap();
        h
    }

    #[tokio::test(start_paused = true)]
    async fn a_finished_sentence_is_polished_in_place_while_the_speaker_goes_on() {
        let h = in_pieces_with_ai("Send the report to Anna, please.");
        *h.recorder.pauses.lock() = 1;
        heard(&h, &["send the report to anna", "and call ben"]);
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        let partials = h.ui.partials.lock().clone();
        assert_eq!(partials.first().map(String::as_str), Some("Send the report to anna"), "the raw words come first: {partials:?}");
        assert_eq!(partials.last().map(String::as_str), Some("Send the report to Anna, please."), "then the polished sentence replaces them: {partials:?}");
        assert!(h.delivered().is_empty(), "the preview is only for show");
        h.release();
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn too_few_words_are_not_sent_for_a_background_polish() {
        let h = in_pieces_with_ai("Hi, there.");
        *h.recorder.pauses.lock() = 1;
        heard(&h, &["hi there", "ok"]);
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(*h.ui.partials.lock(), vec!["Hi there".to_string()]);
        h.release();
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn no_background_polish_without_an_ai_provider() {
        let h = in_pieces("unused");
        *h.recorder.pauses.lock() = 1;
        heard(&h, &["send the report to anna", "and call ben"]);
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(h.ui.partials.lock().len(), 1);
        h.release();
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn sentences_are_shown_at_each_pause_and_pasted_once_at_the_end() {
        let h = in_pieces("unused");
        *h.recorder.pauses.lock() = 3;
        heard(&h, &["Send the report to Anna.", "Um, call Ben about lunch.", "Scratch that. Thanks a lot.", "Bye for now."]);
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(h.stt.languages.lock().len(), 3, "each piece was transcribed while recording");
        assert!(h.delivered().is_empty(), "nothing is pasted before the recording ends");
        // Shown cleaned: no filler, and "scratch that" has already taken its sentence back.
        assert_eq!(
            *h.ui.partials.lock(),
            vec![
                "Send the report to Anna.".to_string(),
                "Send the report to Anna. call Ben about lunch.".to_string(),
                "Send the report to Anna. Thanks a lot.".to_string(),
            ]
        );
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Send the report to Anna. Thanks a lot. Bye for now.".to_string()]);
        assert_eq!(*h.recorder.firsts.lock(), vec![true, false, false]);
        assert!(h.recorder.asked.lock().is_empty(), "the 30 s chunks are not used as well");
    }

    fn typing_while_speaking(transcript: &str) -> Harness {
        let h = harness(transcript, None);
        h.settings.save(Settings { pause_pieces: Some(true), type_while_speaking: true, ..Settings::default() }).unwrap();
        h
    }

    #[tokio::test(start_paused = true)]
    async fn finished_sentences_are_typed_while_speaking_and_corrected_in_place_at_the_end() {
        let h = typing_while_speaking("unused");
        *h.recorder.pauses.lock() = 2;
        heard(&h, &["Send the report to Anna.", "Um, call Ben about lunch.", "Bye for now."]);
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        // Cleaned sentence by sentence (no filler), and nothing is delivered yet.
        assert_eq!(*h.desktop.typed.lock(), vec!["Send the report to Anna.".to_string(), "Call Ben about lunch.".to_string()]);
        assert!(h.delivered().is_empty());
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Send the report to Anna. call Ben about lunch. Bye for now.".to_string()]);
        assert_eq!(h.desktop.replaced.lock().len(), 1, "the delivery replaced what was typed");
        assert!(h.desktop.typed.lock().is_empty());
        assert!(h.desktop.taken_back.lock().is_empty(), "nothing was left to take back");
        assert_eq!(h.store.history("", 10).unwrap().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_is_typed_while_speaking_unless_it_is_switched_on() {
        let h = in_pieces("unused");
        *h.recorder.pauses.lock() = 2;
        heard(&h, &["One sentence.", "Another sentence.", "The last one."]);
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(*h.desktop.stream_asks.lock(), 0);
        h.release();
        settle().await;
        assert_eq!(h.delivered().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn the_phones_own_engine_is_not_cut_into_pieces_just_for_typing() {
        // type_while_speaking alone, with pieces left on automatic and this device's engine.
        let h = harness("hello there", None);
        h.settings.save(Settings { type_while_speaking: true, ..Settings::default() }).unwrap();
        *h.recorder.pauses.lock() = 2;
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(*h.desktop.stream_asks.lock(), 0);
        assert!(h.recorder.firsts.lock().is_empty());
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Hello there".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_hams_server_is_cut_into_pieces_for_typing_without_asking() {
        let h = hosted(true, None);
        h.settings.save(Settings { type_while_speaking: true, speech: SpeechSettings { engine: SpeechEngine::Remote, ..h.settings.get().speech }, ..Settings::default() }).unwrap();
        *h.recorder.pauses.lock() = 1;
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(*h.desktop.stream_asks.lock(), 1);
        h.release();
        settle().await;
        assert_eq!(h.delivered().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_field_that_refuses_is_asked_once_and_the_text_still_arrives_at_the_end() {
        let h = typing_while_speaking("unused");
        h.desktop.refuse_stream.store(true, Ordering::SeqCst);
        *h.recorder.pauses.lock() = 3;
        heard(&h, &["First one.", "Second one.", "Third one.", "The end."]);
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(*h.desktop.stream_asks.lock(), 1, "it gives up on the first refusal");
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["First one. Second one. Third one. The end.".to_string()]);
        assert!(h.desktop.replaced.lock().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn cancelling_takes_the_typed_sentences_back() {
        let h = typing_while_speaking("unused");
        *h.recorder.pauses.lock() = 2;
        heard(&h, &["Send the report.", "Call Ben."]);
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(h.desktop.typed.lock().len(), 2);
        h.send(Input::Cancel);
        settle().await;
        assert!(h.desktop.typed.lock().is_empty());
        assert_eq!(h.desktop.taken_back.lock().len(), 1);
        assert!(h.delivered().is_empty());
        assert!(h.store.history("", 10).unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_dictation_that_fails_takes_what_it_typed_back() {
        let h = typing_while_speaking("unused");
        *h.recorder.tail_level.lock() = Some(0.3);
        *h.recorder.pauses.lock() = 1;
        *h.stt.queue.lock() = [Ok("Meet me at noon.".to_string()), Err(AppError::Transcription("boom".into()))].into();
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(h.desktop.typed.lock().len(), 1);
        h.release();
        settle().await;
        assert!(h.delivered().is_empty());
        assert!(h.desktop.typed.lock().is_empty(), "no half-written text is left in the field");
        assert_eq!(h.desktop.taken_back.lock().len(), 1);
        assert!(last_error(&h).is_some_and(|e| e.can_retry));
    }

    #[tokio::test(start_paused = true)]
    async fn without_the_setting_nothing_is_cut_at_pauses() {
        let h = harness("hello there", None);
        *h.recorder.pauses.lock() = 1;
        h.press();
        tokio::time::sleep(Duration::from_millis(2_500)).await;
        assert!(h.ui.partials.lock().is_empty());
        h.release();
        settle().await;
        assert!(h.recorder.firsts.lock().is_empty());
        assert_eq!(h.delivered(), vec!["Hello there".to_string()]);
    }

    /// A dictation to a hosted engine, `hams_server` saying whether it is a Hams server.
    fn hosted(hams_server: bool, setting: Option<bool>) -> Harness {
        let h = harness("hello there", None);
        h.stt.judges.store(hams_server, Ordering::SeqCst);
        let speech = SpeechSettings { engine: SpeechEngine::Remote, remote_url: "https://stt.example.com".into(), ..SpeechSettings::default() };
        h.settings.save(Settings { pause_pieces: setting, speech, ..Settings::default() }).unwrap();
        *h.recorder.pauses.lock() = 1;
        h
    }

    async fn pieces_taken(h: &Harness) -> usize {
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        let taken = h.recorder.firsts.lock().len();
        h.release();
        settle().await;
        taken
    }

    #[tokio::test(start_paused = true)]
    async fn a_hams_server_gets_pieces_without_asking() {
        assert_eq!(pieces_taken(&hosted(true, None)).await, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn another_hosted_server_does_not_unless_asked() {
        assert_eq!(pieces_taken(&hosted(false, None)).await, 0);
        assert_eq!(pieces_taken(&hosted(false, Some(true))).await, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn off_means_off_even_for_a_hams_server() {
        assert_eq!(pieces_taken(&hosted(true, Some(false))).await, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn this_computers_own_engine_does_not_get_pieces_unasked() {
        let h = harness("hello there", None);
        h.stt.judges.store(true, Ordering::SeqCst);
        *h.recorder.pauses.lock() = 1;
        assert_eq!(pieces_taken(&h).await, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_hosted_engine_that_cannot_preview_shows_the_pieces_even_with_live_preview_on() {
        let h = hosted(true, None);
        h.stt.no_preview.store(true, Ordering::SeqCst);
        let mut settings = h.settings.get();
        settings.live_preview = true;
        h.settings.save(settings).unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(*h.ui.partials.lock(), vec!["Hello there".to_string()]);
        assert!(h.ui.statuses.lock().iter().all(|s| !s.preview), "no live words are promised");
        h.release();
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_hosted_engine_with_the_phone_model_shows_live_words_and_the_servers_sentences() {
        // The server writes the final text in pieces; this device's model shows the words
        // of the sentence still being said.
        let h = hosted(true, None);
        let mut settings = h.settings.get();
        settings.live_preview = true;
        h.settings.save(settings).unwrap();
        *h.stt.preview.lock() = Some("and call ben".into());
        heard(&h, &["Send the report to Anna."]);
        h.press();
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        let partials = h.ui.partials.lock().clone();
        assert!(h.ui.statuses.lock().iter().any(|s| s.phase == Phase::Recording && s.preview), "live words are promised");
        assert_eq!(partials.last().map(String::as_str), Some("Send the report to Anna. and call ben"), "{partials:?}");
        h.release();
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn live_words_show_within_a_second_of_starting_to_speak() {
        let h = harness("hello there", None);
        h.settings.save(Settings { live_preview: true, ..Settings::default() }).unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert_eq!(*h.ui.partials.lock(), vec!["Hello there".to_string()], "the first pass comes at 400 ms, not a second in");
        assert!(h.stt.previews.lock().iter().any(|p| *p), "the pass is marked as a preview, so a local engine may take its shortcuts");
        h.release();
        settle().await;
        assert!(!h.stt.previews.lock().last().copied().unwrap_or(false), "the final pass is not a preview");
    }

    #[tokio::test(start_paused = true)]
    async fn command_mode_is_not_cut_at_pauses() {
        let h = in_pieces("hello there");
        *h.recorder.pauses.lock() = 1;
        h.send(Input::Hotkey(HotkeyAction::Pressed(Binding::Command)));
        tokio::time::sleep(Duration::from_millis(600)).await;
        h.send(Input::Hotkey(HotkeyAction::Released(Binding::Command)));
        settle().await;
        assert!(h.recorder.firsts.lock().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_note_is_cut_at_pauses_only_when_pieces_are_on() {
        let h = harness("hello there", None);
        h.settings.save(Settings { pause_pieces: Some(false), ..Settings::default() }).unwrap();
        *h.recorder.pauses.lock() = 1;
        h.send(Input::Note(Some(NoteOptions::default())));
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert!(h.recorder.firsts.lock().is_empty(), "off: the half-minute chunks, as before");
    }

    #[tokio::test(start_paused = true)]
    async fn pieces_keep_the_language_of_the_first() {
        let h = in_pieces("the constitution gives the agong his powers");
        h.settings.save(Settings { pause_pieces: Some(true), languages: vec!["en".into(), "ml".into()], ..Settings::default() }).unwrap();
        *h.stt.detections.lock() = ["en", "ml", "ml"].map(String::from).into();
        *h.recorder.pauses.lock() = 2;
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        h.release();
        settle().await;
        assert_eq!(*h.stt.languages.lock(), vec!["en", "en", "en"]);
        assert_eq!(h.stt.detections.lock().len(), 2, "detected once");
    }

    fn last_error(h: &Harness) -> Option<Status> {
        h.ui.statuses.lock().iter().rev().find(|s| s.phase == Phase::Error).cloned()
    }

    #[tokio::test(start_paused = true)]
    async fn a_failing_piece_fails_the_dictation_instead_of_pasting_a_text_with_a_hole() {
        let h = in_pieces("unused");
        *h.recorder.tail_level.lock() = Some(0.3);
        *h.recorder.pauses.lock() = 2;
        let failed = || Err(AppError::Transcription("boom".into()));
        *h.stt.queue.lock() = [Ok("Meet me at noon.".to_string()), failed(), failed(), Ok("Bring the keys.".to_string())].into();
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        h.release();
        settle().await;
        assert!(h.delivered().is_empty(), "nothing partial is pasted");
        let error = last_error(&h).expect("the failure is reported");
        assert!(error.can_retry, "the recording was kept for another try");
    }

    #[tokio::test(start_paused = true)]
    async fn try_again_sends_the_kept_recording_and_pastes_the_whole_text() {
        let h = in_pieces("unused");
        *h.recorder.tail_level.lock() = Some(0.3);
        *h.recorder.pauses.lock() = 2;
        let failed = || Err(AppError::Transcription("boom".into()));
        *h.stt.queue.lock() = [Ok("Meet me at noon.".to_string()), failed(), failed(), Ok("Bring the keys.".to_string())].into();
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        h.release();
        settle().await;
        assert!(h.delivered().is_empty());
        let starts = *h.recorder.starts.lock();

        *h.stt.queue.lock() = [Ok("Meet me at noon. Bring the keys.".to_string())].into();
        h.send(Input::Retry);
        settle().await;
        assert_eq!(h.delivered(), vec!["Meet me at noon. Bring the keys.".to_string()]);
        assert_eq!(*h.recorder.starts.lock(), starts, "the mic is not opened again");
        assert_eq!(h.phases().last(), Some(&Phase::Done));
        // It is used up: a second Try again does nothing.
        h.send(Input::Retry);
        settle().await;
        assert_eq!(h.delivered().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_recording_drops_the_one_kept_for_try_again() {
        let h = harness("unused", None);
        *h.recorder.tail_level.lock() = Some(0.3);
        *h.stt.queue.lock() = [Err(AppError::Transcription("boom".into()))].into();
        h.press();
        tokio::time::sleep(Duration::from_millis(600)).await;
        h.release();
        settle().await;
        assert!(last_error(&h).is_some_and(|e| e.can_retry));
        // Say something else (it works), then Try again must find nothing to send.
        *h.stt.queue.lock() = [Ok("Something new.".to_string())].into();
        h.press();
        tokio::time::sleep(Duration::from_millis(600)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Something new.".to_string()]);
        h.send(Input::Retry);
        settle().await;
        assert_eq!(h.delivered().len(), 1, "the old recording is gone");
    }

    #[tokio::test(start_paused = true)]
    async fn a_recording_too_long_to_keep_is_still_reported_but_not_retried() {
        let h = harness("unused", None);
        *h.stt.queue.lock() = [Err(AppError::Transcription("boom".into()))].into();
        // No untouched audio at all (like a recorder that can't hand it over): nothing to keep.
        h.press();
        tokio::time::sleep(Duration::from_millis(600)).await;
        h.release();
        settle().await;
        let error = last_error(&h).expect("reported");
        assert!(!error.can_retry);
    }

    #[test]
    fn a_dictation_is_kept_whole_only_when_it_is_short_and_at_one_rate() {
        let audio = |seconds: usize, rate: u32| Arc::new(RawAudio { samples: vec![0.1; seconds * rate as usize], rate });
        let kept = whole_recording(&[audio(10, 16_000), audio(10, 16_000)], Some(&audio(5, 16_000)), false).unwrap();
        assert_eq!(kept.samples.len(), 25 * 16_000);
        assert!(whole_recording(&[audio(10, 16_000)], Some(&audio(5, 48_000)), false).is_none(), "rates differ");
        assert!(whole_recording(&[audio(10, 16_000)], None, true).is_none(), "too long");
        assert!(whole_recording(&[], None, false).is_none(), "nothing to keep");
        let mut chunks = Chunks::default();
        for _ in 0..7 {
            chunks.keep(&audio(10, 16_000));
        }
        assert!(chunks.too_long && chunks.heard.is_empty(), "past a minute nothing is kept");
    }

    #[tokio::test(start_paused = true)]
    async fn the_mic_closes_without_waiting_for_the_piece_being_transcribed() {
        async fn until(what: &str, done: impl Fn() -> bool) {
            for _ in 0..2_000 {
                if done() {
                    return;
                }
                tokio::task::yield_now().await;
                std::thread::sleep(Duration::from_millis(2));
            }
            panic!("timed out waiting for {what}");
        }
        let h = in_pieces("hello there");
        *h.recorder.pauses.lock() = 1;
        *h.stt.slow_until.lock() = Some(Arc::clone(&h.recorder.closed));
        h.press();
        tokio::time::sleep(Duration::from_millis(100)).await; // the recording starts
        tokio::time::advance(Duration::from_millis(200)).await; // the first look for a pause
        until("the piece to be in the engine", || h.stt.slow_entered.load(Ordering::SeqCst)).await;
        h.release();
        until("the dictation to be pasted", || !h.delivered().is_empty()).await;
        assert!(h.stt.slow_saw_it.load(Ordering::SeqCst), "the mic was still open while the piece was transcribed");
        assert!(h.ui.partials.lock().is_empty(), "a piece finished after release is not shown");
        assert_eq!(h.delivered(), vec!["Hello there hello there".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn escape_with_pieces_done_pastes_and_saves_nothing() {
        let h = in_pieces("hello there");
        *h.recorder.pauses.lock() = 2;
        h.press();
        tokio::time::sleep(Duration::from_millis(900)).await;
        h.send(Input::Cancel);
        settle().await;
        assert!(h.delivered().is_empty());
        assert!(h.store.history("", 10).unwrap().is_empty());
        assert_eq!(*h.recorder.cancels.lock(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_short_ending_that_looks_invented_on_its_own_is_heard_with_the_piece_before() {
        let h = in_pieces("unused");
        *h.recorder.pauses.lock() = 1;
        *h.recorder.tail_level.lock() = Some(0.3);
        // The engine drops a lone "Thank you." (it hands back nothing).
        heard(&h, &["See you on Friday.", "", "See you on Friday. Thank you."]);
        h.press();
        tokio::time::sleep(Duration::from_millis(600)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["See you on Friday. Thank you.".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_ending_is_not_transcribed_again() {
        let h = in_pieces("unused");
        *h.recorder.pauses.lock() = 1;
        // Far quieter than the speech before it: room noise, not words.
        *h.recorder.tail_level.lock() = Some(0.002);
        heard(&h, &["See you on Friday.", ""]);
        h.press();
        tokio::time::sleep(Duration::from_millis(600)).await;
        h.release();
        settle().await;
        assert_eq!(h.stt.languages.lock().len(), 2);
        assert_eq!(h.delivered(), vec!["See you on Friday.".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_long_dictation_keeps_the_language_of_its_first_chunk() {
        let h = harness("the constitution gives the agong his powers", None);
        h.settings.save(Settings { languages: vec!["en".into(), "ml".into()], ..Settings::default() }).unwrap();
        *h.stt.detections.lock() = ["en", "ml", "ml"].map(String::from).into();
        *h.recorder.chunks.lock() = 1;
        h.press();
        tokio::time::sleep(Duration::from_millis(2_500)).await;
        h.release();
        settle().await;
        assert_eq!(*h.stt.languages.lock(), vec!["en", "en"], "the last piece reuses the chunk's language");
        assert_eq!(h.stt.detections.lock().len(), 2, "detected once");
    }

    #[tokio::test(start_paused = true)]
    async fn a_failing_last_piece_fails_the_dictation_and_keeps_it_for_a_retry() {
        let h = harness("unused", None);
        *h.recorder.tail_level.lock() = Some(0.3);
        *h.recorder.chunks.lock() = 1;
        *h.stt.queue.lock() = [Ok("Meet me at noon.".to_string()), Err(AppError::Transcription("boom".into()))].into();
        h.press();
        tokio::time::sleep(Duration::from_millis(2_500)).await;
        h.release();
        settle().await;
        assert!(h.delivered().is_empty(), "the end is missing, so nothing half-written is pasted");
        assert!(last_error(&h).is_some_and(|e| e.can_retry));
    }

    #[tokio::test(start_paused = true)]
    async fn a_failing_only_piece_is_reported() {
        let h = harness("unused", None);
        *h.stt.queue.lock() = [Err(AppError::Transcription("boom".into()))].into();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert!(h.delivered().is_empty());
        assert_eq!(h.phases().last(), Some(&Phase::Error));
    }

    #[tokio::test(start_paused = true)]
    async fn the_preview_shows_finished_chunks_before_the_live_words() {
        let h = harness("unused", None);
        h.settings.save(Settings { live_preview: true, ..Settings::default() }).unwrap();
        *h.recorder.chunks.lock() = 1;
        *h.stt.queue.lock() = [Ok("first part".to_string())].into();
        *h.stt.preview.lock() = Some("second part".to_string());
        h.press();
        tokio::time::sleep(Duration::from_millis(3_500)).await;
        let partials = h.ui.partials.lock().clone();
        assert_eq!(partials.last().map(String::as_str), Some("First part second part"), "{partials:?}");
        h.release();
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn voice_note_is_chunked_summarised_and_saved_not_pasted() {
        let spoken = "we agreed to ship the launch on friday and the team will write the notes tonight";
        let h = harness(spoken, Some(Ok("Launch plan.\n\n- Ship on Friday".into())));
        let mut settings = Settings::default();
        settings.ai.provider = crate::settings::AiProvider::Gemini;
        h.settings.save(settings).unwrap();
        *h.recorder.chunks.lock() = 2;

        h.send(Input::Note(None));
        tokio::time::sleep(Duration::from_millis(3_500)).await;
        assert_eq!(h.ui.notes.lock().len(), 2, "each chunk reports progress while recording");

        // The mic is busy: dictation shortcuts and Escape leave the note alone.
        h.press();
        h.release();
        h.send(Input::Hotkey(HotkeyAction::Escape));
        settle().await;
        assert_eq!(*h.recorder.starts.lock(), 1);
        assert_eq!(*h.recorder.cancels.lock(), 0);

        h.send(Input::Note(None));
        settle().await;
        assert!(h.delivered().is_empty(), "notes are never pasted");
        let notes = h.store.notes("").unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "Launch plan");
        assert_eq!(notes[0].summary, "- Ship on Friday");
        assert_eq!(notes[0].transcript.split("\n\n").count(), 3, "two chunks plus the tail");
        let last = h.ui.statuses.lock().last().cloned().unwrap();
        assert_eq!((last.phase, last.kind), (Phase::Done, Kind::Note));
        assert!(h.store.history("", 10).unwrap().is_empty());
    }

    #[test]
    fn pieces_of_a_note_run_on_and_a_long_paragraph_breaks_at_a_sentence_end() {
        let s = |t: &str| t.to_string();
        // Half-minute chunks stay paragraphs, as they always were.
        assert_eq!(note_text(&[s("One."), s("Two.")], false), "One.\n\nTwo.");
        // Sentences cut at pauses run on.
        assert_eq!(note_text(&[s("One."), s("Two"), s("three.")], true), "One. Two three.");
        let long = "word ".repeat(90) + "end.";
        let text = note_text(&[long.clone(), s("Next sentence."), s("And one more.")], true);
        assert_eq!(text, format!("{long}\n\nNext sentence. And one more."));
        // A long paragraph does not break in the middle of a sentence.
        let open = "word ".repeat(90);
        assert!(!note_text(&[s(open.trim_end()), s("goes on.")], true).contains("\n\n"));
        // A stretch that could not be transcribed stands alone.
        let lost = notes::lost_marker(60_000, 7_000);
        assert_eq!(note_text(&[s("Before."), lost.clone(), s("After.")], true), format!("Before.\n\n{lost}\n\nAfter."));
    }

    #[tokio::test(start_paused = true)]
    async fn a_note_in_pieces_shows_each_sentence_as_it_is_heard_and_is_saved_as_one_paragraph() {
        let h = harness("unused", None);
        h.settings.save(Settings { pause_pieces: Some(true), ..Settings::default() }).unwrap();
        *h.recorder.pauses.lock() = 2;
        heard(&h, &["We agreed to ship on Friday.", "Anna writes the notes.", "Thanks everyone."]);

        h.send(Input::Note(None));
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(
            *h.ui.notes.lock(),
            vec!["We agreed to ship on Friday.".to_string(), "We agreed to ship on Friday. Anna writes the notes.".to_string()],
            "the note grows a sentence at a time while recording"
        );
        assert!(h.recorder.asked.lock().is_empty(), "no half-minute chunks");
        assert_eq!(*h.recorder.firsts.lock(), vec![true, false]);

        h.send(Input::Note(None));
        settle().await;
        let notes = h.store.notes("").unwrap();
        assert_eq!(notes[0].transcript, "We agreed to ship on Friday. Anna writes the notes. Thanks everyone.");
    }

    #[tokio::test(start_paused = true)]
    async fn voice_note_keeps_the_language_of_its_first_chunk() {
        let h = harness("the constitution gives the agong his powers", None);
        h.settings.save(Settings { languages: vec!["en".into(), "ml".into()], ..Settings::default() }).unwrap();
        // Later detections would disagree; they must never be asked.
        *h.stt.detections.lock() = ["en", "ml", "ml"].map(String::from).into();
        *h.recorder.chunks.lock() = 2;

        h.send(Input::Note(None));
        tokio::time::sleep(Duration::from_millis(3_500)).await;
        h.send(Input::Note(None));
        settle().await;
        assert_eq!(*h.stt.languages.lock(), vec!["en", "en", "en"], "two chunks and the tail, all in English");
        assert_eq!(h.stt.detections.lock().len(), 2, "detected once, from the first chunk");
    }

    #[tokio::test(start_paused = true)]
    async fn a_note_is_saved_while_it_records_and_discarding_removes_it() {
        let h = harness("we agreed to ship the launch on friday", None);
        *h.recorder.chunks.lock() = 2;
        h.send(Input::Note(Some(NoteOptions { meeting: true, ..NoteOptions::default() })));
        tokio::time::sleep(Duration::from_millis(3_500)).await;
        assert_eq!(*h.recorder.asked.lock(), vec![FIRST_NOTE_CHUNK_SECONDS, CHUNK_SECONDS]);
        assert!(h.store.notes("").unwrap().is_empty(), "not listed while recording");
        // What a crash now would leave behind.
        assert_eq!(h.store.recover_note_drafts().unwrap(), 1);
        let saved = h.store.notes("").unwrap();
        assert_eq!((saved[0].kind.as_str(), saved[0].transcript.split("\n\n").count()), ("meeting", 2));
        h.store.delete_note(saved[0].id).unwrap();
        h.send(Input::Cancel);
        settle().await;

        *h.recorder.chunks.lock() = 1;
        h.send(Input::Note(None));
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        h.send(Input::Cancel);
        settle().await;
        assert_eq!(h.store.recover_note_drafts().unwrap(), 0, "a discarded note leaves no draft");
    }

    #[tokio::test(start_paused = true)]
    async fn a_meeting_without_call_audio_says_so_and_still_records() {
        let h = harness("hello", None);
        h.send(Input::Note(Some(NoteOptions { meeting: true, system_audio: true, ..NoteOptions::default() })));
        settle().await;
        let status = h.ui.statuses.lock().last().cloned().unwrap();
        assert_eq!((status.phase, status.system_audio), (Phase::Recording, false));
        assert_eq!(status.message.as_deref(), Some(NO_CALL_AUDIO));
        h.send(Input::Cancel);
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_chunk_that_fails_twice_is_marked_not_dropped() {
        let h = harness("the rest of it", None);
        let fail = || Err(AppError::Transcription("server fell over".into()));
        // The first chunk fails and so does its retry; the second recovers on retry.
        *h.stt.queue.lock() = [fail(), fail(), fail(), Ok("second part".to_string())].into();
        *h.recorder.chunks.lock() = 2;
        h.send(Input::Note(None));
        tokio::time::sleep(Duration::from_millis(3_500)).await;
        h.send(Input::Note(None));
        settle().await;
        let note = &h.store.notes("").unwrap()[0];
        assert!(note.transcript.starts_with("[Couldn't transcribe 0:30 of audio at 0:00]"), "{}", note.transcript);
        assert!(note.transcript.contains("Second part"), "{}", note.transcript);
        let done = h.ui.statuses.lock().last().cloned().unwrap();
        assert!(done.message.unwrap().contains("marked"));
    }

    #[tokio::test(start_paused = true)]
    async fn an_unfiled_note_gets_a_project_suggested_and_a_filed_one_does_not() {
        let spoken = "we agreed to ship the launch on friday and the team will write the notes tonight";
        let h = harness(spoken, Some(Ok("Launch plan\n\n- Ship on Friday\nProject: launch".into())));
        let mut settings = Settings::default();
        settings.ai.provider = crate::settings::AiProvider::Gemini;
        h.settings.save(settings).unwrap();
        let launch = h.store.add_project("Launch").unwrap();

        // Two chunks and the tail, enough words for a summary.
        *h.recorder.chunks.lock() = 2;
        h.send(Input::Note(None));
        tokio::time::sleep(Duration::from_millis(3_500)).await;
        h.send(Input::Note(None));
        settle().await;
        let note = h.store.notes("").unwrap()[0].clone();
        assert_eq!((note.suggested_project.as_str(), note.project_id), ("Launch", None), "suggested, never filed by itself");
        h.store.delete_note(note.id).unwrap();

        *h.recorder.chunks.lock() = 2;
        h.send(Input::Note(Some(NoteOptions { project_id: Some(launch), ..NoteOptions::default() })));
        tokio::time::sleep(Duration::from_millis(3_500)).await;
        h.send(Input::Note(None));
        settle().await;
        let note = &h.store.notes("").unwrap()[0];
        assert_eq!((note.project_id, note.suggested_project.as_str()), (Some(launch), ""));
    }

    #[tokio::test(start_paused = true)]
    async fn a_note_with_hams_cloud_polish_is_saved_with_a_plain_title_and_never_sent_for_a_summary() {
        let spoken = "we agreed to ship the launch on friday and the team will write the notes tonight and send them to everyone on thursday";
        let cloud = Arc::new(CloudPolisher(Mutex::new(vec![])));
        let h = harness_with(spoken, cloud.clone());
        h.send(Input::Note(Some(NoteOptions { meeting: true, ..NoteOptions::default() })));
        tokio::time::sleep(Duration::from_millis(500)).await;
        h.send(Input::Note(None));
        settle().await;
        let note = &h.store.notes("").unwrap()[0];
        assert!(note.summary.is_empty() && !note.title.is_empty());
        assert!(cloud.0.lock().is_empty(), "the transcript of a recording never goes to Hams cloud polish");
        let done = h.ui.statuses.lock().last().cloned().unwrap();
        assert!(!done.message.unwrap_or_default().contains("without a summary"), "no error for something it never tried");
    }

    #[tokio::test(start_paused = true)]
    async fn short_note_without_ai_gets_a_title_from_its_words() {
        let h = harness("buy milk eggs and bread on the way home tonight please", None);
        h.send(Input::Note(None));
        tokio::time::sleep(Duration::from_millis(500)).await;
        h.send(Input::Note(None));
        settle().await;
        let notes = h.store.notes("").unwrap();
        assert_eq!(notes[0].title, "Buy milk eggs and bread on the…");
        assert!(notes[0].summary.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn edits_in_the_target_field_become_suggestions_when_opted_in() {
        let h = harness("ship the hams build", None);
        h.settings.save(Settings { learn_from_fields: true, ..Settings::default() }).unwrap();
        *h.desktop.fields.lock() = ["Ship the hams build", "Ship the Hams build", "Ship the Hams build"]
            .map(String::from)
            .into();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        tokio::time::sleep(Duration::from_secs(12)).await;
        let suggestions = h.store.suggestions().unwrap();
        assert_eq!(suggestions.len(), 1);
        assert_eq!((suggestions[0].heard.as_str(), suggestions[0].correct.as_str()), ("hams", "Hams"));
    }

    #[tokio::test(start_paused = true)]
    async fn fields_are_not_read_unless_opted_in() {
        let h = harness("ship the hams build", None);
        *h.desktop.fields.lock() = ["Ship the hams build", "Ship the Hams build"].map(String::from).into();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        tokio::time::sleep(Duration::from_secs(12)).await;
        assert!(h.store.suggestions().unwrap().is_empty());
        assert_eq!(h.desktop.fields.lock().len(), 2, "the field was never read");
    }

    #[tokio::test(start_paused = true)]
    async fn app_rule_and_style_override_shape_the_polish_request() {
        use crate::llm::styles::{AppRule, StyleOverride};
        let h = harness("please send the report today", Some(Ok("Polished.".into())));
        let mut settings = Settings::default();
        settings.ai.provider = crate::settings::AiProvider::Gemini;
        settings.app_rules = vec![AppRule { app: "textedit".into(), style: Style::Code }];
        h.settings.save(settings).unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        // Code style skips AI by default, so the cleaned transcript is pasted as-is.
        assert_eq!(h.delivered(), vec!["Please send the report today".to_string()]);
        assert_eq!(h.store.history("", 1).unwrap()[0].style, "code");

        let mut settings = h.settings.get();
        settings.style_overrides.insert(Style::Code, StyleOverride { prompt: None, polish: Some(true) });
        h.settings.save(settings).unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered().last().map(String::as_str), Some("Polished."));
    }

    #[tokio::test(start_paused = true)]
    async fn an_app_pinned_to_a_report_style_gets_a_report() {
        use crate::llm::styles::AppRule;
        let report = "Shift log\n\nAlarms and events\n- Feeder 3 tripped at 02:10";
        let h = harness("feeder three tripped at two ten", Some(Ok(report.into())));
        let mut settings = Settings::default();
        settings.ai.provider = crate::settings::AiProvider::Gemini;
        settings.app_rules = vec![AppRule { app: "textedit".into(), style: Style::ShiftLog }];
        h.settings.save(settings).unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec![report.to_string()]);
        assert_eq!(h.store.history("", 1).unwrap()[0].style, "shift_log");
    }

    #[tokio::test(start_paused = true)]
    async fn single_quick_tap_is_ignored() {
        let h = harness("hello", None);
        h.press();
        tokio::time::sleep(Duration::from_millis(50)).await;
        h.release();
        settle().await;
        assert!(h.delivered().is_empty());
        assert_eq!(*h.recorder.cancels.lock(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn double_tap_locks_until_next_press() {
        let h = harness("hands free text", None);
        h.press();
        tokio::time::sleep(Duration::from_millis(50)).await;
        h.release();
        tokio::time::sleep(Duration::from_millis(100)).await;
        h.press();
        tokio::time::sleep(Duration::from_millis(50)).await;
        h.release();
        tokio::time::sleep(Duration::from_secs(3)).await;
        assert!(h.delivered().is_empty(), "still recording hands-free");
        assert!(h.ui.statuses.lock().iter().any(|s| s.locked));
        h.press();
        settle().await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Hands free text".to_string()]);
        assert_eq!(*h.recorder.starts.lock(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn the_hands_free_key_starts_and_finishes() {
        let h = harness("hands free text", None);
        h.send(Input::Hotkey(HotkeyAction::Pressed(Binding::HandsFree)));
        h.send(Input::Hotkey(HotkeyAction::Released(Binding::HandsFree)));
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(h.delivered().is_empty());
        assert!(h.ui.statuses.lock().iter().any(|s| s.locked));
        h.send(Input::Hotkey(HotkeyAction::Pressed(Binding::HandsFree)));
        h.send(Input::Hotkey(HotkeyAction::Released(Binding::HandsFree)));
        settle().await;
        assert_eq!(h.delivered(), vec!["Hands free text".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_hands_free_key_used_in_a_combination_starts_nothing() {
        let h = harness("nothing", None);
        h.send(Input::Hotkey(HotkeyAction::Pressed(Binding::HandsFree)));
        h.send(Input::Hotkey(HotkeyAction::Interrupted(Binding::HandsFree)));
        settle().await;
        assert_eq!(*h.recorder.starts.lock(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn the_note_key_starts_and_finishes_a_note() {
        let h = harness("buy milk eggs and bread", None);
        h.send(Input::Hotkey(HotkeyAction::Released(Binding::Note)));
        tokio::time::sleep(Duration::from_millis(500)).await;
        h.send(Input::Hotkey(HotkeyAction::Released(Binding::Note)));
        settle().await;
        assert_eq!(h.store.notes("").unwrap().len(), 1);
        assert!(h.delivered().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn escape_cancels_without_pasting() {
        let h = harness("secret", None);
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.send(Input::Hotkey(HotkeyAction::Escape));
        h.release();
        settle().await;
        assert!(h.delivered().is_empty());
        assert_eq!(h.phases().last(), Some(&Phase::Idle));
    }

    #[tokio::test(start_paused = true)]
    async fn no_speech_means_no_paste() {
        let h = harness("ghost", None);
        *h.recorder.speech.lock() = false;
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert!(h.delivered().is_empty());
        assert!(h.store.history("", 10).unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_hams_server_hears_what_the_device_check_missed() {
        let h = harness("soft words", None);
        *h.recorder.speech.lock() = false;
        *h.recorder.faint_raw.lock() = true;
        h.stt.judges.store(true, Ordering::SeqCst);
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Soft words".to_string()], "the recording goes to the server");
    }

    #[tokio::test(start_paused = true)]
    async fn an_ordinary_engine_still_drops_a_recording_with_no_speech() {
        let h = harness("ghost", None);
        *h.recorder.speech.lock() = false;
        *h.recorder.faint_raw.lock() = true;
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert!(h.delivered().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_deliberate_hold_with_nothing_heard_says_so() {
        let h = harness("ghost", None);
        *h.recorder.speech.lock() = false;
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        // The fake recording is 1.5 s long: a real attempt, so the user is told.
        let last = h.ui.statuses.lock().last().cloned().unwrap();
        assert_eq!(last.phase, Phase::Error);
        assert!(last.message.unwrap().contains("Couldn't hear you"));
        assert!(h.delivered().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn an_invented_transcript_from_a_quiet_recording_is_not_pasted() {
        let h = harness("Okay. Thank you.", None);
        *h.recorder.quiet.lock() = true;
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert!(h.delivered().is_empty());
        assert!(h.store.history("", 10).unwrap().is_empty());
        assert_eq!(h.phases().last(), Some(&Phase::Error));

        // The same words on a normal-level recording are real dictation.
        let h = harness("Okay. Thank you.", None);
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn ai_polish_is_used_and_failures_fall_back() {
        let h = harness("this is a longer dictation", Some(Ok("Polished text.".into())));
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Polished text.".to_string()]);
        assert!(h.phases().contains(&Phase::Polishing));

        let h = harness("this is a longer dictation", Some(Err(AppError::Polish("x".into()))));
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["This is a longer dictation".to_string()]);
        let last = h.ui.statuses.lock().last().cloned().unwrap();
        assert!(last.message.unwrap().contains("plain transcript"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_hijacked_ai_reply_is_ignored_and_the_plain_transcript_is_typed() {
        // Spoken words reach the model, so a reply with terminal escapes, or one that runs on
        // far longer than what was said, is never typed.
        for reply in ["Polished.\u{1b}]0;pwned\u{7}".to_string(), "run this command now ".repeat(60)] {
            let h = harness("this is a longer dictation", Some(Ok(reply)));
            h.press();
            tokio::time::sleep(Duration::from_millis(400)).await;
            h.release();
            settle().await;
            assert_eq!(h.delivered(), vec!["This is a longer dictation".to_string()]);
            let last = h.ui.statuses.lock().last().cloned().unwrap();
            assert!(last.message.unwrap().contains("plain transcript"));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn nothing_but_text_and_line_breaks_is_ever_typed() {
        // A tab is fine for the AI to write, but it must not reach the app (tab completes
        // commands in a terminal).
        let h = harness("this is a longer dictation", Some(Ok("One\ttwo three.\nFour.".into())));
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["One two three.\nFour.".to_string()]);
        // Command mode has no length limit (an edit may grow), but controls are still removed.
        let h = harness("make it formal", Some(Ok("EDITED\u{1b}[2J".into())));
        h.send(Input::Hotkey(HotkeyAction::Pressed(Binding::Command)));
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.send(Input::Hotkey(HotkeyAction::Released(Binding::Command)));
        settle().await;
        assert_eq!(h.delivered(), vec!["EDITED[2J|hello there".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_bug_while_processing_is_reported_and_the_next_dictation_still_works() {
        let h = harness("this is a longer dictation", Some(Ok("PANIC".into())));
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert!(h.delivered().is_empty());
        let last = h.ui.statuses.lock().last().cloned().unwrap();
        assert_eq!(last.phase, Phase::Error);
        assert!(last.message.unwrap().contains("recovered"));
        // Not stuck in "processing": a short dictation (no AI) goes straight through.
        h.stt.queue.lock().push_back(Ok("Yes.".into()));
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Yes.".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_bug_in_the_controller_itself_does_not_end_dictation() {
        let h = harness("Yes.", None);
        h.access.bug_once.store(true, Ordering::SeqCst);
        h.press(); // the press that hits the bug
        settle().await;
        let last = h.ui.statuses.lock().last().cloned().unwrap();
        assert_eq!(last.phase, Phase::Error);
        assert!(last.message.unwrap().contains("recovered"));
        assert_eq!(*h.recorder.starts.lock(), 0, "the mic was never opened for the press that failed");
        h.release();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Yes.".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn short_dictations_skip_ai() {
        let h = harness("Yes.", Some(Ok("SHOULD NOT APPEAR".into())));
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Yes.".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn snippets_expand_without_ai() {
        let h = harness("My email.", Some(Ok("SHOULD NOT APPEAR".into())));
        h.store.upsert_snippet("my email", "me@example.com").unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["me@example.com".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn presses_while_processing_are_ignored() {
        let h = harness("first", None);
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        h.press(); // arrives while the first dictation is processing
        h.release();
        settle().await;
        assert_eq!(*h.recorder.starts.lock(), 1);
        assert_eq!(h.delivered().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn command_mode_edits_the_selection() {
        let h = harness("make it formal", Some(Ok("EDITED".into())));
        h.send(Input::Hotkey(HotkeyAction::Pressed(Binding::Command)));
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.send(Input::Hotkey(HotkeyAction::Released(Binding::Command)));
        settle().await;
        assert_eq!(h.delivered(), vec!["EDITED|hello there".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn command_mode_without_ai_explains_why() {
        let h = harness("make it formal", None);
        h.send(Input::Hotkey(HotkeyAction::Pressed(Binding::Command)));
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.send(Input::Hotkey(HotkeyAction::Released(Binding::Command)));
        settle().await;
        assert!(h.delivered().is_empty());
        let last = h.ui.statuses.lock().last().cloned().unwrap();
        assert_eq!(last.phase, Phase::Error);
        assert!(last.message.unwrap().contains("AI provider"));
    }

    async fn run_command(h: &Harness) {
        h.send(Input::Hotkey(HotkeyAction::Pressed(Binding::Command)));
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.send(Input::Hotkey(HotkeyAction::Released(Binding::Command)));
        settle().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_command_with_copy_only_delivery_says_the_edit_was_only_copied() {
        let h = harness("make it formal", Some(Ok("EDITED".into())));
        h.settings.save(Settings { delivery: DeliveryMode::CopyOnly, ..Settings::default() }).unwrap();
        run_command(&h).await;
        assert_eq!(h.desktop.delivered.lock().as_slice(), [("EDITED|hello there".to_string(), DeliveryMode::CopyOnly)]);
        let done = h.ui.statuses.lock().iter().rev().find(|s| s.phase == Phase::Done).cloned().unwrap();
        assert!(done.message.unwrap().contains("Paste it over your selection"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_command_that_pasted_needs_no_explanation() {
        let h = harness("make it formal", Some(Ok("EDITED".into())));
        run_command(&h).await;
        let done = h.ui.statuses.lock().iter().rev().find(|s| s.phase == Phase::Done).cloned().unwrap();
        assert_eq!(done.message, None);
    }

    #[tokio::test(start_paused = true)]
    async fn plain_dictation_that_was_copied_keeps_its_own_message() {
        // Only commands get the "paste it over your selection" hint.
        let h = harness("hello world", Some(Ok("Hello world.".into())));
        h.settings.save(Settings { delivery: DeliveryMode::CopyOnly, ..Settings::default() }).unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        let done = h.ui.statuses.lock().iter().rev().find(|s| s.phase == Phase::Done).cloned().unwrap();
        assert_eq!(done.message, None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_command_with_nothing_selected_writes_fresh_text() {
        let h = harness("write a haiku", Some(Ok("EDITED".into())));
        h.desktop.no_selection.store(true, Ordering::SeqCst);
        run_command(&h).await;
        assert_eq!(h.delivered(), vec!["EDITED|".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_command_in_a_code_editor_never_uses_the_copy_probe() {
        // Editors copy the whole line when nothing is selected, so the probe would edit the wrong text.
        let h = harness("make it shorter", Some(Ok("EDITED".into())));
        *h.desktop.app.lock() = Some(("com.microsoft.VSCode".into(), "Code".into()));
        run_command(&h).await;
        assert_eq!(h.desktop.copy_probe.lock().as_slice(), [false]);

        let other = harness("make it shorter", Some(Ok("EDITED".into())));
        run_command(&other).await;
        assert_eq!(other.desktop.copy_probe.lock().as_slice(), [true]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_command_whose_ai_call_fails_reports_it_and_pastes_nothing() {
        let h = harness("make it formal", Some(Err(AppError::Polish("offline".into()))));
        run_command(&h).await;
        assert!(h.delivered().is_empty(), "a failed edit must never replace the selection with something else");
        let last = h.ui.statuses.lock().last().cloned().unwrap();
        assert_eq!(last.phase, Phase::Error);
        assert!(last.message.unwrap().contains("offline"));
    }

    #[tokio::test(start_paused = true)]
    async fn dictionary_replacements_apply_after_polish() {
        let h = harness("ship it on tauri today please", Some(Ok("Ship it on tauri today, please.".into())));
        h.store.upsert_dictionary("tauri", Some("Tauri"), "user").unwrap();
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["Ship it on Tauri today, please.".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_number_the_ai_changed_is_not_typed() {
        let h = harness("I can come at four thirty tomorrow", Some(Ok("I can come at 5:30 tomorrow.".into())));
        h.press();
        tokio::time::sleep(Duration::from_millis(400)).await;
        h.release();
        settle().await;
        assert_eq!(h.delivered(), vec!["I can come at 4:30 tomorrow".to_string()]);
        let done = h.ui.statuses.lock().last().cloned().unwrap();
        assert_eq!(done.message.as_deref(), Some("The AI changed 4:30 to 5:30. Used your own words."));
    }

    #[tokio::test]
    async fn restyle_refuses_a_rewrite_that_loses_a_not() {
        let polisher = FakePolisher(Some(Ok("Please open the isolator.".into())));
        let refused = restyle("please do not open the isolator", Style::Email, &Settings::default(), &[], &polisher).await;
        assert!(refused.unwrap_err().to_string().contains("not"));
    }

    #[tokio::test]
    async fn restyle_starts_from_what_was_heard_and_keeps_dictionary_fixes() {
        let settings = Settings::default();
        let dictionary = vec![store::DictionaryEntry { id: 1, term: "tauri".into(), replacement: Some("Tauri".into()), source: "user".into() }];
        // AI off: only the style's local rules run.
        let off = restyle("see you on tauri tomorrow.", Style::Messaging, &settings, &dictionary, &FakePolisher(None)).await.unwrap();
        assert_eq!(off, Restyled { text: "See you on Tauri tomorrow".into(), polished: false });
        // AI on: the polished text still gets the dictionary and the style finish.
        let ai = FakePolisher(Some(Ok("Hello, see you on tauri tomorrow.".into())));
        let on = restyle("see you on tauri tomorrow", Style::Email, &settings, &dictionary, &ai).await.unwrap();
        assert_eq!(on, Restyled { text: "Hello, see you on Tauri tomorrow.".into(), polished: true });
        // An explicit rewrite reports AI failures instead of hiding them.
        let failing = FakePolisher(Some(Err(AppError::Polish("offline".into()))));
        assert!(restyle("hello there", Style::Email, &settings, &dictionary, &failing).await.is_err());
        // The code style skips the AI by default.
        let code = restyle("npm run dev", Style::Code, &settings, &dictionary, &ai).await.unwrap();
        assert!(!code.polished);
        // A reply that looks hijacked is reported too, never saved over the history entry.
        let hijacked = FakePolisher(Some(Ok("Hello\u{1b}[2J".into())));
        let error = restyle("hello there", Style::Email, &settings, &dictionary, &hijacked).await.unwrap_err();
        assert!(error.to_string().contains("control characters"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_password_field_is_never_listened_to() {
        let h = harness("hello there", None);
        h.desktop.password.store(true, Ordering::SeqCst);
        h.press();
        tokio::time::sleep(Duration::from_millis(600)).await;
        h.release();
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(*h.recorder.starts.lock(), 0, "the mic stayed closed");
        assert!(h.delivered().is_empty());
        let said = h.ui.statuses.lock().iter().filter_map(|s| s.message.clone()).collect::<Vec<_>>();
        assert_eq!(said, [PASSWORD_FIELD]);
    }

    #[tokio::test(start_paused = true)]
    async fn text_for_a_password_field_is_copied_not_typed() {
        let h = harness("hello there", None);
        h.press();
        tokio::time::sleep(Duration::from_millis(600)).await;
        // The focus moved to a password field while speaking.
        h.desktop.password.store(true, Ordering::SeqCst);
        h.release();
        tokio::time::sleep(Duration::from_secs(2)).await;
        let delivered = h.desktop.delivered.lock().clone();
        assert_eq!(delivered.len(), 1);
        assert_eq!(delivered[0].1, DeliveryMode::CopyOnly);
        let last = h.ui.statuses.lock().iter().rev().find(|s| s.phase == Phase::Done).cloned().unwrap();
        assert_eq!(last.message.as_deref(), Some(COPIED_FOR_PASSWORD));
    }

    #[tokio::test(start_paused = true)]
    async fn paste_last_does_not_type_into_a_password_field() {
        let h = harness("hello there", None);
        h.press();
        tokio::time::sleep(Duration::from_millis(600)).await;
        h.release();
        tokio::time::sleep(Duration::from_secs(2)).await;
        h.desktop.password.store(true, Ordering::SeqCst);
        h.send(Input::PasteLast);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(h.desktop.delivered.lock().last().unwrap().1, DeliveryMode::CopyOnly);
    }
}
