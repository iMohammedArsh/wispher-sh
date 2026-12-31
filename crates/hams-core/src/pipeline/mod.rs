//! What happens to a recording once it has ended: speech-to-text, clean-up, polish,
//! delivery, history. The controller actor owns the state; these run on its behalf.

mod live;
mod polish;

pub(crate) use live::*;
pub use polish::{restyle, Restyled};
pub(crate) use polish::{polish_rest, reusable};

use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;
use crate::analytics::{self, Event, Feature};
use crate::audio::dsp::{self};
use crate::audio::{Captured, RawAudio};
use crate::error::{AppError, AppResult};
use crate::llm::styles::{self, Style};
use crate::llm::{self, Task};
use crate::notes::{self, NoteOptions};
use crate::desktop::{AppTarget, Delivered, Desktop};
use crate::settings::{DeliveryMode, Settings};
use crate::store::{self, NewHistory};
use crate::stt::{self, SttRequest};
use crate::text;
use crate::controller::*;

/// A last piece shorter than this that came out empty may be real words that look
/// like a Whisper invention on their own ("Thank you."), see [`rejoin_last`].
pub(crate) const SHORT_TAIL_MS: u64 = 3_000;

/// Shorter notes aren't worth an AI summary.
pub(crate) const NOTE_SUMMARY_MIN_WORDS: i64 = 30;

pub(crate) const RETAIN_MAX_SECONDS: f32 = 60.0;

/// Learning from fields: wait for the paste to land, then re-read the field
/// every few seconds until the text has settled after an edit (or give up).
pub(crate) const FIELD_SETTLE: Duration = Duration::from_millis(700);

pub(crate) const FIELD_CHECK_EVERY: Duration = Duration::from_secs(5);

pub(crate) const FIELD_CHECKS: u32 = 12;

// ---- seams -------------------------------------------------------------------

pub(crate) const COPIED_FOR_PASSWORD: &str = "That's a password box, so the text was copied, not typed.";

/// A recording at least this long (ms) was a deliberate attempt to dictate.
pub(crate) const HEARD_NOTHING_MS: u64 = 1200;

pub(crate) const HEARD_NOTHING: &str = "Couldn't hear you. Speak a bit closer, or use the built-in mic: Bluetooth headsets often cut soft voices.";

pub(crate) const NO_CALL_AUDIO: &str = "Call audio couldn't start. Only your mic is being recorded.";

