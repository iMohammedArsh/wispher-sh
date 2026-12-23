#[cfg(feature = "conformer")]
mod conformer;
pub mod languages;
pub mod models;
pub mod remote;
mod routed;
pub mod script;
mod transcript;
#[cfg(feature = "local-stt")]
mod whisper;

#[cfg(feature = "local-stt")]
pub use whisper::WhisperEngine;

pub use routed::{cloud_url, is_test_address, Routed};
pub use transcript::{Buffered, SpeechSession, Transcript, Word};

use std::sync::Arc;

use crate::error::AppResult;
use crate::rules;
use crate::settings::SpeechEngine;

/// Asked repeatedly during a transcription; returning true stops it.
pub type CancelFn = Arc<dyn Fn() -> bool + Send + Sync>;

#[derive(Debug, Clone, Default)]
pub struct SttRequest {
    /// "auto" or a Whisper language code.
    pub language: String,
    /// With "auto": the only languages detection may choose, main language
    /// first. Empty means any language.
    pub languages: Vec<String>,
    /// Model id from [`models::CATALOG`].
    pub model: String,
    /// Names and jargon to bias recognition toward.
    pub vocabulary: Vec<String>,
    /// The audio is a whisper or a far-away voice (`Captured::quiet`). Whisper
    /// rates such speech as "probably silence" far more often than it is, so the
    /// decoder keeps segments it would normally throw away.
    pub quiet: bool,
    /// The untouched recording, for a hosted engine that does its own clean-up.
    /// Local engines ignore it.
    pub raw: Option<Arc<crate::audio::RawAudio>>,
    /// A live-preview pass: only shown while the person is still talking, never
    /// pasted. A local engine may trade accuracy for speed (encode only the audio
    /// there is, never detect the language), so the first words come quickly.
    pub preview: bool,
}

fn is_auto(language: &str) -> bool {
    language.is_empty() || language == "auto"
}

impl SttRequest {
    /// Nothing but English is wanted, so an English-only model will do. A fixed language
    /// decides it; with "auto" it's the list of languages they speak (empty means no preference).
    pub(crate) fn english_is_enough(&self) -> bool {
        if !is_auto(&self.language) {
            return self.language == "en";
        }
        self.languages.iter().all(|l| is_auto(l) || l == "en")
    }
}

/// Speech-to-text. Synchronous: callers run it on a blocking thread.
pub trait Transcriber: Send + Sync {
    fn transcribe(&self, samples: &[f32], request: &SttRequest) -> AppResult<String>;
    /// Like [`transcribe`](Self::transcribe), with what the engine knows about each word.
    /// An engine that knows nothing says so: no confidence, no times.
    fn transcribe_detailed(&self, samples: &[f32], request: &SttRequest) -> AppResult<Transcript> {
        self.transcribe(samples, request).map(Transcript::unknown)
    }
    /// Like [`transcribe`](Self::transcribe), but stops early (with an error) once
    /// `cancel` returns true, so a pass nobody needs any more can't hold the engine.
    /// Engines that can't be interrupted just run to the end.
    fn transcribe_cancellable(&self, samples: &[f32], request: &SttRequest, _cancel: &CancelFn) -> AppResult<String> {
        self.transcribe(samples, request)
    }
    /// The language this audio would be transcribed in: `request.language`
    /// unless that's "auto", then a detected code (or "auto" if detection
    /// isn't possible). Lets a voice note keep one language throughout.
    fn resolve_language(&self, _samples: &[f32], request: &SttRequest) -> String {
        request.language.clone()
    }
    /// The engine looks for speech in the untouched recording itself (a Hams server), so
    /// the device shouldn't throw a recording away because its own check heard nothing:
    /// that check is what loses quiet voices. May block briefly (asks the server once).
    fn judges_speech(&self) -> bool {
        false
    }
    /// Whether a live-preview pass (`request.preview`) can run on this device right
    /// now. A server can't (the last seconds would be uploaded over and over); a
    /// router can when the model is on this device.
    fn can_preview(&self, _request: &SttRequest) -> bool {
        true
    }
    /// Where dictation is written with the engine the settings name: `Auto` settles into
    /// this computer or Hams cloud. Cheap (it only looks for files).
    fn runs_on(&self, configured: SpeechEngine) -> SpeechEngine {
        configured
    }
    /// Which engine wrote the last text, for the timing line. Fixed words only.
    fn last_engine(&self) -> Option<&'static str> {
        None
    }
    /// Load the model ahead of time so the first dictation is fast.
    fn warm_up(&self, _model: &str) {}
    /// Free the loaded model (phones under memory pressure). The next
    /// transcription loads it again.
    fn release(&self) {}
}

