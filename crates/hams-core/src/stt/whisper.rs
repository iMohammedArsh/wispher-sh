//! In-process whisper.cpp (Metal-accelerated on macOS). The model stays loaded
//! between dictations, so there's no server process, port or WAV file involved.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use parking_lot::Mutex;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

use super::{models, pick_language_with, strip_stock_phrases, sanitize, vocabulary_prompt, CancelFn, Pick, SttRequest, Transcriber, Transcript, Word};
use crate::error::{AppError, AppResult};

struct Loaded {
    path: PathBuf,
    // Field order matters: the state must drop before the context.
    state: WhisperState,
    _context: WhisperContext,
}

#[derive(Default)]
pub struct WhisperEngine {
    /// Loaded models, least recently used first. A computer keeps a few: the one that
    /// detects the language, the one that writes it and a language pack.
    loaded: Mutex<Vec<Loaded>>,
    /// The language of the last dictation detection was sure about, and when. An unsure
    /// detection on a short clip prefers it over the main language.
    recent: Mutex<Option<(String, Instant)>>,
    /// Off for a server: one speaker's language must not decide another's.
    forgetful: bool,
    /// The Conformer pack last used, for the languages that have one.
    #[cfg(feature = "conformer")]
    conformer: Mutex<Option<super::conformer::Conformer>>,
}

/// How many models stay in memory. A phone has room for one.
const KEEP_LOADED: usize = if cfg!(any(target_os = "android", target_os = "ios")) { 1 } else { 3 };

/// How long the last dictation's language stays a good guess for the next one.
const RECENT_LANGUAGE_TTL: Duration = Duration::from_secs(10 * 60);

impl WhisperEngine {
    pub fn new() -> Self {
        whisper_rs::install_logging_hooks();
        Self::default()
    }

    /// An engine that carries nothing from one dictation to the next, for a server.
    pub fn without_memory() -> Self {
        Self { forgetful: true, ..Self::new() }
    }

    fn ensure_loaded<'a>(&self, slot: &'a mut Vec<Loaded>, model: &str) -> AppResult<&'a mut Loaded> {
        let path = models::path_for(model).ok_or_else(|| AppError::Model(format!("unknown model \"{model}\"")))?;
        if !path.is_file() {
            return Err(AppError::Model(format!(
                "the {} model isn't downloaded yet. Open Settings → Model to download it.",
                models::info(model).map(|m| m.label).unwrap_or(model)
            )));
        }
        self.ensure_file(slot, path)
    }

    fn ensure_file<'a>(&self, slot: &'a mut Vec<Loaded>, path: PathBuf) -> AppResult<&'a mut Loaded> {
        check_processor()?;
        if let Some(index) = slot.iter().position(|l| l.path == path) {
            let used = slot.remove(index);
            slot.push(used);
        } else {
            while slot.len() >= KEEP_LOADED {
                slot.remove(0); // free the old model first
            }
            let started = std::time::Instant::now();
            let context = WhisperContext::new_with_params(&path.to_string_lossy(), WhisperContextParameters::default())
                .map_err(|e| AppError::Model(format!("could not load {}: {e}", path.display())))?;
            let state = context
                .create_state()
                .map_err(|e| AppError::Model(format!("could not prepare the model: {e}")))?;
            tracing::info!("Loaded Whisper model {} in {:?}", path.display(), started.elapsed());
            slot.push(Loaded { path, state, _context: context });
        }
        Ok(slot.last_mut().expect("just loaded"))
    }
}

/// The Windows build of whisper.cpp uses these (`cmake/windows-cpu.cmake`); without them it
/// would crash instead of failing.
fn check_processor() -> AppResult<()> {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    if !(is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2"))
    {
        return Err(AppError::Model("this processor lacks AVX2".into()));
    }
    Ok(())
}

fn threads() -> usize {
    // Phones mix big and little cores; more than four threads lands work on the
    // slow ones and makes inference slower, not faster.
    let max = if cfg!(any(target_os = "android", target_os = "ios")) { 4 } else { 8 };
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, max)
}

/// Whisper's language scores for the first 30 s of `samples`, narrowed to the
/// allowed languages by [`pick_language_with`]. Without scores (detection failed)
/// it's `recent`, or "auto".
fn detect_language(loaded: &mut Loaded, samples: &[f32], allowed: &[String], recent: Option<&str>) -> Pick {
    match language_scores(loaded, samples) {
        Some(scores) => {
            let pick = pick_language_with(&scores, allowed, recent);
            let best = scores.iter().max_by(|a, b| a.1.total_cmp(&b.1));
            tracing::debug!(
                "Language: Whisper's best guess {best:?}, allowed {allowed:?}, recent {recent:?}, using {} (sure: {})",
                pick.code,
                pick.sure
            );
            pick
        }
        None => Pick { code: recent.unwrap_or("auto").to_string(), sure: false },
    }
}

/// Whisper's probability for every language it knows, from the first 30 s.
fn language_scores(loaded: &mut Loaded, samples: &[f32]) -> Option<Vec<(&'static str, f32)>> {
    let window = &samples[..samples.len().min(30 * 16_000)];
    let detected = loaded.state.pcm_to_mel(window, threads()).and_then(|()| loaded.state.lang_detect(0, threads()));
    match detected {
        Ok((_, probs)) => Some(
            probs
                .iter()
                .enumerate()
                .filter_map(|(id, p)| whisper_rs::get_lang_str(id as i32).map(|code| (code, *p)))
                .collect(),
        ),
        Err(error) => {
            tracing::warn!("Language detection failed: {error}");
            None
        }
    }
}

fn is_auto(language: &str) -> bool {
    language.is_empty() || language == "auto"
}

/// English-only models (`*.en`) can't detect or write other languages.
fn english_only(model: &str) -> bool {
    models::info(model).is_some_and(|m| !m.multilingual)
}

/// The model to decode with. An English-only model can't write another language: it
/// turns Malayalam speech into English words without any sign that something is wrong.
/// So when the user wants another language, the smallest installed multilingual model
/// takes over, and if there is none the dictation says what to download.
fn usable_model(request: &SttRequest) -> AppResult<String> {
    if !english_only(&request.model) || request.english_is_enough() {
        return Ok(request.model.clone());
    }
    let fallback = models::CATALOG
        .iter()
        .filter(|m| m.multilingual && models::is_installed(m.id))
        .min_by_key(|m| m.size_mb);
    match fallback {
        Some(model) => {
            tracing::warn!("{} only writes English; using {} for {:?}", request.model, model.id, request.languages);
            Ok(model.id.to_string())
        }
        None => Err(AppError::Model(format!(
            "the {} model only writes English, but you speak other languages. Download the Small speech model, which knows other languages.",
            models::info(&request.model).map(|m| m.label).unwrap_or(&request.model)
        ))),
    }
}

/// The model that tells which language is spoken. Large v3 Turbo is poor at this for
/// some languages (it takes Malayalam for almost anything but Malayalam: 0 of 12 real
/// clips right with an English-first list, against 11 of 12 for Small), so Small does
/// it when it's installed. It is also quicker.
fn detector_for<'a>(model: &'a str, small: Option<&'a str>) -> &'a str {
    match small {
        Some(small) if model == "large-v3-turbo" => small,
        _ => model,
    }
}

/// The Small model that is on this computer, if any (the compressed one is the default).
fn installed_small() -> Option<&'static str> {
    ["small", models::DESKTOP_DEFAULT].into_iter().find(|id| models::is_installed(id))
}

