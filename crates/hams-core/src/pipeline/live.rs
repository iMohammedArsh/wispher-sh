//! The work done while the person is still talking: pieces cut at pauses, the live
//! preview and the background polish.

use crate::audio::TARGET_RATE;
use crate::voices::Meeting;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use parking_lot::Mutex;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use crate::audio::dsp::{self, PieceRules};
use crate::audio::RawAudio;
use crate::error::{AppError, AppResult};
use crate::llm::{self, Polisher, Task};
use crate::notes::{self};
use crate::desktop::AppTarget;
use crate::settings::{Settings, SpeechEngine};
use crate::store::{self};
use crate::stt::{CancelFn, SttRequest, Transcriber};
use crate::text;
use crate::controller::*;
use super::*;

/// Live preview: how often the recent audio is re-transcribed, and how much of it.
/// The first pass comes sooner, so the first words show within a second of speaking.
pub(crate) const PREVIEW_FIRST: Duration = Duration::from_millis(400);

pub(crate) const PREVIEW_EVERY: Duration = Duration::from_millis(500);

/// Long recordings (voice notes and dictations): transcribe about this much audio
/// at a time while the user is still talking, so only the last piece is left to
/// do when they stop.
pub(crate) const CHUNK_SECONDS: u32 = 30;

/// A note's first piece is short, so the first words show up quickly.
pub(crate) const FIRST_NOTE_CHUNK_SECONDS: u32 = 10;

pub(crate) const CHUNK_POLL: Duration = Duration::from_millis(1_000);

/// How often a dictation written in pieces looks for a pause.
pub(crate) const PIECE_POLL: Duration = Duration::from_millis(250);

/// ... if it was spoken about as loudly as the piece before it (within this many dB).
pub(crate) const SAME_VOICE_DB: f32 = 12.0;

/// Preview passes need this much audio before they pick a language, so a
/// one-word start can't lock the preview into the wrong one.
pub(crate) const PREVIEW_LANGUAGE_MIN_SAMPLES: usize = 3 * 16_000;

/// The background chunk transcriber of a long recording.
pub(crate) struct ChunkTask {
    pub(crate) stop: tokio::sync::watch::Sender<bool>,
    pub(crate) chunks: JoinHandle<Chunks>,
    /// The sentences polished while the speaker went on.
    pub(crate) refined: Arc<Mutex<Refined>>,
}

/// What the chunk task hands back when the recording stops.
#[derive(Default)]
pub(crate) struct Chunks {
    /// A note's chunks are already cleaned up; a dictation's are the raw
    /// Whisper text, cleaned once after being joined with the last piece.
    pub(crate) texts: Vec<String>,
    /// Detected from the first chunk with speech, then used for the rest of
    /// the recording so a long one can't switch languages halfway.
    pub(crate) language: Option<String>,
    /// How much audio has been taken from the recording.
    pub(crate) audio_ms: u64,
    /// A stretch of a note couldn't be transcribed (it is marked in the text).
    pub(crate) lost: bool,
    /// A meeting told apart by voice, and for each of `texts` the voice prints behind
    /// it (none where it isn't known who spoke). Memory only.
    pub(crate) meeting: Option<Arc<Mutex<Meeting>>>,
    pub(crate) prints: Vec<Vec<usize>>,
    /// The audio behind the last of `texts`, for a dictation written at pauses.
    pub(crate) previous: Option<Arc<RawAudio>>,
    /// The pieces were cut at pauses (sentences), not at a fixed length (paragraphs).
    pub(crate) by_pause: bool,
    /// Every piece of a dictation, as recorded and in order, so a failed dictation can be sent
    /// again as a whole. Memory only; empty for a note.
    pub(crate) heard: Vec<Arc<RawAudio>>,
    /// The dictation is too long to keep for a retry.
    pub(crate) too_long: bool,
    /// A piece of a dictation couldn't be transcribed: what to tell the user. The dictation
    /// then fails as a whole instead of pasting the pieces that did work.
    pub(crate) failure: Option<String>,
    /// "Type while I speak": at least one finished sentence is already in the field. The final
    /// delivery corrects it in place; any other end of the dictation takes it back.
    pub(crate) typed: bool,
}