/// How much of the allowed languages' combined probability a language other
/// than the main one needs before it's chosen. Below this, detection is
/// "unsure" and the main language wins.
const SURE_SHARE: f32 = 0.7;

/// Choose a language from Whisper's detection scores (code, probability).
///
/// With no allowed list it's the plain best guess. With one, only those
/// languages are considered, so a Malaysian accent can't turn English into
/// Malay when Malay isn't on the list, and the first (main) language wins
/// unless another is clearly ahead.
pub fn pick_language(scores: &[(&str, f32)], allowed: &[String]) -> String {
    pick_language_with(scores, allowed, None).code
}

/// A language choice and whether detection was sure of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub code: String,
    /// The winner had at least [`SURE_SHARE`] of the allowed languages' probability.
    /// Only a sure pick is worth remembering as the "recent" language: an unsure one
    /// that is remembered would keep itself alive forever.
    pub sure: bool,
}

/// [`pick_language`] with a memory. `recent` is the language of the last dictation
/// (the caller decides how long ago is too long). When detection is unsure, it wins
/// over the main language if it's on the allowed list, so someone dictating three
/// short Malayalam notes in a row isn't switched to English by a clip that is mostly
/// a name or a number.
pub fn pick_language_with(scores: &[(&str, f32)], allowed: &[String], recent: Option<&str>) -> Pick {
    let score = |code: &str| scores.iter().find(|(c, _)| *c == code).map_or(0.0, |(_, p)| *p);
    let allowed: Vec<&str> = allowed.iter().map(|c| c.trim()).filter(|c| !c.is_empty() && *c != "auto").collect();
    let Some(&main) = allowed.first() else {
        let code = scores
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or_else(|| "auto".to_string(), |(c, _)| c.to_string());
        return Pick { code, sure: false };
    };
    let total: f32 = allowed.iter().map(|c| score(c)).sum();
    let (best, p) = allowed.iter().map(|c| (*c, score(c))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((main, 0.0));
    if total > 0.0 && p / total >= SURE_SHARE {
        return Pick { code: best.to_string(), sure: true };
    }
    let fallback = recent.filter(|r| allowed.contains(r)).unwrap_or(main);
    Pick { code: fallback.to_string(), sure: false }
}

/// Remove sentences that are only a stock subtitle phrase from a Whisper segment.
pub fn strip_stock_phrases(segment: &str) -> String {
    let rules = rules::current();
    let mut out = String::with_capacity(segment.len());
    let mut sentence = String::new();
    let mut chars = segment.chars().peekable();
    while let Some(c) = chars.next() {
        sentence.push(c);
        let ends = matches!(c, '.' | '!' | '?') && chars.peek().is_none_or(|n| n.is_whitespace());
        if ends || chars.peek().is_none() {
            if !is_stock_phrase(&sentence, &rules.speech.stock_phrases) {
                out.push_str(&sentence);
            }
            sentence.clear();
        }
    }
    out
}

/// Is this sentence only a stock subtitle phrase?
///
/// Phrases from video subtitles that Whisper invents on silence (often at the
/// edge of a voice-note chunk). Nobody dictates these, so a segment that is
/// only one of them is dropped wherever it appears. Short phrases like
/// "Thank you." are real dictation and only dropped when they're everything
/// (the rules file's hallucinations).
fn is_stock_phrase(segment: &str, phrases: &[String]) -> bool {
    let normalized = segment
        .trim()
        .trim_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace())
        .to_lowercase()
        .replace(['!', '.', ','], "");
    !normalized.is_empty() && phrases.iter().any(|p| p.to_lowercase().replace(['!', '.', ','], "") == normalized)
}