pub(crate) async fn process_note(deps: &Deps, job: Job, note: ChunkTask) {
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
    let Chunks { texts: mut chunks, language, audio_ms, mut lost, by_pause, meeting, mut prints, .. } = note.chunks.await.unwrap_or_default();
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
        let (stt, length) = (Arc::clone(&deps.stt), rest.duration_ms);
        let voices = meeting.clone();
        // The end of the recording, turn by turn where voices are told apart.
        let heard = blocking(move || {
            Ok(match voices.and_then(|m| hear_turns(&m, stt.as_ref(), &rest, &request)) {
                Some(turns) => turns,
                None => vec![Spoken { prints: Vec::new(), heard: transcribe_twice(stt.as_ref(), &rest.samples, &request), at_ms: 0, length_ms: length }],
            })
        })
        .await
        .unwrap_or_default();
        let options = text::Options { voice_commands: settings.voice_commands, remove_fillers: settings.remove_fillers };
        for spoken in heard {
            match spoken.heard {
                Ok(heard) => {
                    let text = text::clean(&heard, &options);
                    if !text.is_empty() {
                        chunks.push(text);
                        prints.push(spoken.prints);
                    }
                }
                Err(error) if chunks.is_empty() => {
                    discard();
                    return deps.ui.status(&Status { message: Some(error.user_message()), ..status(Phase::Error) });
                }
                Err(error) => {
                    tracing::warn!("The end of a voice note couldn't be transcribed: {error}");
                    lost = true;
                    chunks.push(notes::lost_marker(audio_ms + spoken.at_ms, spoken.length_ms));
                    prints.push(Vec::new());
                }
            }
        }
    }

    let (transcript, speakers) = match &meeting {
        Some(meeting) => {
            let fixed: Vec<String> = chunks.iter().map(|c| text::apply_replacements(c, &dictionary)).collect();
            meeting_text(&fixed, &prints, &meeting.lock())
        }
        None => (text::apply_replacements(&note_text(&chunks, by_pause), &dictionary), Vec::new()),
    };
    // The voice prints are done with: only the labels are kept.
    drop(meeting);
    if transcript.trim().is_empty() {
        discard();
        return deps.ui.status(&Status { message: Some("No speech was heard, so no note was saved.".into()), ..status(Phase::Error) });
    }
    deps.ui.note_progress(&transcript);
    // The transcript is safe on disk before the AI is asked anything.
    if let Some(id) = run.id {
        let _ = deps.store.update_note_draft(id, &transcript, &speakers, duration_ms);
    }

    let polisher = (deps.polisher)(&settings);
    let mut summary = notes::Summary::default();
    let mut notice = lost.then(|| "Part of the recording couldn't be transcribed. It's marked in the note.".to_string());
    if deps.recorder.lost_audio() {
        notice = Some("This device couldn't keep up, so some of the recording is missing.".into());
    }
    if polisher.writes_summaries() && !polisher.summarizes_only_when_asked() && notes::words(&transcript, &speakers) >= NOTE_SUMMARY_MIN_WORDS {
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
        summary.title = notes::fallback_title(&notes::without_labels(&transcript, &speakers));
    }

    let store = Arc::clone(&deps.store);
    let (title, saved_transcript) = (summary.title.clone(), transcript.clone());
    let saved = blocking(move || {
        let id = match run.id {
            Some(id) => id,
            None => store.start_note(run.options.meeting, run.options.project_id, "mic")?,
        };
        store.finish_note(id, &summary.title, &saved_transcript, &speakers, &summary.body, duration_ms, &summary.project)
    })
    .await;
    match saved {
        Ok(()) => {
            let made = if run.options.meeting { Feature::MeetingNote } else { Feature::VoiceNote };
            analytics::track(&deps.settings.get(), &deps.store, Event::Used(made));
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
pub(crate) fn spawn_field_learning(deps: &Deps, target: AppTarget, pasted: String) {
    let (desktop, store, ui) = (Arc::clone(&deps.desktop), Arc::clone(&deps.store), Arc::clone(&deps.ui));
    tokio::spawn(async move {
        let read = || {
            let (desktop, target) = (Arc::clone(&desktop), target.clone());
            async move { tokio::task::spawn_blocking(move || desktop.field_text(&target)).await.ok().flatten() }
        };
        tokio::time::sleep(FIELD_SETTLE).await;
        // The reason it gives up is logged (never the field): 273 dictations taught nothing.
        let Some(field) = read().await else {
            return tracing::info!("Not learning from {}: its text field can't be read", target.name);
        };
        let Some(before) = Some(field).filter(|field| field.contains(pasted.trim())) else {
            return tracing::info!("Not learning from {}: the pasted text wasn't found in the field", target.name);
        };
        let mut last = before.clone();
        for _ in 0..FIELD_CHECKS {
            tokio::time::sleep(FIELD_CHECK_EVERY).await;
            let Some(now) = read().await else {
                return tracing::info!("Stopped watching {}: the field went away", target.name);
            };
            if now != before && now == last {
                let learned = text::learn_from_field(&pasted, &before, &now);
                for (heard, correct) in &learned {
                    let _ = store.add_suggestion(heard, correct);
                }
                tracing::info!("Learned {} suggestion(s) from an edit in {}", learned.len(), target.name);
                if !learned.is_empty() {
                    ui.data_changed();
                }
                return;
            }
            last = now;
        }
    });
}

/// More than half a second of audio that isn't digital silence (peak above about -52 dBFS).
pub(crate) fn has_signal(raw: &crate::audio::RawAudio) -> bool {
    raw.rate > 0
        && raw.samples.len() as u64 * 1000 / raw.rate as u64 >= 600
        && raw.samples.iter().any(|s| s.abs() > 0.0025)
}

pub(crate) fn stt_request(settings: &Settings, dictionary: &[store::DictionaryEntry]) -> SttRequest {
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

pub(crate) struct Job {
    pub(crate) session: u64,
    pub(crate) kind: Kind,
    pub(crate) locked: bool,
    pub(crate) target: Option<AppTarget>,
    pub(crate) started_at: i64,
    pub(crate) note: Option<NoteRun>,
}

pub(crate) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| AppError::Other(e.to_string()))?
}

/// The whole dictation as one recording, for a retry: its pieces and the last bit, as long as
/// it is short enough and was recorded at one rate. `None` means it can't be kept.
pub(crate) fn whole_recording(heard: &[Arc<RawAudio>], tail: Option<&Arc<RawAudio>>, too_long: bool) -> Option<Arc<RawAudio>> {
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
pub(crate) fn captured_from(raw: Arc<RawAudio>) -> Captured {
    let mut captured = dsp::prepare(&raw.samples, raw.rate);
    captured.raw = Some(raw);
    captured
}

/// `retry` is a recording kept from a failure: it is sent again as one piece, with nothing
/// read from the recorder. On a speech-to-text failure `keep` gets the recording (if it is
/// short enough), so "Try again" has something to send.
/// Takes back the sentences "Type while I speak" put into the field, unless the delivery
/// already replaced them (it does nothing then). Runs however `process` ends, even in a bug.
pub(crate) struct TypedRun {
    pub(crate) desktop: Arc<dyn Desktop>,
    pub(crate) session: u64,
    pub(crate) target: Option<AppTarget>,
}

impl Drop for TypedRun {
    fn drop(&mut self) {
        self.desktop.stream_retract(self.session, self.target.as_ref());
    }
}

pub(crate) async fn process(deps: &Deps, job: Job, chunks: Option<ChunkTask>, retry: Option<Retained>, keep: &mut Option<Retained>) {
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
        analytics::track(&deps.settings.get(), &deps.store, Event::DictationFailed { stage: "other" });
        deps.ui.status(&Status { message: Some(error.user_message()), ..status(Phase::Error) });
    };
    // A speech-to-text failure fails the whole dictation (never a pasted part of it) and keeps
    // the recording in memory, so "Try again" can send it once more.
    let give_up = |message: String, whole: Option<Arc<RawAudio>>, keep: &mut Option<Retained>| {
        analytics::track(&deps.settings.get(), &deps.store, Event::DictationFailed { stage: "speech" });
        let can_retry = whole.is_some();
        *keep = whole.map(|audio| Retained { audio, target: job.target.clone(), locked: job.locked, started_at: job.started_at });
        deps.ui.status(&Status { message: Some(message), can_retry, ..status(Phase::Error) });
    };

    deps.ui.status(&status(Phase::Transcribing));
    // A long dictation was already transcribed piece by piece while the user
    // talked; wait for the piece in flight, then only the last bit is left. The
    // mic is closed first: it must not stay open while that piece is finished.
    let mut refined = None;
    let chunks = chunks.map(|task| {
        let _ = task.stop.send(true);
        refined = Some(task.refined);
        task.chunks
    });
    let recorder = Arc::clone(&deps.recorder);
    let stopped = match &retry {
        Some(again) => Ok(captured_from(Arc::clone(&again.audio))),
        None => blocking(move || recorder.stop()).await,
    };
    let mic_closed_in = released.elapsed();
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

    let said = text::apply_replacements(&cleaned, &dictionary);
    let resolved = styles::resolve(
        job.target.as_ref().map(|t| (t.id.as_str(), t.name.as_str())),
        settings.app_styles,
        &settings.app_rules,
        &settings.style_overrides,
    );
    let style = resolved.style;
    let vocabulary = text::vocabulary(&dictionary);
    let polisher = (deps.polisher)(&settings);

    // For the timing line: what the AI step did, in fixed words.
    let mut polish_kind = "none";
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
                    // Sentences polished while the person talked aren't sent a second time.
                    let reuse = refined
                        .as_ref()
                        .and_then(|shared| reusable(&shared.lock(), &cleaned, &options));
                    let reused = match reuse {
                        Some(reuse) => {
                            let again = llm::Request { task: request.task.clone(), style_prompt: request.style_prompt.clone(), vocabulary: request.vocabulary.clone() };
                            polish_rest(polisher.as_ref(), reuse, &cleaned, again, style, settings.ai.smart_skip_words as i64).await
                        }
                        None => Ok(None),
                    };
                    polish_kind = "whole text";
                    let reply = match reused {
                        Ok(Some(joined)) => {
                            polish_kind = "only the end";
                            Ok(joined)
                        }
                        Ok(None) => polisher.run(request).await,
                        Err(error) => Err(error),
                    };
                    match reply {
                        // What you said goes to a model, so its reply is checked before it is typed.
                        Ok(text) => match llm::prompts::vet_polish(&cleaned, &text) {
                            Ok(()) => match llm::facts::check(&cleaned, &text, style.is_report()) {
                                Ok(()) if style == Style::Mine => (crate::mystyle::without_added_nicknames(&cleaned, &text), None),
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

    let written_in = released.elapsed();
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
    // Numbers and fixed words only: where the wait went.
    tracing::info!(
        "Timing: mic closed {} ms, speech {} ms, polish {} ms ({polish_kind}), paste {} ms, engine: {}",
        mic_closed_in.as_millis(),
        transcribed_in.saturating_sub(mic_closed_in).as_millis(),
        written_in.saturating_sub(transcribed_in).as_millis(),
        released.elapsed().saturating_sub(written_in).as_millis(),
        deps.stt.last_engine().unwrap_or("unknown")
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
    if !private {
        let counted = Event::Dictation {
            words: store::word_count(&final_text),
            duration_ms: captured.duration_ms,
            style,
            engine: deps.stt.last_engine().unwrap_or("unknown"),
            polished: polish_kind != "none",
            delivery,
            hands_free: job.locked,
            command: job.kind == Kind::Command,
        };
        analytics::track(&settings, &deps.store, counted);
    }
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
    // My style learns from their words, not from the AI's tidied ones.
    let said = if polish_kind == "none" { final_text.clone() } else { said };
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
            if let Err(e) = store.add_style_sample("spoken", &app, &said) {
                tracing::warn!("Could not keep a message for My style: {e}");
            }
        }
        saved
    })
    .await
    .map_err(|e| tracing::error!("Could not save history: {e}"));
    deps.ui.data_changed();
}