/// The language a preview pass writes in when nothing is fixed: `recent`, else the
/// first of the user's languages, else English.
fn pick_preview_language(recent: Option<String>, languages: &[String]) -> String {
    recent
        .or_else(|| languages.iter().find(|l| !is_auto(l)).cloned())
        .unwrap_or_else(|| "en".into())
}

/// Languages stock Whisper can't write at all, so decoding them without their pack only
/// produces text that looks like an answer (measured: about 100% of characters wrong).
const NEEDS_A_PACK: &[&str] = &["ml"];

fn needs_a_pack(language: &str, have_pack: bool) -> bool {
    NEEDS_A_PACK.contains(&language) && !have_pack
}

/// Segments Whisper thinks are probably not speech are dropped above this
/// probability.
const NO_SPEECH_LIMIT: f32 = 0.8;
/// For a whisper or a far-away voice. Whisper often scores that kind of speech as
/// "no speech" even when it has transcribed it correctly, so the bar is higher.
/// The stock-phrase filter below still catches the hallucinations this lets in.
const NO_SPEECH_LIMIT_QUIET: f32 = 0.95;

fn no_speech_limit(quiet: bool) -> f32 {
    if quiet { NO_SPEECH_LIMIT_QUIET } else { NO_SPEECH_LIMIT }
}

/// Whisper reads audio in 30 s windows and decodes each window on its own.
const WINDOW_SECONDS: f32 = 30.0;

/// The most tokens one window may decode, scaled to the audio in it. Real speech
/// is a handful of tokens a second (more in scripts that take several tokens a
/// word), so this is generous; it only stops a repetition loop from running to
/// Whisper's own 220-token limit on a short clip.
fn max_tokens_for(samples: usize, language: &str) -> i32 {
    let seconds = (samples as f32 / 16_000.0).min(WINDOW_SECONDS);
    // Whisper spells these scripts a byte or two at a time.
    let per_second = match language {
        "ml" | "ta" | "te" | "kn" | "si" | "my" | "km" | "lo" => 45.0,
        _ => 20.0,
    };
    ((seconds * per_second) as i32 + 32).clamp(48, 220)
}

/// Encoder frames to use for a clip shorter than a window, or 0 for Whisper's
/// default (the full 30 s, which costs the same for a 3 s clip as for a 30 s one).
/// 50 frames per second of audio plus a margin, rounded up to 64, and never below
/// `floor` (a window the model was not trained on reads worse the shorter it gets).
fn audio_ctx_for(samples: usize, enabled: bool, floor: i32) -> i32 {
    if !enabled || samples as f32 / 16_000.0 >= WINDOW_SECONDS - 1.0 {
        return 0;
    }
    let frames = (samples as f32 / 16_000.0 * 50.0) as i32 + 64;
    ((frames + 63) / 64 * 64).clamp(floor, 1500)
}

/// The smallest window for a preview, which is only shown and never pasted.
const PREVIEW_CTX_FLOOR: i32 = 384;

/// The smallest window for text that is pasted: 15 s. Measured with
/// `short_clips_read_the_same_with_a_short_encoder_window` on 60 clips of 1 to 2 s
/// (six voices, ten short sentences): 384 (7.7 s) dropped or changed real words
/// ("Send it to Anna" became "Sender to Anna": 12 word errors of 228 against 1 with the
/// full window), while 768 read the same as the full window on `small-q5_1` and on
/// the phone's `base-q5_1` (only "five" as "5" and "Okay" as "OK") in about half the
/// time (219 -> 96 ms and 68 -> 32 ms on a Mac).
const FINAL_CTX_FLOOR: i32 = 768;

/// Encode only as much audio as there is when the text is pasted. On for phones, where the
/// full window of a 1 s clip is most of the wait; the Mac's engine is fast enough as it is.
/// Not measured on a phone or on real voices yet: only synthetic speech on a Mac.
const SHORT_AUDIO_CTX: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// Lets the benchmark test run a desktop engine the way a phone's runs.
#[cfg(test)]
static TEST_SHORT_FINAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn short_final_window() -> bool {
    #[cfg(test)]
    if TEST_SHORT_FINAL.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    SHORT_AUDIO_CTX
}

/// Called by whisper.cpp between encoder and decoder steps; `data` is a `*const CancelFn`.
unsafe extern "C" fn abort_trampoline(data: *mut std::ffi::c_void) -> bool {
    let cancel = &*(data as *const CancelFn);
    cancel()
}

/// Whisper writes at most 220 tokens for each stretch it decodes. These scripts take
/// about two tokens a letter, so that is under 10 s of speech and the rest of a longer
/// stretch is silently lost. Their audio is decoded in pieces no longer than this.
fn piece_limit(language: &str) -> Option<usize> {
    matches!(language, "ml" | "ta" | "te" | "kn" | "si" | "my" | "km" | "lo").then_some(PIECE_SECONDS * 16_000)
}

/// Measured with the Malayalam pack on 12 FLEURS sentences: 37% of characters wrong
/// undivided, 9% in pieces of 6 s (5, 7 and 8 s: 10 to 11%). A shorter encoder window
/// would be faster and was much worse (45%).
const PIECE_SECONDS: usize = 6;

/// `samples` cut at pauses into pieces of at most `limit`, none shorter than a second
/// (Whisper makes things up from scraps).
fn pieces(samples: &[f32], limit: usize) -> Vec<&[f32]> {
    const SHORTEST: usize = 16_000;
    let mut out = Vec::new();
    let mut rest = samples;
    while rest.len() > limit {
        let window = &rest[..limit.min(rest.len() - SHORTEST)];
        let cut = crate::audio::dsp::quiet_split(window, 16_000, limit / 2);
        let (piece, after) = rest.split_at(cut);
        out.push(piece);
        rest = after;
    }
    out.push(rest);
    out
}