/// Is this transcript something Whisper made up from near-silence, not something
/// said? Two cases:
/// - one short sentence repeated three or more times ("Okay. Okay. Okay."), the
///   decoder's loop on audio it can't read, whatever the level;
/// - on a `quiet` recording only, a few filler words and nothing else ("Okay.
///   Thank you."). A genuinely whispered "okay" is lost too, but then the user is
///   told nothing was heard instead of a made-up sentence being pasted.
pub fn looks_invented(text: &str, quiet: bool) -> bool {
    let sentences: Vec<Vec<String>> = text
        .split(|c| matches!(c, '.' | '!' | '?'))
        .map(|s| {
            s.split_whitespace()
                .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|words| !words.is_empty())
        .collect();
    let Some(first) = sentences.first() else { return false };
    if sentences.len() >= 3 && first.len() <= 3 && sentences.iter().all(|s| s == first) {
        return true;
    }
    let words: Vec<&String> = sentences.iter().flatten().collect();
    if !quiet || words.len() > 4 {
        return false;
    }
    // Words Whisper produces when it has only noise to go on.
    let rules = rules::current();
    words.iter().all(|w| rules.speech.noise_words.iter().any(|noise| noise.to_lowercase() == **w))
}

/// Strip whisper.cpp annotations ("[BLANK_AUDIO]", "(music)", "*laughs*") and
/// collapse whitespace. Ported from Hams v1 `sanitize_transcript`.
pub fn sanitize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' if depth > 0 => depth -= 1,
            '*' if depth == 0 && chars.peek().is_some_and(|n| n.is_alphabetic()) => {
                // Skip "*laughs*" style stage directions.
                for n in chars.by_ref() {
                    if n == '*' {
                        break;
                    }
                }
            }
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // Whisper sometimes "hears" these on near-silent audio.
    let heard = cleaned.to_lowercase();
    if rules::current().speech.hallucinations.iter().any(|h| h.to_lowercase() == heard) {
        return String::new();
    }
    cleaned
}