impl Chunks {
    /// Remember a piece's audio for a retry, unless the recording has got too long.
    pub(crate) fn keep(&mut self, raw: &Arc<RawAudio>) {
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

/// What one person said in one go, in a meeting told apart by voice.
pub(crate) struct Spoken {
    pub(crate) prints: Vec<usize>,
    pub(crate) heard: AppResult<String>,
    /// Where it lies in the piece it came from.
    pub(crate) at_ms: u64,
    pub(crate) length_ms: u64,
}

/// Write a piece of a meeting down one turn at a time, so each sentence has its speaker.
/// `None` when the voices couldn't be told apart here: the piece is then written whole,
/// so nothing said is ever lost to this.
pub(crate) fn hear_turns(meeting: &Mutex<Meeting>, stt: &dyn Transcriber, captured: &Captured, request: &SttRequest) -> Option<Vec<Spoken>> {
    let raw = captured.raw.as_ref()?;
    let samples = dsp::resample(&raw.samples, raw.rate, TARGET_RATE);
    let turns = match meeting.lock().turns(&samples) {
        Ok(turns) if !turns.is_empty() => turns,
        Ok(_) => return None,
        Err(error) => {
            tracing::warn!("Voices couldn't be told apart: {error}");
            return None;
        }
    };
    let at = |sample: usize| (sample as u64 * u64::from(raw.rate) / u64::from(TARGET_RATE)) as usize;
    let ms = |sample: usize| sample as u64 * 1_000 / u64::from(TARGET_RATE);
    let mut out = Vec::new();
    for turn in turns {
        let piece = raw.samples[at(turn.start).min(raw.samples.len())..at(turn.end).min(raw.samples.len())].to_vec();
        let prepared = dsp::prepare(&piece, raw.rate);
        if prepared.samples.is_empty() {
            continue;
        }
        let audio = Arc::new(RawAudio { samples: piece, rate: raw.rate });
        let request = SttRequest { quiet: prepared.quiet, raw: Some(audio), ..request.clone() };
        out.push(Spoken {
            prints: turn.prints,
            heard: transcribe_twice(stt, &prepared.samples, &request),
            at_ms: ms(turn.start),
            length_ms: ms(turn.end - turn.start),
        });
    }
    Some(out)
}

/// A meeting's pieces as one text with who said each, and the labels used.
pub(crate) fn meeting_text(texts: &[String], prints: &[Vec<usize>], meeting: &Meeting) -> (String, Vec<String>) {
    let settled = meeting.settle();
    let voices: Vec<Option<usize>> = prints.iter().map(|p| (!p.is_empty()).then(|| meeting.voice_of(p, &settled))).collect();
    // Numbered in the order they appear in the text, with no gaps.
    let mut seen: Vec<usize> = Vec::new();
    let pieces: Vec<(Option<usize>, &str)> = voices
        .iter()
        .zip(texts)
        .map(|(voice, text)| {
            let number = voice.map(|v| {
                seen.iter().position(|s| *s == v).unwrap_or_else(|| {
                    seen.push(v);
                    seen.len() - 1
                })
            });
            (number, text.as_str())
        })
        .collect();
    notes::labelled(&pieces)
}

/// A paragraph of a note written in pieces is at least this long before a new one starts.
pub(crate) const PARAGRAPH_CHARS: usize = 400;

/// A note's pieces as one text. Chunks of half a minute are paragraphs of their own.
/// Pieces cut at pauses are sentences: they run on, and a new paragraph starts at a
/// sentence end once the paragraph is long enough. A stretch that couldn't be
/// transcribed always stands alone.
pub(crate) fn note_text(pieces: &[String], by_pause: bool) -> String {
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
pub(crate) struct PreviewLink {
    /// A chunk is being transcribed. The preview steps aside: the chunk is on the
    /// way to the final text, the preview is only for show.
    pub(crate) chunk_busy: Arc<AtomicBool>,
    /// The raw text of the chunks finished so far, shown before the live words.
    pub(crate) done: Arc<Mutex<String>>,
    /// A polished copy of the first part of `done`, swapped in while the speaker goes on.
    pub(crate) refined: Arc<Mutex<Refined>>,
    /// A polish of the finished pieces is in flight.
    pub(crate) refining: Arc<AtomicBool>,
}

/// The finished pieces after a background polish: `polished` stands in for `source`
/// (the raw text of those pieces) in what is shown. Only ever for show.
#[derive(Default)]
pub(crate) struct Refined {
    pub(crate) source: String,
    pub(crate) polished: String,
}

/// What is needed to polish the finished pieces while the speaker goes on.
#[derive(Clone)]
pub(crate) struct Refiner {
    pub(crate) polisher: Arc<dyn Polisher>,
    pub(crate) style_prompt: String,
    pub(crate) vocabulary: Vec<String>,
    /// Fewer words than this are not worth a call (the same rule as the final polish).
    pub(crate) min_words: i64,
}

/// A recording asks for at most this many background polishes, so a long monologue
/// can't run up a bill for text that is only being previewed.
pub(crate) const MAX_REFINES: u32 = 40;

/// What the overlay shows: the finished pieces (polished, if that has come back) and
/// then the words still being said. Words that came after the polished part are plain.
pub(crate) fn shown_text(done: &str, live: &str, refined: &Refined, options: &text::Options) -> String {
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
pub(crate) fn kick_refine(refiner: &Refiner, link: &PreviewLink, ui: &Arc<dyn Ui>, options: &text::Options, stopped: &tokio::sync::watch::Receiver<bool>, count: &Arc<std::sync::atomic::AtomicU32>, emit: bool) {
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
                    // Kept even if it lands just after release: the final pass can use it.
                    Ok(polished) if llm::prompts::vet_polish(&cleaned, &polished).is_ok() => {
                        let refined = Refined { source: source.clone(), polished: polished.trim().to_string() };
                        let now = link.done.lock().clone();
                        // Only while what was polished is still the start of what was said.
                        if now.starts_with(&source) {
                            let view = shown_text(&now, "", &refined, &options);
                            *link.refined.lock() = refined;
                            // With the live preview on, its next pass shows this along with the live words.
                            if emit && !*stopped.borrow() {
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
pub(crate) struct BusyGuard(Arc<AtomicBool>);

impl BusyGuard {
    pub(crate) fn new(flag: &Arc<AtomicBool>) -> Self {
        flag.store(true, Ordering::Release);
        Self(Arc::clone(flag))
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Re-transcribe the last few seconds and show it in the overlay. It's a preview
/// only: the pasted text always comes from the final pass, so nothing here can
/// affect the result. It never gets in the way of the final text:
/// - a pass is cancelled as soon as the recording ends or a chunk needs the engine;
/// - the next pass waits at least as long as the last one took, so a slow phone
///   isn't kept busy (and hot) for the whole recording;
/// - the language is picked once, not on every pass.
pub(crate) fn spawn_preview(deps: &Deps, settings: &Settings, link: &PreviewLink, stop: &Arc<AtomicBool>) -> JoinHandle<()> {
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
pub(crate) fn preview_possible(deps: &Deps, settings: &Settings) -> bool {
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
pub(crate) fn spawn_chunks(deps: &Deps, settings: &Settings, kind: Kind, link: PreviewLink, draft: Option<(i64, i64)>, refiner: Option<Refiner>, session: u64, target: Option<AppTarget>, voices: bool) -> ChunkTask {
    let models = voices.then(|| Arc::clone(&deps.voices));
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
    let refined = Arc::clone(&link.refined);
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let chunks = tokio::spawn(async move {
        // A dictation or a note can be cut wherever the speaker pauses (a note's pieces
        // are a little longer, see `PieceRules::note`). Automatic means a Hams server
        // (asked once, then remembered), or Hams cloud when this device can't show live words. The question is asked here, not when
        // recording starts, so it can't delay that.
        let speech = stt_probe.runs_on(speech);
        let at_pauses = matches!(kind, Kind::Dictate | Kind::Note)
            && match pause_pieces {
                Some(on) => on,
                None if type_wanted && !matches!(speech, SpeechEngine::Local) => true,
                None => match speech {
                    SpeechEngine::Remote => tokio::task::spawn_blocking(move || stt_probe.judges_speech()).await.unwrap_or(false),
                    // Hams cloud with no model on this device to show live words: the finished
                    // sentences are all there is to show while talking, so cut at pauses.
                    SpeechEngine::Cloud => !preview_shows,
                    SpeechEngine::Local | SpeechEngine::Auto => false,
                },
            };
        let language_is_fixed = request.language != "auto";
        let rules = if kind == Kind::Note { PieceRules::note(language_is_fixed) } else { PieceRules::quick(language_is_fixed) };
        let poll = if at_pauses { PIECE_POLL } else { CHUNK_POLL };
        let show = at_pauses && !preview_shows;
        let mut streaming = type_wanted && at_pauses;
        let mut out = Chunks { by_pause: at_pauses, ..Chunks::default() };
        if let Some(models) = models {
            out.meeting = tokio::task::spawn_blocking(move || models.open())
                .await
                .ok()
                .flatten()
                .map(|model| Arc::new(Mutex::new(Meeting::new(model))));
        }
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
            let meeting = out.meeting.clone();
            let heard = tokio::task::spawn_blocking(move || {
                let captured = if at_pauses {
                    recorder.drain_at_pause(&rules, first)?
                } else {
                    recorder.drain(seconds)?
                };
                let length = captured.duration_ms;
                if !captured.has_speech {
                    return Some((None, Ok(String::new()), length, None, None));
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
                if let Some(turns) = meeting.and_then(|m| hear_turns(&m, stt.as_ref(), &captured, &chunk_request)) {
                    return Some((language, Ok(String::new()), length, audio, Some(turns)));
                }
                Some((language, transcribe_twice(stt.as_ref(), &captured.samples, &chunk_request), length, audio, None))
            })
            .await
            .ok()
            .flatten();
            let Some((language, heard, length, audio, turns)) = heard else { continue };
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
            let mut added = false;
            for spoken in turns.into_iter().flatten() {
                let text = match spoken.heard {
                    Ok(heard) => text::clean(&heard, &options),
                    Err(error) => {
                        tracing::warn!("A turn of the meeting couldn't be transcribed: {error}");
                        out.lost = true;
                        notes::lost_marker(at + spoken.at_ms, spoken.length_ms)
                    }
                };
                if !text.is_empty() {
                    let prints = if notes::is_lost_marker(&text) { Vec::new() } else { spoken.prints };
                    out.texts.push(text);
                    out.prints.push(prints);
                    added = true;
                }
            }
            if text.is_empty() && !added {
                continue;
            }
            let for_field = streaming.then(|| text.clone());
            if !text.is_empty() {
                out.texts.push(text);
                out.prints.push(Vec::new());
            }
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
                let (so_far, speakers) = match &out.meeting {
                    Some(meeting) => meeting_text(&out.texts, &out.prints, &meeting.lock()),
                    None => (note_text(&out.texts, at_pauses), Vec::new()),
                };
                if let Some((id, started_at)) = draft {
                    if let Err(error) = store.update_note_draft(id, &so_far, &speakers, store::now_ms() - started_at) {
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
    ChunkTask { stop, chunks, refined }
}

/// The last words after a pause, transcribed on their own, came out empty. Alone,
/// "Thank you." is what Whisper invents from a silent room, so it is dropped; said at
/// the end of a dictation it is real. If the tail was spoken about as loudly as the
/// piece before it, transcribe the two together and return that instead.
pub(crate) fn rejoin_last(stt: &dyn Transcriber, before: &RawAudio, tail: &RawAudio, request: SttRequest) -> Option<String> {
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
pub(crate) fn transcribe_twice(stt: &dyn Transcriber, samples: &[f32], request: &SttRequest) -> AppResult<String> {
    stt.transcribe(samples, request).or_else(|error| {
        if matches!(error, AppError::Refused(_) | AppError::Model(_)) {
            return Err(error);
        }
        tracing::warn!("Transcription failed, trying once more: {error}");
        stt.transcribe(samples, request)
    })
}