/// One pass of Whisper over `samples`, written in `language` (a code, or "auto").
/// `cancel` stops the pass within one encoder or decoder step.
fn decode(
    loaded: &mut Loaded,
    samples: &[f32],
    request: &SttRequest,
    language: &str,
    cancel: Option<&CancelFn>,
) -> AppResult<Transcript> {
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_n_threads(threads() as i32);
    params.set_translate(false);
    params.set_no_context(true);
    params.set_no_timestamps(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    params.set_temperature(0.0);
    // One decode per window. Whisper's default (0.2) re-decodes a window at up to
    // five higher temperatures whenever it isn't confident, which on a phone CPU
    // turned quiet or accented audio into a minute of waiting.
    params.set_temperature_inc(0.0);
    params.set_max_tokens(max_tokens_for(samples.len(), language));
    // A preview is only shown, never pasted, so it may encode just the audio there is
    // (1 s of speech then costs a fraction of a full 30 s window).
    let (shorten, floor) = if request.preview { (true, PREVIEW_CTX_FLOOR) } else { (short_final_window(), FINAL_CTX_FLOOR) };
    params.set_audio_ctx(audio_ctx_for(samples.len(), shorten, floor));
    params.set_language(Some(language));
    let prompt = vocabulary_prompt(&request.vocabulary);
    if !prompt.is_empty() {
        params.set_initial_prompt(&prompt);
    }
    // Not `set_abort_callback_safe`: in whisper-rs 0.15 its trampoline reads the
    // user data as the wrong type and crashes on the first call. `cancel` outlives
    // the `full` call below, which is the only time whisper.cpp uses the pointer.
    if let Some(cancel) = cancel {
        // SAFETY: the pointer is to a `CancelFn` that lives until the end of this function.
        unsafe {
            params.set_abort_callback(Some(abort_trampoline));
            params.set_abort_callback_user_data(cancel as *const CancelFn as *mut std::ffi::c_void);
        }
    }

    let started = std::time::Instant::now();
    loaded.state.full(params, samples).map_err(|e| {
        if cancel.is_some_and(|c| c()) {
            AppError::Transcription("cancelled".into())
        } else {
            AppError::Transcription(format!("Whisper failed: {e}"))
        }
    })?;
    let mut text = String::new();
    let mut heard = Vec::new();
    // Ids from here up are markers (end, timestamps), not words.
    let first_marker = loaded._context.token_eot();
    for segment in loaded.state.as_iter() {
        if segment.no_speech_probability() > no_speech_limit(request.quiet) {
            continue;
        }
        let tokens = (0..segment.n_tokens()).filter_map(|at| segment.get_token(at)).filter(|t| t.token_id() < first_marker);
        heard.extend(words_of(tokens.filter_map(|t| {
            Some(Token { bytes: t.to_bytes().ok()?.to_vec(), p: t.token_probability() })
        })));
        if let Ok(words) = segment.to_str_lossy() {
            let kept = strip_stock_phrases(&words);
            if kept.len() != words.len() {
                tracing::debug!("Dropped a likely hallucination ({} chars)", words.chars().count() - kept.chars().count());
            }
            text.push_str(&kept);
            text.push(' ');
        }
    }
    tracing::debug!(
        "Whisper ({language}): {:.1}s of audio in {:?}",
        samples.len() as f32 / 16_000.0,
        started.elapsed()
    );
    Ok(Transcript::aligned(sanitize(&text), &heard))
}

/// A piece of a word as Whisper wrote it, with its probability.
struct Token {
    bytes: Vec<u8>,
    p: f32,
}

/// Whisper's tokens put back into words: a leading space starts a new one. A word is as sure
/// as its least sure part; its punctuation doesn't count. Bytes are joined before they are
/// read, because a token can hold half a letter. No times: without timestamp decoding
/// (which changes what is heard, so it needs measuring first) Whisper has none to give.
fn words_of(tokens: impl Iterator<Item = Token>) -> Vec<Word> {
    let mut groups: Vec<Vec<Token>> = Vec::new();
    for token in tokens {
        match groups.last_mut() {
            Some(group) if !token.bytes.starts_with(b" ") => group.push(token),
            _ => groups.push(vec![token]),
        }
    }
    groups
        .into_iter()
        .filter_map(|group| {
            let bytes: Vec<u8> = group.iter().flat_map(|t| t.bytes.iter().copied()).collect();
            let text = String::from_utf8_lossy(&bytes).trim().to_string();
            let spoken = |t: &&Token| t.bytes.iter().any(|b| b.is_ascii_alphanumeric() || !b.is_ascii());
            let confidence = group.iter().filter(spoken).map(|t| t.p).reduce(f32::min);
            (!text.is_empty()).then(|| Word { text, confidence, start_ms: None, end_ms: None })
        })
        .collect()
}

/// A Conformer takes long audio, but its memory grows with it.
#[cfg(feature = "conformer")]
const CONFORMER_SECONDS: usize = 30;

#[cfg(feature = "conformer")]
impl WhisperEngine {
    /// The text from this language's Conformer pack, or `None` to leave it to Whisper:
    /// there is no pack, or it can't be loaded.
    fn run_conformer(&self, samples: &[f32], language: &str, cancel: Option<&CancelFn>) -> AppResult<Option<String>> {
        let Some(dir) = models::conformer_pack(language) else { return Ok(None) };
        let mut slot = self.conformer.lock();
        if slot.as_ref().is_none_or(|loaded| loaded.dir() != dir) {
            *slot = match super::conformer::Conformer::load(&dir) {
                Ok(loaded) => Some(loaded),
                Err(error) => {
                    tracing::warn!("Using Whisper instead: {error}");
                    return Ok(None);
                }
            };
        }
        let Some(conformer) = slot.as_mut() else { return Ok(None) };
        let mut text = Vec::new();
        for piece in pieces(samples, CONFORMER_SECONDS * 16_000) {
            if cancel.is_some_and(|c| c()) {
                return Err(AppError::Transcription("cancelled".into()));
            }
            text.push(conformer.transcribe(piece)?);
        }
        text.retain(|t| !t.is_empty());
        Ok(Some(text.join(" ")))
    }
}

impl WhisperEngine {
    /// Detect among the allowed languages, preferring the last sure one when unsure.
    fn detect(&self, loaded: &mut Loaded, samples: &[f32], allowed: &[String]) -> String {
        let recent = self
            .recent
            .lock()
            .as_ref()
            .filter(|(_, at)| at.elapsed() < RECENT_LANGUAGE_TTL)
            .map(|(code, _)| code.clone());
        let pick = detect_language(loaded, samples, allowed, recent.as_deref());
        if pick.sure && !self.forgetful {
            *self.recent.lock() = Some((pick.code.clone(), Instant::now()));
        }
        pick.code
    }

    /// A guess for a preview pass that must not run detection: the language last heard
    /// for sure, else the main language the user speaks, else English.
    fn preview_language(&self, request: &SttRequest) -> String {
        let recent = self
            .recent
            .lock()
            .as_ref()
            .filter(|(_, at)| at.elapsed() < RECENT_LANGUAGE_TTL)
            .map(|(code, _)| code.clone());
        pick_preview_language(recent, &request.languages)
    }

    /// The language to write in: the fixed one, or what is heard among the languages
    /// the user speaks.
    fn language_for(&self, slot: &mut Vec<Loaded>, samples: &[f32], request: &SttRequest) -> AppResult<String> {
        if english_only(&request.model) && request.english_is_enough() {
            return Ok("en".into());
        }
        if !is_auto(&request.language) {
            return Ok(request.language.clone());
        }
        let mut spoken = request.languages.iter().filter(|l| !is_auto(l));
        if let (Some(only), None) = (spoken.next(), spoken.next()) {
            return Ok(only.clone());
        }
        let model = usable_model(request)?;
        if english_only(&model) {
            return Ok("en".into());
        }
        if request.preview {
            // Detection is a second encoder pass; a preview never pays for it. The
            // controller detects once (without `preview`) and then pins the language.
            return Ok(self.preview_language(request));
        }
        let detector = detector_for(&model, installed_small());
        let loaded = self.ensure_loaded(slot, detector)?;
        let started = std::time::Instant::now();
        let chosen = self.detect(loaded, samples, &request.languages);
        tracing::debug!("Language detection with {detector} took {:?}", started.elapsed());
        Ok(chosen)
    }

    fn run(&self, samples: &[f32], request: &SttRequest, cancel: Option<&CancelFn>) -> AppResult<Transcript> {
        let waiting = std::time::Instant::now();
        let mut slot = self.loaded.lock();
        let waited = waiting.elapsed();
        if waited.as_millis() > 50 {
            tracing::info!("Whisper was busy: waited {waited:?} for the model");
        }
        if cancel.is_some_and(|c| c()) {
            return Err(AppError::Transcription("cancelled".into()));
        }
        let language = self.language_for(&mut slot, samples, request)?;
        // The server's log says which language each dictation was taken for (never its
        // text): a wrong one is the first thing to check when the words come out wrong.
        #[cfg(feature = "conformer")]
        tracing::info!("writing in {language}");
        #[cfg(feature = "conformer")]
        if let Some(text) = self.run_conformer(samples, &language, cancel)? {
            return Ok(Transcript::unknown(text));
        }
        // No stock Whisper can write Malayalam: it answers in other scripts, or in Malayalam
        // letters that are only the sounds. With no pack for it, refuse instead of writing
        // that. (The server has the pack, and a phone is told to use the server.)
        if needs_a_pack(&language, models::language_pack(&language).is_some()) {
            return Err(AppError::Transcription("language needs a model".into()));
        }
        // A language pack knows its language far better than any general model.
        let loaded = match models::language_pack(&language) {
            Some(pack) => self.ensure_file(&mut slot, pack)?,
            None => {
                let model = usable_model(request)?;
                // The words shown while talking come from Small when it is installed: Large v3
                // Turbo needs about 0.2 s a pass even with a short window and reads short clips
                // worse that way ("lunch" as "launch"), Small takes about 0.06 s. The pasted
                // text still comes from the chosen model.
                let model = if request.preview { detector_for(&model, installed_small()).to_string() } else { model };
                self.ensure_loaded(&mut slot, &model)?
            }
        };
        let Some(limit) = piece_limit(&language) else {
            return decode(loaded, samples, request, &language, cancel);
        };
        let mut all = Transcript::default();
        let mut at = 0;
        for piece in pieces(samples, limit) {
            all.append(decode(loaded, piece, request, &language, cancel)?, (at / 16) as u32);
            at += piece.len();
        }
        Ok(all)
    }
}

impl Transcriber for WhisperEngine {
    fn transcribe(&self, samples: &[f32], request: &SttRequest) -> AppResult<String> {
        self.run(samples, request, None).map(|heard| heard.text)
    }

    fn transcribe_detailed(&self, samples: &[f32], request: &SttRequest) -> AppResult<Transcript> {
        self.run(samples, request, None)
    }

    fn transcribe_cancellable(&self, samples: &[f32], request: &SttRequest, cancel: &CancelFn) -> AppResult<String> {
        self.run(samples, request, Some(cancel)).map(|heard| heard.text)
    }

    fn resolve_language(&self, samples: &[f32], request: &SttRequest) -> String {
        let mut slot = self.loaded.lock();
        self.language_for(&mut slot, samples, request).unwrap_or_else(|_| "auto".into())
    }

    fn warm_up(&self, model: &str) {
        let request = SttRequest { language: "en".into(), model: model.into(), ..SttRequest::default() };
        // One second of near-silence compiles GPU kernels so the first real dictation is fast.
        let silence = vec![0.0_f32; 16_000];
        match self.transcribe(&silence, &request) {
            Ok(_) => tracing::info!("Whisper warmed up"),
            Err(error) => tracing::info!("Whisper warm-up skipped: {error}"),
        }
    }

    fn release(&self) {
        #[cfg(feature = "conformer")]
        if let Some(mut conformer) = self.conformer.try_lock() {
            *conformer = None;
        }
        // Never wait for a transcription that's running (this is called from the
        // phone's main thread): the model is in use, so it isn't idle memory.
        let Some(mut slot) = self.loaded.try_lock() else {
            tracing::info!("Kept the Whisper model: a transcription is running");
            return;
        };
        if !slot.is_empty() {
            slot.clear();
            tracing::info!("Released the Whisper model");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malayalam_is_refused_without_its_pack_and_nothing_else_is() {
        assert!(needs_a_pack("ml", false));
        assert!(!needs_a_pack("ml", true));
        assert!(!needs_a_pack("en", false));
        assert!(!needs_a_pack("hi", false));
    }

    #[test]
    fn a_preview_never_detects_it_uses_what_is_known() {
        let two = vec!["ml".to_string(), "en".to_string()];
        assert_eq!(pick_preview_language(Some("en".into()), &two), "en", "the language last heard for sure wins");
        assert_eq!(pick_preview_language(None, &two), "ml", "else the main language");
        assert_eq!(pick_preview_language(None, &["auto".to_string(), "hi".to_string()]), "hi");
        assert_eq!(pick_preview_language(None, &[]), "en", "else English");
    }

    #[test]
    fn a_preview_encodes_only_the_audio_there_is() {
        // 1 s of speech: 50 frames plus margin, far below the 1500 of a full window.
        assert_eq!(audio_ctx_for(16_000, true, PREVIEW_CTX_FLOOR), 384);
        assert_eq!(audio_ctx_for(16_000, false, PREVIEW_CTX_FLOOR), 0);
    }

    #[test]
    fn pasted_text_keeps_a_wider_window_than_a_preview() {
        // 1.2 s: the preview floor is 7.7 s of encoder frames, the final one 15 s.
        assert_eq!(audio_ctx_for(19_200, true, FINAL_CTX_FLOOR), 768);
        assert!(FINAL_CTX_FLOOR > PREVIEW_CTX_FLOOR);
        // A clip longer than the floor still gets the audio it has, plus margin.
        assert_eq!(audio_ctx_for(16_000 * 20, true, FINAL_CTX_FLOOR), 1088);
    }

    #[test]
    fn tokens_become_words_that_are_as_sure_as_their_least_sure_part() {
        let token = |text: &str, p: f32| Token { bytes: text.as_bytes().to_vec(), p };
        let words = words_of([token(" Break", 0.9), token("er", 0.4), token(" two", 0.8), token(".", 0.1)].into_iter());
        assert_eq!(words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Breaker", "two."]);
        assert_eq!(words[0].confidence, Some(0.4));
        assert_eq!(words[1].confidence, Some(0.8), "a doubtful full stop doesn't make the word doubtful");
    }

    /// `HAMS_TEST_MODEL` is a multilingual ggml file, `HAMS_TEST_WAV` 16 kHz-or-higher speech.
    #[test]
    #[ignore]
    fn real_speech_says_how_sure_it_is() {
        let (samples, rate) = read_wav(&std::env::var("HAMS_TEST_WAV").unwrap());
        let samples = crate::audio::dsp::prepare(&samples, rate).samples;
        let engine = WhisperEngine::new();
        let mut slot = engine.loaded.lock();
        let loaded = engine.ensure_file(&mut slot, std::env::var("HAMS_TEST_MODEL").unwrap().into()).unwrap();
        let request = SttRequest { language: "en".into(), ..SttRequest::default() };
        let heard = decode(loaded, &samples, &request, "en", None).unwrap();
        println!("{}", heard.text);
        for word in &heard.words {
            println!("{:>14} {:?} {:?}..{:?}", word.text, word.confidence, word.start_ms, word.end_ms);
        }
        assert!(!heard.words.is_empty());
        for word in &heard.words {
            assert!(word.confidence.is_some_and(|p| (0.0..=1.0).contains(&p)), "{}", word.text);
        }
    }

    #[test]
    fn english_only_models_are_kept_only_when_english_is_all_that_is_wanted() {
        let request = |model: &str, language: &str, languages: &[&str]| SttRequest {
            model: model.into(),
            language: language.into(),
            languages: languages.iter().map(|l| l.to_string()).collect(),
            ..SttRequest::default()
        };
        assert!(request("base.en-q5_1", "en", &[]).english_is_enough());
        assert!(request("base.en-q5_1", "en", &["en", "ml"]).english_is_enough()); // pinned to English from the keyboard
        assert!(request("base.en-q5_1", "auto", &[]).english_is_enough());
        assert!(request("base.en-q5_1", "auto", &["en"]).english_is_enough());
        assert!(!request("base.en-q5_1", "ml", &[]).english_is_enough());
        assert!(!request("base.en-q5_1", "auto", &["en", "ml"]).english_is_enough());
        // Nothing to change for English, or for a model that already knows every language.
        assert_eq!(usable_model(&request("base.en-q5_1", "en", &[])).unwrap(), "base.en-q5_1");
        assert_eq!(usable_model(&request("small", "auto", &["en", "ml"])).unwrap(), "small");
    }

    #[test]
    fn small_listens_for_the_language_when_turbo_writes() {
        assert_eq!(detector_for("large-v3-turbo", Some("small")), "small");
        assert_eq!(detector_for("large-v3-turbo", Some("small-q5_1")), "small-q5_1");
        assert_eq!(detector_for("large-v3-turbo", None), "large-v3-turbo");
        assert_eq!(detector_for("small-q5_1", Some("small")), "small-q5_1");
    }

    #[test]
    fn long_malayalam_is_cut_at_pauses_into_pieces_that_lose_nothing() {
        assert_eq!(piece_limit("en"), None);
        let limit = piece_limit("ml").unwrap();
        // A tone with a pause at 4.5 s, then a tail that only just overruns the limit.
        let mut samples: Vec<f32> = (0..limit * 2 + 4_000).map(|i| (i as f32 * 0.2).sin() * 0.3).collect();
        samples[72_000..76_000].fill(0.0);
        let cut = pieces(&samples, limit);
        assert!((72_000..=76_000).contains(&cut[0].len()), "cut in the pause, not at {}", cut[0].len());
        assert!(cut.iter().all(|p| p.len() <= limit && p.len() >= 16_000), "{:?}", cut.iter().map(|p| p.len()).collect::<Vec<_>>());
        assert_eq!(cut.iter().map(|p| p.len()).sum::<usize>(), samples.len());
        assert_eq!(pieces(&samples[..1_000], limit).len(), 1);
        assert_eq!(pieces(&samples[..limit + 100], limit).len(), 2);
    }

    #[test]
    fn token_cap_scales_with_the_clip_but_stays_generous() {
        assert_eq!(max_tokens_for(0, "en"), 48);
        assert_eq!(max_tokens_for(16_000 * 4, "en"), 112);
        // A window is at most 30 s, so a long recording gets Whisper's own limit.
        assert_eq!(max_tokens_for(16_000 * 30, "en"), 220);
        assert_eq!(max_tokens_for(16_000 * 600, "en"), 220);
        // ~7 tokens a second would already be fast English speech.
        assert!(max_tokens_for(16_000 * 10, "en") > 70);
        assert!(max_tokens_for(16_000 * 4, "ml") > max_tokens_for(16_000 * 4, "en"));
    }

    #[test]
    fn audio_context_is_whisper_default_unless_enabled_and_the_clip_is_short() {
        assert_eq!(audio_ctx_for(16_000 * 4, false, FINAL_CTX_FLOOR), 0);
        assert_eq!(audio_ctx_for(16_000 * 30, true, FINAL_CTX_FLOOR), 0);
        assert_eq!(audio_ctx_for(16_000 * 29, true, FINAL_CTX_FLOOR), 0, "a nearly full window uses the whole window");
        assert!(!cfg!(any(target_os = "android", target_os = "ios")) || SHORT_AUDIO_CTX);
        assert!(cfg!(any(target_os = "android", target_os = "ios")) || !SHORT_AUDIO_CTX, "desktop keeps the full window");
    }

    #[test]
    fn a_short_audio_context_covers_the_audio_in_steps_of_64() {
        for seconds in [1.0_f32, 4.0, 12.5, 25.0] {
            let ctx = audio_ctx_for((seconds * 16_000.0) as usize, true, PREVIEW_CTX_FLOOR);
            assert!(ctx >= (seconds * 50.0) as i32, "{seconds}s → {ctx} frames can't hold the audio");
            assert!(ctx % 64 == 0 && (384..=1500).contains(&ctx), "{seconds}s → {ctx}");
        }
    }

    /// Minimal 16-bit PCM WAV reader for the test fixture.
    fn read_wav(path: &str) -> (Vec<f32>, u32) {
        let bytes = std::fs::read(path).expect("read wav");
        let (mut rate, mut channels) = (16_000u32, 1usize);
        let mut i = 12;
        while i + 8 <= bytes.len() {
            let id = &bytes[i..i + 4];
            let size = u32::from_le_bytes(bytes[i + 4..i + 8].try_into().unwrap()) as usize;
            let body = &bytes[i + 8..(i + 8 + size).min(bytes.len())];
            if id == b"fmt " {
                channels = u16::from_le_bytes([body[2], body[3]]) as usize;
                rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            } else if id == b"data" {
                let samples = body
                    .chunks_exact(2 * channels)
                    .map(|f| i16::from_le_bytes([f[0], f[1]]) as f32 / 32768.0)
                    .collect();
                return (samples, rate);
            }
            i += 8 + size + (size & 1);
        }
        panic!("no data chunk");
    }

    /// End-to-end: real speech through DSP and Whisper. Needs a downloaded model.
    /// macOS: `say -o /tmp/hams.wav --data-format=LEI16@22050 "Hello from Hams. This is a dictation test."`
    /// then `HAMS_TEST_WAV=/tmp/hams.wav cargo test --release real_speech -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_speech_is_transcribed() {
        let path = std::env::var("HAMS_TEST_WAV").expect("set HAMS_TEST_WAV");
        let model = std::env::var("HAMS_TEST_MODEL").unwrap_or_else(|_| "small".into());
        let (raw, rate) = read_wav(&path);
        let captured = crate::audio::dsp::prepare(&raw, rate);
        assert!(captured.has_speech);
        let engine = WhisperEngine::new();
        let request = SttRequest { language: "en".into(), model, vocabulary: vec!["Hams".into()], ..SttRequest::default() };
        engine.transcribe(&captured.samples[..16_000], &request).ok(); // warm-up
        let started = std::time::Instant::now();
        let text = engine.transcribe(&captured.samples, &request).unwrap();
        println!("{:?} in {:?}", text, started.elapsed());
        let lower = text.to_lowercase();
        assert!(lower.contains("hello") && lower.contains("dictation"), "got {text:?}");
    }

    /// What a live-preview pass saves: the same growing clip, once as a normal pass and once
    /// marked `preview` (the encoder looks only at the audio there is, no language
    /// detection). Prints median times and the text of each, so the speed-up and what it
    /// costs in words can be read. Same fixture as `real_speech_is_transcribed`:
    /// `HAMS_TEST_WAV=/tmp/hams.wav HAMS_TEST_MODEL=small-q5_1 cargo test --release a_preview_pass -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_preview_pass_is_faster_than_a_normal_one_and_still_readable() {
        let path = std::env::var("HAMS_TEST_WAV").expect("set HAMS_TEST_WAV");
        let model = std::env::var("HAMS_TEST_MODEL").unwrap_or_else(|_| "small".into());
        let (raw, rate) = read_wav(&path);
        let samples = crate::audio::dsp::prepare(&raw, rate).samples;
        let engine = WhisperEngine::new();
        let request = |preview: bool| SttRequest { language: "en".into(), model: model.clone(), preview, ..SttRequest::default() };
        engine.transcribe(&samples[..16_000], &request(false)).unwrap(); // load the model
        let median = |preview: bool, clip: &[f32]| {
            let mut times = Vec::new();
            let mut text = String::new();
            for _ in 0..5 {
                let started = std::time::Instant::now();
                text = engine.transcribe(clip, &request(preview)).unwrap();
                times.push(started.elapsed());
            }
            times.sort();
            (times[2], text)
        };
        for seconds in [1.25_f32, 2.0, 3.0, 4.0] {
            let clip = &samples[..((seconds * 16_000.0) as usize).min(samples.len())];
            let (normal, normal_text) = median(false, clip);
            let (preview, preview_text) = median(true, clip);
            println!(
                "{seconds:.2}s of audio: normal {normal:?} {normal_text:?} | preview {preview:?} {preview_text:?} ({:.1}x faster)",
                normal.as_secs_f32() / preview.as_secs_f32().max(0.0001)
            );
        }
    }

    /// Does encoding only the audio there is (instead of Whisper's full 30 s window) change
    /// the words of SHORT clips, and how much time does it save? Every `*.wav` in
    /// `HAMS_TEST_DIR` is transcribed both ways (a `preview` request with a fixed language
    /// is replaced by the phone's own setting, switched on for the run), next to its `*.txt` reference. Prints word errors
    /// against the reference for both and the median times.
    /// `say -v Samantha -o /tmp/short/a.wav --data-format=LEI16@22050 "Okay."; echo "Okay." > /tmp/short/a.txt`
    /// `HAMS_TEST_DIR=/tmp/short HAMS_TEST_MODEL=small-q5_1 cargo test --release short_clips -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn short_clips_read_the_same_with_a_short_encoder_window() {
        fn words(text: &str) -> Vec<String> {
            text.to_lowercase()
                .split_whitespace()
                .map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
                .filter(|w| !w.is_empty())
                .collect()
        }
        fn errors(reference: &[String], heard: &[String]) -> usize {
            let mut row: Vec<usize> = (0..=heard.len()).collect();
            for (i, r) in reference.iter().enumerate() {
                let mut next = vec![i + 1];
                for (j, h) in heard.iter().enumerate() {
                    next.push((row[j] + usize::from(r != h)).min(row[j + 1] + 1).min(next[j] + 1));
                }
                row = next;
            }
            row[heard.len()]
        }
        let dir = std::env::var("HAMS_TEST_DIR").expect("set HAMS_TEST_DIR");
        let model = std::env::var("HAMS_TEST_MODEL").unwrap_or_else(|_| "small".into());
        let engine = WhisperEngine::new();
        // (a test engine holds no state shared with other tests, but the switch is global)
        let request = |_: bool| SttRequest { language: "en".into(), model: model.clone(), ..SttRequest::default() };
        let mut paths: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wav")).collect();
        paths.sort();
        let (mut full_times, mut short_times) = (Vec::new(), Vec::new());
        let (mut reference_words, mut full_errors, mut short_errors, mut differ) = (0, 0, 0, 0);
        for (n, path) in paths.iter().enumerate() {
            let (raw, rate) = read_wav(path.to_str().unwrap());
            let samples = crate::audio::dsp::prepare(&raw, rate).samples;
            if n == 0 {
                engine.transcribe(&samples, &request(false)).unwrap(); // load the model
            }
            let reference = words(&std::fs::read_to_string(path.with_extension("txt")).unwrap_or_default());
            let started = std::time::Instant::now();
            TEST_SHORT_FINAL.store(false, std::sync::atomic::Ordering::Relaxed);
            let full = engine.transcribe(&samples, &request(false)).unwrap();
            full_times.push(started.elapsed());
            let started = std::time::Instant::now();
            TEST_SHORT_FINAL.store(true, std::sync::atomic::Ordering::Relaxed);
            let short = engine.transcribe(&samples, &request(true)).unwrap();
            short_times.push(started.elapsed());
            reference_words += reference.len();
            full_errors += errors(&reference, &words(&full));
            short_errors += errors(&reference, &words(&short));
            if words(&full) != words(&short) {
                differ += 1;
                println!("{:.1}s differs: full {full:?} | short {short:?}", samples.len() as f32 / 16_000.0);
            }
        }
        full_times.sort();
        short_times.sort();
        let mid = full_times.len() / 2;
        println!(
            "{} clips, {reference_words} words: word errors full {full_errors}, short window {short_errors}; {differ} clips read differently; median {:?} -> {:?}",
            paths.len(),
            full_times[mid],
            short_times[mid]
        );
    }

    /// What stock Whisper writes when it is told to write a language it can't spell, and what
    /// the script guard says about it. For reproducing "Malayalam comes out as Hindi and ?":
    /// `HAMS_TEST_WAV=clip.wav HAMS_TEST_LANGS=ml,hi,kn HAMS_TEST_MODEL=small-q5_1 cargo test --release
    /// stock_whisper_output -- --ignored --nocapture`. Prints lengths and verdicts, and the text
    /// itself (this is a test of a clip you chose, not a dictation).
    #[test]
    #[ignore]
    fn stock_whisper_output_is_checked_by_the_script_guard() {
        let path = std::env::var("HAMS_TEST_WAV").expect("set HAMS_TEST_WAV");
        let model = std::env::var("HAMS_TEST_MODEL").unwrap_or_else(|_| "small".into());
        let langs = std::env::var("HAMS_TEST_LANGS").unwrap_or_else(|_| "ml".into());
        let (raw, rate) = read_wav(&path);
        let samples = crate::audio::dsp::prepare(&raw, rate).samples;
        let engine = WhisperEngine::new();
        for language in langs.split(',') {
            let request = SttRequest { language: language.into(), model: model.clone(), ..SttRequest::default() };
            let text = engine.transcribe(&samples, &request).unwrap_or_else(|e| format!("<error: {e}>"));
            println!(
                "forced {language}: {text:?} | {} chars, broken marks: {}, wrong script: {}",
                text.chars().count(),
                text.contains('\u{FFFD}'),
                crate::stt::script::wrong_script(&text, &request)
            );
        }
    }

    /// A transcription that is cancelled stops within a step or two instead of
    /// running to the end (so a live-preview pass can't make the final text wait),
    /// and the engine is fine afterwards. Same fixture as `real_speech_is_transcribed`.
    #[test]
    #[ignore]
    fn a_cancelled_transcription_stops_early_and_leaves_the_engine_usable() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let path = std::env::var("HAMS_TEST_WAV").expect("set HAMS_TEST_WAV");
        let model = std::env::var("HAMS_TEST_MODEL").unwrap_or_else(|_| "small".into());
        let (raw, rate) = read_wav(&path);
        let one = crate::audio::dsp::prepare(&raw, rate).samples;
        // Several windows long, so a full pass takes a good while.
        let long: Vec<f32> = one.iter().cycle().take(one.len().max(1) * 8).copied().collect();
        let engine = WhisperEngine::new();
        let request = SttRequest { language: "en".into(), model, ..SttRequest::default() };
        engine.transcribe(&one, &request).unwrap(); // load the model

        let started = std::time::Instant::now();
        engine.transcribe(&long, &request).unwrap();
        let full = started.elapsed();

        let flag = Arc::new(AtomicBool::new(false));
        let cancel: CancelFn = { let flag = Arc::clone(&flag); Arc::new(move || flag.load(Ordering::Relaxed)) };
        let trigger = { let flag = Arc::clone(&flag); std::thread::spawn(move || { std::thread::sleep(full / 10); flag.store(true, Ordering::Relaxed); }) };
        let started = std::time::Instant::now();
        let result = engine.transcribe_cancellable(&long, &request, &cancel);
        let cancelled_after = started.elapsed();
        trigger.join().unwrap();
        println!("full pass {full:?}; cancelled after {cancelled_after:?}: {result:?}");
        assert!(result.is_err(), "a cancelled pass reports an error");
        assert!(cancelled_after < full / 2, "cancelling saved most of the work");

        // Already cancelled before it starts: no work at all.
        let started = std::time::Instant::now();
        assert!(engine.transcribe_cancellable(&long, &request, &cancel).is_err());
        assert!(started.elapsed() < full / 4);

        // The aborted state is reusable and gives the same text as before.
        let again = engine.transcribe(&one, &request).unwrap();
        assert_eq!(again, engine.transcribe(&one, &request).unwrap());
        assert!(!again.is_empty());
    }

    /// Accented speech and the allowed-languages list. English read by the
    /// macOS Malay voice is "English in a Malaysian accent":
    /// `say -v Amira -o /tmp/accent.wav --data-format=LEI16@22050 "Today we talk about the constitution and the powers of the king."`
    /// then `HAMS_TEST_ACCENT_WAV=/tmp/accent.wav cargo test --release real_speech_accent -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_speech_accent_stays_in_an_allowed_language() {
        let path = std::env::var("HAMS_TEST_ACCENT_WAV").expect("set HAMS_TEST_ACCENT_WAV");
        let model = std::env::var("HAMS_TEST_MODEL").unwrap_or_else(|_| "small".into());
        let (raw, rate) = read_wav(&path);
        let captured = crate::audio::dsp::prepare(&raw, rate);
        let engine = WhisperEngine::new();
        let any = SttRequest { language: "auto".into(), model: model.clone(), ..SttRequest::default() };
        let mine = SttRequest { languages: vec!["en".into(), "ml".into()], ..any.clone() };
        println!("any language: {} → {:?}", engine.resolve_language(&captured.samples, &any), engine.transcribe(&captured.samples, &any).unwrap());
        let chosen = engine.resolve_language(&captured.samples, &mine);
        let text = engine.transcribe(&captured.samples, &mine).unwrap();
        println!("en or ml:     {chosen} → {text:?}");
        assert_eq!(chosen, "en");
    }

    /// Notes mode end to end on real speech: stream a long recording into a
    /// buffer, take ~30 s chunks at pauses like `PushRecorder::drain`, and
    /// check the joined chunks read like one pass over the whole recording.
    /// Make a long WAV with `say -f some.txt -o /tmp/note.wav --data-format=LEI16@22050`,
    /// then `HAMS_TEST_NOTE_WAV=/tmp/note.wav cargo test --release real_speech_note -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_speech_note_is_chunked_at_pauses() {
        use crate::audio::dsp;
        let path = std::env::var("HAMS_TEST_NOTE_WAV").expect("set HAMS_TEST_NOTE_WAV");
        let (raw, rate) = read_wav(&path);
        assert!(raw.len() > rate as usize * 45, "use a recording longer than 45 s");
        let engine = WhisperEngine::new();
        let request = SttRequest { language: "en".into(), model: "small".into(), ..SttRequest::default() };
        let transcribe = |samples: &[f32]| {
            let captured = dsp::prepare(samples, rate);
            if captured.has_speech { engine.transcribe(&captured.samples, &request).unwrap() } else { String::new() }
        };

        // Arrives in 100 ms blocks; checked once a second, like the controller.
        let (mut buffer, mut chunks) = (Vec::new(), Vec::new());
        for (i, block) in raw.chunks(rate as usize / 10).enumerate() {
            buffer.extend_from_slice(block);
            if i % 10 == 9 {
                if let Some(chunk) = dsp::take_chunk(&mut buffer, rate, 30) {
                    println!("chunk {}: {:.1} s", chunks.len() + 1, chunk.len() as f32 / rate as f32);
                    chunks.push(transcribe(&chunk));
                }
            }
        }
        chunks.push(transcribe(&buffer));
        let chunked = chunks.join(" ");
        let whole = transcribe(&raw);
        println!("chunked: {chunked}\nwhole:   {whole}");

        let words = |t: &str| -> Vec<String> {
            t.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).filter(|w| !w.is_empty()).collect()
        };
        let (a, b) = (words(&chunked), words(&whole));
        let found = a.iter().filter(|w| b.contains(w)).count();
        let overlap = found as f32 / a.len().max(b.len()) as f32;
        println!("{} chunks, {} vs {} words, overlap {:.0}%", chunks.len(), a.len(), b.len(), overlap * 100.0);
        assert!(chunks.len() >= 2, "expected the recording to be split");
        assert!(overlap > 0.97, "chunked transcript drifted from the single pass");
    }

    // ---- Quiet-speech benchmark ------------------------------------------

    /// Word error rate: word-level Levenshtein distance over the reference length.
    fn wer(reference: &str, hypothesis: &str) -> f32 {
        let words = |t: &str| -> Vec<String> {
            t.split_whitespace()
                .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
                .filter(|w| !w.is_empty())
                .collect()
        };
        let (r, h) = (words(reference), words(hypothesis));
        if r.is_empty() {
            return if h.is_empty() { 0.0 } else { 1.0 };
        }
        let mut row: Vec<usize> = (0..=h.len()).collect();
        for (i, rw) in r.iter().enumerate() {
            let mut diagonal = row[0];
            row[0] = i + 1;
            for (j, hw) in h.iter().enumerate() {
                let above = row[j + 1];
                row[j + 1] = (diagonal + usize::from(rw != hw)).min(row[j] + 1).min(above + 1);
                diagonal = above;
            }
        }
        row[h.len()] as f32 / r.len() as f32
    }

    #[test]
    fn a_quiet_recording_gets_a_more_forgiving_no_speech_limit() {
        assert_eq!(no_speech_limit(false), 0.8);
        assert!(no_speech_limit(true) > no_speech_limit(false));
        assert!(no_speech_limit(true) < 1.0, "a limit of 1 would keep every segment");
    }

    #[test]
    fn wer_counts_substitutions_insertions_and_deletions() {
        assert_eq!(wer("the cat sat", "The cat sat."), 0.0);
        assert!((wer("the cat sat", "the dog sat") - 1.0 / 3.0).abs() < 1e-6);
        assert!((wer("the cat sat", "the cat") - 1.0 / 3.0).abs() < 1e-6);
        assert!((wer("the cat", "the big cat") - 0.5).abs() < 1e-6);
        assert_eq!(wer("hello", ""), 1.0);
    }

    /// Small deterministic noise source (xorshift) so every run sees the same room.
    struct Noise(u32);
    impl Noise {
        fn white(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
        }
    }

    /// Add `kind` noise at `dbfs` (RMS) across the whole clip.
    /// `fan` is low-passed (rumbly, like HVAC); `office` is a band-limited hiss
    /// with a slow wobble, a rough stand-in for distant chatter.
    fn add_room(samples: &mut [f32], kind: &str, dbfs: f32, rate: u32) {
        if kind == "silent" {
            return;
        }
        let gain = 10f32.powf(dbfs / 20.0) * 3f32.sqrt(); // white is uniform: RMS = peak / sqrt(3)
        let mut noise = Noise(0x9E37_79B9);
        let mut low = 0.0f32;
        for (i, sample) in samples.iter_mut().enumerate() {
            let white = noise.white();
            let shaped = match kind {
                "fan" => {
                    low += 0.02 * (white - low);
                    low * 6.0
                }
                _ => {
                    let wobble = 0.6 + 0.4 * (i as f32 / rate as f32 * 2.0 * std::f32::consts::PI * 3.0).sin();
                    white * wobble
                }
            };
            *sample += shaped * gain;
        }
    }

    /// Whisper in a noisy room: each clip at several levels and rooms through
    /// `dsp::prepare` and Whisper. Prints a table and writes a CSV so a before/after
    /// run can be compared. Make clips with `scripts/make-quiet-fixtures.sh`.
    ///   HAMS_BENCH=1 [HAMS_BENCH_DIR=/tmp/hams-bench] [HAMS_TEST_MODEL=small] \
    ///   cargo test -p hams-core --release quiet_speech_bench -- --ignored --nocapture
    #[test]
    #[ignore]
    fn quiet_speech_bench() {
        use crate::audio::dsp;
        std::env::var("HAMS_BENCH").expect("set HAMS_BENCH=1");
        let dir = std::env::var("HAMS_BENCH_DIR").unwrap_or_else(|_| "/tmp/hams-bench".into());
        let model = std::env::var("HAMS_TEST_MODEL").unwrap_or_else(|_| "small".into());
        // HAMS_BENCH_VERBOSE=1 prints what Whisper heard for every clip that went wrong.
        let verbose = std::env::var("HAMS_BENCH_VERBOSE").is_ok();
        let mut clips: Vec<(String, Vec<f32>, u32, String)> = Vec::new();
        for entry in std::fs::read_dir(&dir).expect("HAMS_BENCH_DIR: run scripts/make-quiet-fixtures.sh first") {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "wav") {
                let reference = std::fs::read_to_string(path.with_extension("txt")).expect("a .txt next to every .wav");
                let (samples, rate) = read_wav(path.to_str().unwrap());
                let stem = path.file_stem().unwrap().to_string_lossy().to_string();
                clips.push((stem, samples, rate, reference));
            }
        }
        clips.sort_by(|a, b| a.0.cmp(&b.0));
        assert!(!clips.is_empty(), "no .wav files in {dir}");
        if verbose {
            // How loud each clip is on its own: the 90th percentile of 30 ms frame levels.
            for (name, raw, rate, _) in &clips {
                let mut levels: Vec<f32> = raw
                    .chunks(*rate as usize * 30 / 1000)
                    .map(|f| 10.0 * (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).max(1e-12).log10())
                    .collect();
                levels.sort_by(|a, b| a.total_cmp(b));
                println!("  level {name}: {:.1} dBFS", levels[levels.len() * 9 / 10]);
            }
        }

        let engine = WhisperEngine::new();
        let request = SttRequest { language: "en".into(), model: model.clone(), ..SttRequest::default() };
        engine.transcribe(&vec![0.0; 16_000], &request).ok(); // warm-up

        // The voice kind is the clip's name up to the dash ("whisper-3" -> "whisper").
        // Rows: voice × attenuation × room.
        let mut rows: std::collections::BTreeMap<(String, i32, &str), (usize, usize, f32, u128)> = Default::default();
        for (name, raw, rate, reference) in &clips {
            let voice = name.split('-').next().unwrap_or(name).to_string();
            for attenuation in [0, -20, -30, -40] {
                for room in ["silent", "fan", "office"] {
                    let gain = 10f32.powf(attenuation as f32 / 20.0);
                    let mut audio: Vec<f32> = raw.iter().map(|s| s * gain).collect();
                    // Lead-in and tail so the room is heard on its own, like a real recording.
                    let pad = vec![0.0; *rate as usize];
                    audio.splice(0..0, pad.iter().copied());
                    audio.extend_from_slice(&pad);
                    add_room(&mut audio, room, if room == "fan" { -65.0 } else { -55.0 }, *rate);

                    let started = std::time::Instant::now();
                    let captured = dsp::prepare(&audio, *rate);
                    let (heard, error) = if captured.has_speech {
                        let clip_request = SttRequest { quiet: captured.quiet, ..request.clone() };
                        let text = engine.transcribe(&captured.samples, &clip_request).unwrap_or_default();
                        let error = wer(reference, &text);
                        if verbose && error > 0.2 {
                            println!(
                                "  [{name} {attenuation} dB {room}] quiet={} {:.1}s of {:.1}s WER {:.0}% → {text:?}",
                                captured.quiet,
                                captured.samples.len() as f32 / 16_000.0,
                                audio.len() as f32 / *rate as f32,
                                error * 100.0
                            );
                        }
                        (1, error)
                    } else {
                        if verbose {
                            println!("  [{name} {attenuation} dB {room}] no speech found");
                        }
                        (0, 1.0)
                    };
                    let entry = rows.entry((voice.clone(), attenuation, room)).or_default();
                    entry.0 += 1;
                    entry.1 += heard;
                    entry.2 += error;
                    entry.3 += started.elapsed().as_millis();
                }
            }
        }

        let mut csv = String::from("model,voice,attenuation_db,room,clips,has_speech_rate,wer,avg_ms\n");
        println!("\nmodel {model}\n{:<8} {:>5} {:<7} {:>7} {:>7} {:>7}", "voice", "dB", "room", "heard", "WER", "ms");
        for ((voice, attenuation, room), (count, heard, error, millis)) in &rows {
            let n = *count as f32;
            println!(
                "{voice:<8} {attenuation:>5} {room:<7} {:>6.0}% {:>6.0}% {:>7}",
                *heard as f32 / n * 100.0,
                error / n * 100.0,
                millis / *count as u128
            );
            csv.push_str(&format!(
                "{model},{voice},{attenuation},{room},{count},{:.2},{:.3},{}\n",
                *heard as f32 / n,
                error / n,
                millis / *count as u128
            ));
        }
        let out = std::env::var("HAMS_BENCH_CSV").unwrap_or_else(|_| format!("{dir}/results-{model}.csv"));
        std::fs::write(&out, csv).expect("write csv");
        println!("\nCSV: {out}");
    }

    /// Language detection on a folder of clips of one language (`clip00.wav`,
    /// `clip00.txt` with the reference text, …). For each clip it prints Whisper's
    /// top guesses and what [`detect_language`] would choose for a few allowed
    /// lists, then a summary. Malayalam clips: the SMC Malayalam Speech Corpus.
    /// `HAMS_TEST_LANG_DIR=/path HAMS_TEST_LANG=ml cargo test --release language_bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn language_bench() {
        let dir = std::env::var("HAMS_TEST_LANG_DIR").expect("set HAMS_TEST_LANG_DIR");
        let expected = std::env::var("HAMS_TEST_LANG").unwrap_or_else(|_| "ml".into());
        let model = std::env::var("HAMS_TEST_MODEL").unwrap_or_else(|_| "small".into());
        let engine = WhisperEngine::new();
        let mut slot = engine.loaded.lock();
        let loaded = engine.ensure_loaded(&mut slot, &model).expect("model");
        let lists: Vec<(&str, Vec<String>)> = vec![
            ("any", vec![]),
            ("ml,en", vec!["ml".into(), "en".into()]),
            ("en,ml", vec!["en".into(), "ml".into()]),
            ("ml,en,ar,zh", ["ml", "en", "ar", "zh"].map(String::from).to_vec()),
            ("en,ml,ar,zh", ["en", "ml", "ar", "zh"].map(String::from).to_vec()),
        ];
        let mut right = vec![0usize; lists.len()];
        let mut clips = 0;
        let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "wav")).collect();
        names.sort();
        for path in names {
            let (raw, rate) = read_wav(&path.to_string_lossy());
            let captured = crate::audio::dsp::prepare(&raw, rate);
            if !captured.has_speech {
                continue;
            }
            let Some(scores) = language_scores(loaded, &captured.samples) else { continue };
            let mut top: Vec<_> = scores.clone();
            top.sort_by(|a, b| b.1.total_cmp(&a.1));
            let top: Vec<String> = top.iter().take(4).map(|(c, p)| format!("{c} {:.2}", p)).collect();
            let picks: Vec<String> = lists.iter().map(|(_, l)| crate::stt::pick_language(&scores, l)).collect();
            for (i, p) in picks.iter().enumerate() {
                if *p == expected || (i == 0 && *p == expected) {
                    right[i] += 1;
                }
            }
            clips += 1;
            println!("{:<12} {:.1}s  {}  → {}", path.file_stem().unwrap().to_string_lossy(), captured.samples.len() as f32 / 16_000.0, top.join(", "), picks.join(" | "));
        }
        println!("\nmodel {model}, {clips} clips of {expected}");
        for ((name, _), n) in lists.iter().zip(&right) {
            println!("  allowed {name:<12} {n}/{clips} correct");
        }
    }
}