/// Whisper's initial prompt: a short, natural list of the user's vocabulary.
pub fn vocabulary_prompt(vocabulary: &[String]) -> String {
    let mut prompt = String::new();
    for term in vocabulary {
        if prompt.len() + term.len() > 220 {
            break;
        }
        if !prompt.is_empty() {
            prompt.push_str(", ");
        }
        prompt.push_str(term);
    }
    if !prompt.is_empty() {
        prompt.push('.');
    }
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invented_text_is_recognised() {
        // A repetition loop is never dictation, at any level.
        assert!(looks_invented("Okay. Okay. Okay.", false));
        assert!(looks_invented("Thank you. Thank you. Thank you.", false));
        // Filler-only results are dropped only when the recording was quiet.
        assert!(looks_invented("Okay. Thank you.", true));
        assert!(!looks_invented("Okay. Thank you.", false));
        // Real speech, quiet or not, is kept.
        assert!(!looks_invented("Okay, send it to Priya tomorrow.", true));
        assert!(!looks_invented("Okay. Okay. Send it.", false));
        assert!(!looks_invented("Yes yes yes the the the so you okay", true), "more than four words isn't judged");
        assert!(!looks_invented("", true));
    }

    fn langs(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn accented_english_stays_english_when_malay_isnt_allowed() {
        // Roughly what Whisper reports for English spoken with a Malaysian accent.
        let scores = [("ms", 0.62), ("en", 0.30), ("id", 0.06), ("ml", 0.001)];
        assert_eq!(pick_language(&scores, &[]), "ms");
        assert_eq!(pick_language(&scores, &langs(&["en", "ml"])), "en");
        assert_eq!(pick_language(&scores, &langs(&["ml", "en"])), "en"); // clearly ahead of the main language
    }

    #[test]
    fn the_main_language_wins_when_detection_is_unsure() {
        let scores = [("en", 0.40), ("ml", 0.45)];
        assert_eq!(pick_language(&scores, &langs(&["en", "ml"])), "en");
        let clear = [("en", 0.05), ("ml", 0.90)];
        assert_eq!(pick_language(&clear, &langs(&["en", "ml"])), "ml");
        assert_eq!(pick_language(&[], &langs(&["en", "ml"])), "en");
        assert_eq!(pick_language(&[], &[]), "auto");
        assert_eq!(pick_language(&scores, &langs(&["auto", ""])), "ml");
    }

    #[test]
    fn an_unsure_pick_keeps_the_recent_language_but_a_sure_one_switches() {
        let allowed = langs(&["en", "ml"]);
        // A short Malayalam clip that Whisper can't separate from English.
        let unsure = [("en", 0.45), ("ml", 0.40)];
        assert_eq!(pick_language_with(&unsure, &allowed, None), Pick { code: "en".into(), sure: false });
        assert_eq!(pick_language_with(&unsure, &allowed, Some("ml")), Pick { code: "ml".into(), sure: false });
        // A language that isn't on the list is never "recent".
        assert_eq!(pick_language_with(&unsure, &allowed, Some("ar")).code, "en");
        // Clear detection overrides the memory in both directions, and is worth remembering.
        let english = [("en", 0.92), ("ml", 0.03)];
        assert_eq!(pick_language_with(&english, &allowed, Some("ml")), Pick { code: "en".into(), sure: true });
        let malayalam = [("en", 0.03), ("ml", 0.92)];
        assert_eq!(pick_language_with(&malayalam, &allowed, Some("en")), Pick { code: "ml".into(), sure: true });
        // No scores at all (detection failed): fall back to the memory, then the main language.
        assert_eq!(pick_language_with(&[], &allowed, Some("ml")).code, "ml");
        assert_eq!(pick_language_with(&[], &allowed, None).code, "en");
    }

    #[test]
    fn stock_subtitle_phrases_are_dropped_but_real_thanks_stay() {
        assert_eq!(strip_stock_phrases(" colleagues quickly. Thank you for watching."), " colleagues quickly.");
        assert_eq!(strip_stock_phrases(" Thanks for watching!"), "");
        assert_eq!(strip_stock_phrases(" Please like and subscribe. So we will add it."), " So we will add it.");
        assert_eq!(strip_stock_phrases(" Thank you. See you Monday."), " Thank you. See you Monday.");
        assert_eq!(strip_stock_phrases(" version 2.0 is out"), " version 2.0 is out");
    }

    #[test]
    fn sanitize_strips_annotations() {
        assert_eq!(sanitize(" [BLANK_AUDIO] hello   world (music) "), "hello world");
        assert_eq!(sanitize("so *laughs* anyway"), "so anyway");
        assert_eq!(sanitize("2 * 3 is six"), "2 * 3 is six");
        assert_eq!(sanitize("Thank you."), "");
        assert_eq!(sanitize("Thank you for the help."), "Thank you for the help.");
    }

    #[test]
    fn vocabulary_prompt_is_bounded() {
        assert_eq!(vocabulary_prompt(&[]), "");
        assert_eq!(vocabulary_prompt(&["Hams".into(), "Tauri".into()]), "Hams, Tauri.");
        let many: Vec<String> = (0..200).map(|i| format!("term{i}")).collect();
        assert!(vocabulary_prompt(&many).len() < 240);
    }
}
